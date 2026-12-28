// SPDX-License-Identifier: MIT
#include "appcontroller.h"
#include "format.h"
#include "iconprovider.h"
#include <QDateTime>
#include <QFile>
#include <QImageReader>
#include <QStandardPaths>
#include <QTimeZone>
#include <QUrl>
#include <algorithm>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

namespace {
QString errorOf(const QJsonObject &reply) { return reply["error"].toObject()["message"].toString(); }

// Reads no more than the header. {} when it is not a picture we know.
QVariantMap measure(const QByteArray &path) {
    const int fd = ::open(path.constData(), O_RDONLY | O_CLOEXEC | O_NONBLOCK | O_NOCTTY);
    if (fd < 0) return {};
    QFile file;
    struct stat info;
    if (::fstat(fd, &info) != 0 || !S_ISREG(info.st_mode) || !file.open(fd, QIODevice::ReadOnly, QFileDevice::AutoCloseHandle)) {
        ::close(fd);
        return {};
    }
    QImageReader reader(&file);
    reader.setDecideFormatFromContent(true);
    static const QList<QByteArray> pictures{"jpeg", "jpg", "png", "webp", "gif", "bmp", "tiff", "avif", "heif", "heic", "jxl"};
    const auto format = reader.format();
    if (!pictures.contains(format)) return {};
    auto size = reader.size();
    if (size.isEmpty()) return {};
    if (reader.transformation() & QImageIOHandler::TransformationRotate90) size.transpose();
    return {{"width", size.width()}, {"height", size.height()}, {"format", QString::fromLatin1(format).toUpper()}};
}
}

AppController::AppController(Core *core, QObject *parent)
    : QObject(parent), m_core(core),
      m_prefs(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + QStringLiteral("/omagallery/settings.ini"), QSettings::IniFormat),
      m_today(QDate::currentDate()) {
    const bool months = m_prefs.value(QStringLiteral("group")) == QLatin1String("month");
    for (auto *list : {&m_photos, &m_album}) list->rows()->setMonths(months);
    m_canShare = Core::call({{"op", "can_share"}})["possible"].toBool();
    m_watch = m_core->start({{"op", "library"}}, [this](const CoreEvent &event) {
        if (event.library) take(*event.library);
        else if (event.isDone()) {
            m_watch = 0;
            if (!event.error().isEmpty()) emit toast(event.error(), false);
        }
    });
}

AppController::~AppController() { m_readers.waitForDone(); }

// ---- The library -----------------------------------------------------------

void AppController::take(const Library &library) {
    m_library = library;
    m_photos.set(library.shots);
    fillAlbum();

    struct Album { int count = 0; const Shot *cover = nullptr; };
    QHash<QString, Album> found;
    QStringList order; // by the newest photo in each
    for (const auto &shot : library.shots) {
        auto &album = found[shot->folder];
        if (!album.count++) order.append(shot->folder);
        if (!album.cover || (album.cover->video && !shot->video)) album.cover = shot.get();
    }
    QHash<QString, const Folder *> folders;
    for (const auto &folder : library.folders) folders.insert(folder.id, &folder);
    QVariantList albums;
    for (const auto &id : std::as_const(order)) {
        const auto &album = found[id];
        const auto *folder = folders.value(id);
        albums.append(QVariantMap{{"id", id}, {"label", folder->label}, {"where", folder->where}, {"count", album.count},
                                  {"cover", album.cover->id}, {"version", album.cover->version()}, {"video", album.cover->video}});
    }
    if (albums != m_albums) {
        m_albums = albums;
        emit albumsChanged();
    }
    emit stateChanged();
}

void AppController::fillAlbum() {
    Shots own;
    if (!m_albumId.isEmpty())
        for (const auto &shot : std::as_const(m_library.shots))
            if (shot->folder == m_albumId) own.append(shot);
    m_album.set(own);
}

void AppController::openAlbum(const QString &id) {
    if (id == m_albumId) return;
    m_albumId = id;
    fillAlbum();
    emit albumIdChanged();
}

QString AppController::albumLabel() const {
    for (const auto &folder : m_library.folders)
        if (folder.id == m_albumId) return folder.label;
    return {};
}

void AppController::setMonths(bool on) {
    if (on == months()) return;
    for (auto *list : {&m_photos, &m_album}) list->rows()->setMonths(on);
    m_prefs.setValue(QStringLiteral("group"), on ? QStringLiteral("month") : QStringLiteral("day"));
    emit monthsChanged();
}

void AppController::show(const QString &id) {
    if (id.isEmpty()) return;
    const auto found = Library::fromJson(Core::call({{"op", "look"}, {"ids", QJsonArray{id}}}));
    if (found.shots.isEmpty()) return emit toast(QStringLiteral("This file cannot be opened. It may be gone."), false);
    m_given.set(found.shots);
    emit shown(found.shots.first()->id);
}

void AppController::returned() {
    if (m_watch) m_core->poke(m_watch);
    const bool share = Core::call({{"op", "can_share"}})["possible"].toBool();
    if (std::exchange(m_canShare, share) != share) emit canShareChanged();
    const auto today = QDate::currentDate();
    if (std::exchange(m_today, today) != today)
        for (auto *list : {&m_photos, &m_album}) list->rows()->newDay();
}

const Shot *AppController::find(const QString &id) const {
    for (const auto *list : {&m_photos, &m_given})
        if (const auto *shot = list->find(id)) return shot;
    return nullptr;
}

// ---- Trash and undo --------------------------------------------------------

void AppController::start(const QJsonObject &request) {
    const auto op = request["op"].toString();
    m_op = m_core->start(request, [this, op](const CoreEvent &event) {
        if (!event.isDone()) return;
        m_op = 0;
        const auto undo = Core::call({{"op", "undo_info"}});
        m_undoLabel = undo["available"].toBool() ? undo["label"].toString() : QString();
        if (op == QLatin1String("trash")) {
            // An opened file from elsewhere is in no folder we watch.
            Shots left;
            for (const auto &shot : m_given.shots())
                if (::access(PathId::toPath(shot->id).constData(), F_OK) == 0) left.append(shot);
            m_given.set(left);
        }
        if (m_watch) m_core->poke(m_watch); // do not wait for the folders to report it
        emit busyChanged();
        emit toast(resultText(op, event.data), event.data["undoable"].toBool());
        if (op == QLatin1String("undo") && event.data["ok"].toInt() > 0) emit restored(std::exchange(m_trashed, {}));
    });
    emit busyChanged();
}

void AppController::trash(const QStringList &ids) {
    if (ids.isEmpty()) return;
    if (busy()) return emit toast(QStringLiteral("Something else is still being done. Try again in a moment."), false);
    m_trashed = ids;
    start({{"op", "trash"}, {"ids", QJsonArray::fromStringList(ids)}});
}

void AppController::undo() {
    if (busy()) return emit toast(QStringLiteral("Something else is still being done. Try again in a moment."), false);
    start({{"op", "undo"}});
}

QString AppController::resultText(const QString &op, const QJsonObject &result) {
    if (const auto problem = errorOf(result); !problem.isEmpty()) return problem;
    const bool undo = op == QLatin1String("undo");
    const int ok = result["ok"].toInt();
    const auto done = undo ? QStringLiteral("put back") : QStringLiteral("moved to the trash");
    auto text = ok ? QStringLiteral("%1 %2.").arg(Format::items(ok), done) : QStringLiteral("Nothing was %1.").arg(done);
    if (const int skipped = result["skipped"].toInt()) text += QStringLiteral(" %1 skipped.").arg(Format::items(skipped));
    const auto failed = result["failed"].toArray();
    if (!failed.isEmpty()) {
        const auto first = failed.first().toObject();
        text += QStringLiteral(" %1 failed: “%2”: %3").arg(Format::items(failed.size()), first["name"].toString(), first["message"].toString());
    }
    return text;
}

// ---- Other apps ------------------------------------------------------------

void AppController::share(const QStringList &ids) {
    if (ids.isEmpty()) return;
    const auto reply = Core::call({{"op", "share"}, {"ids", QJsonArray::fromStringList(ids)}});
    if (const auto problem = errorOf(reply); !problem.isEmpty()) emit toast(problem, false);
    else if (const int out = reply["left_out"].toInt())
        emit toast(QStringLiteral("%1 left out: LocalSend cannot take them.").arg(Format::items(out)), false);
}

void AppController::play(const QString &id) {
    const auto reply = Core::call({{"op", "play"}, {"id", id}});
    if (reply["error"].toObject()["code"] == QLatin1String("unsupported")) emit chooseApp(id);
    else if (const auto problem = errorOf(reply); !problem.isEmpty()) emit toast(problem, false);
}

void AppController::openWith(const QString &id, const QString &appId, bool remember) {
    const auto reply = Core::call({{"op", "open"}, {"id", id}, {"app", appId}, {"remember", remember}});
    if (const auto problem = errorOf(reply); !problem.isEmpty()) emit toast(problem, false);
}

QVariantMap AppController::appsFor(const QString &id) {
    const auto reply = Core::call({{"op", "apps"}, {"id", id}});
    if (const auto problem = errorOf(reply); !problem.isEmpty()) emit toast(problem, false);
    auto apps = reply["apps"].toArray();
    for (auto &&item : apps) {
        auto app = item.toObject();
        const auto icon = app["icon"].toString();
        if (AppIconProvider::exists(icon))
            app["iconSource"] = QStringLiteral("image://appicon/") + QString::fromLatin1(QUrl::toPercentEncoding(icon));
        item = app;
    }
    auto out = reply.toVariantMap();
    out["apps"] = apps.toVariantList();
    return out;
}

void AppController::details(const QString &id) {
    const auto *shot = find(id);
    if (!shot) return;
    auto where = shot->folder;
    for (const auto &folder : m_library.folders)
        if (folder.id == shot->folder) where = folder.where;
    if (where == shot->folder) where = QString::fromUtf8(PathId::toPath(where));
    // As if it were UTC: `taken` is what the clock on the wall showed.
    const auto taken = QDateTime::fromSecsSinceEpoch(shot->taken, QTimeZone::UTC);
    QVariantMap info{{"id", id}, {"name", shot->name}, {"where", where}, {"dated", shot->dated}, {"bytes", shot->size},
                     {"video", shot->video}, {"taken", Format::locale().toString(taken, "dddd, d MMMM yyyy, HH:mm")}};
    m_readers.start([this, info]() mutable {
        if (!info["video"].toBool()) info.insert(measure(PathId::toPath(info["id"].toString())));
        QMetaObject::invokeMethod(this, [this, info] { emit detailsReady(info); }, Qt::QueuedConnection);
    });
}
