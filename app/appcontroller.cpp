// SPDX-License-Identifier: MIT
#include "appcontroller.h"
#include "format.h"
#include "iconprovider.h"
#include "preview.h"
#include "uris.h"
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QProcess>
#include <QStandardPaths>
#include <QStringDecoder>
#include <QUrl>

namespace {
QString errorOf(const QJsonObject &reply) { return reply["error"].toObject()["message"].toString(); }
QString codeOf(const QJsonObject &reply) { return reply["error"].toObject()["code"].toString(); }
QVariant orNull(const QVariantMap &map) {
    return map.isEmpty() ? QVariant::fromValue(nullptr) : QVariant(map);
}
QStringList findLocalSend() {
    for (const auto *name : {"localsend", "localsend_app"})
        if (const auto path = QStandardPaths::findExecutable(QLatin1String(name)); !path.isEmpty()) return {path};
    const auto flatpak = QStandardPaths::findExecutable(QStringLiteral("flatpak"));
    if (flatpak.isEmpty()) return {};
    const QString app = QStringLiteral("org.localsend.localsend_app");
    for (const auto &root : {QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation)
                                 + QStringLiteral("/flatpak"), QStringLiteral("/var/lib/flatpak")})
        if (QFile::exists(root + QStringLiteral("/app/") + app))
            return {flatpak, QStringLiteral("run"), QStringLiteral("--file-forwarding"), app, QStringLiteral("@@")};
    return {};
}
struct Verb { QString past, noun; };
Verb verbOf(const QString &op) {
    if (op == "copy") return {QStringLiteral("copied"), QStringLiteral("Copy")};
    if (op == "move") return {QStringLiteral("moved"), QStringLiteral("Move")};
    if (op == "trash") return {QStringLiteral("moved to the trash"), QStringLiteral("Move to the trash")};
    if (op == "restore") return {QStringLiteral("restored"), QStringLiteral("Restore")};
    if (op == "delete" || op == "empty_trash") return {QStringLiteral("deleted for ever"), QStringLiteral("Delete")};
    if (op == "undo") return {QStringLiteral("put back"), QStringLiteral("Undo")};
    if (op == "rename") return {QStringLiteral("renamed"), QStringLiteral("Rename")};
    return {QStringLiteral("created"), QStringLiteral("Create")};
}
}

AppController::AppController(Core *core, FilesModel *files, Selection *selection, QObject *parent)
    : QObject(parent), m_core(core), m_files(files), m_selection(selection), m_ask(QVariant::fromValue(nullptr)) {
    m_refresh.setSingleShot(true);
    m_refresh.setInterval(200);
    connect(&m_refresh, &QTimer::timeout, this, [this] { startListing(Fill::Update); });
    m_prefs = QJsonObject{{"sort", "name"}, {"ascending", true}, {"folders_first", true},
                          {"show_hidden", false}, {"view", "list"}};
    const auto saved = Core::call({{"op", "prefs_get"}})["prefs"].toObject();
    for (auto it = saved.begin(); it != saved.end(); ++it) m_prefs[it.key()] = it.value();
    refreshPlaces();
}

// ---- Where we are ----------------------------------------------------------

void AppController::openFirst(const QString &id) {
    if (!id.isEmpty()) {
        const auto found = Core::call({{"op", "exists"}, {"id", id}});
        if (isTrash(id) || found["is_dir"].toBool()) return open(id);
        const auto parent = Core::call({{"op", "parent"}, {"id", id}})["id"].toString();
        if (found["exists"].toBool() && !parent.isEmpty()) {
            open(parent);
            m_reveal = id;
            return;
        }
        emit toast(QStringLiteral("That folder does not exist."), false);
    }
    for (const auto &place : std::as_const(m_places))
        if (place.toMap()["kind"] == QLatin1String("home")) return open(place.toMap()["id"].toString());
    open(PathId::fromPath(QFile::encodeName(QDir::homePath())));
}

void AppController::show(const QString &form, const QStringList &ids) {
    if (ids.isEmpty()) return;
    emit showing();
    m_selection->clear();
    const auto parentOf = [](const QString &id) { return Core::call({{"op", "parent"}, {"id", id}})["id"].toString(); };
    const auto isDir = [](const QString &id) { return Core::call({{"op", "exists"}, {"id", id}})["is_dir"].toBool(); };
    const auto &first = ids.first();
    const bool inside = form == QLatin1String("folders") && isDir(first);
    QString dir = inside ? first : parentOf(first);
    if (dir.isEmpty()) dir = first; // the top
    QStringList marks, missing;
    int elsewhere = 0;
    for (const auto &id : ids) {
        if (inside ? id != first : parentOf(id) != dir && id != dir) ++elsewhere;
        else if (!Core::call({{"op", "exists"}, {"id", id}})["exists"].toBool()) missing.append(id);
        else if (id != dir) marks.append(id);
    }
    // The folder may be gone as well: then the nearest one that is there.
    while (!isDir(dir)) {
        const auto up = parentOf(dir);
        if (up.isEmpty()) break;
        dir = up;
    }
    open(dir);
    m_marks = marks;
    m_marksProperties = form == QLatin1String("properties");
    if (m_marksProperties && marks.isEmpty() && missing.isEmpty()) emit propertiesWanted({dir});
    if (!missing.isEmpty())
        emit toast(missing.size() == 1 ? QStringLiteral("“%1” is no longer there.").arg(Uris::label(missing.first()))
                                       : QStringLiteral("%1 are no longer there.").arg(Format::items(missing.size())), false);
    else if (elsewhere)
        emit toast(QStringLiteral("%1 more in other folders.").arg(Format::items(elsewhere)), false);
}

void AppController::markAsked() {
    const auto asked = std::exchange(m_marks, {});
    QStringList found;
    for (const auto &id : asked)
        if (m_files->find(id)) found.append(id);
    if (!found.isEmpty()) emit marked(found);
    else if (!asked.isEmpty())
        emit toast(QStringLiteral("“%1” is hidden. “Show hidden files” in the menu shows it.").arg(Uris::label(asked.first())), false);
    if (m_marksProperties && !asked.isEmpty()) emit propertiesWanted(asked);
}

void AppController::open(const QString &dirId) {
    if (dirId.isEmpty() || (m_picking && isTrash(dirId))) return;
    if (dirId != m_dir) m_reveal.clear();
    m_marks.clear();
    const bool wasSearching = searching();
    if (dirId == m_dir && !wasSearching) return reload();
    m_query.clear();
    m_selection->clear();
    // The interface restores its scroll position on dirChanged: by then the old
    // rows must be gone and `loading` must say that more is coming.
    m_files->reset({});
    setError({});
    setLoading(true);
    if (dirId != m_dir) {
        m_dir = dirId;
        m_crumbs = Core::call({{"op", "crumbs"}, {"id", dirId}})["crumbs"].toArray().toVariantList();
        if (m_crumbs.isEmpty() && isTrash(dirId))
            m_crumbs = {QVariantMap{{"id", dirId}, {"label", QStringLiteral("Trash")}}};
        m_title = m_crumbs.isEmpty() ? QString() : m_crumbs.last().toMap()["label"].toString();
        m_parent = isTrash(dirId) ? QString() : Core::call({{"op", "parent"}, {"id", dirId}})["id"].toString();
        startWatch(); // before listing, so nothing slips between the two
        emit dirChanged();
    }
    if (wasSearching) emit searchingChanged();
    startListing(Fill::Fresh);
}

bool AppController::goUp() {
    if (m_parent.isEmpty()) return false;
    open(QString(m_parent)); // a copy: open() replaces the original
    return true;
}

void AppController::startWatch() {
    m_core->drop(m_watch);
    if (inTrash()) return;
    m_watch = m_core->start({{"op", "watch"}, {"dir", m_dir}}, [this](const CoreEvent &event) {
        if (event.isDone()) m_watch = 0;
        else if (event.type == QLatin1String("changed")) {
            // Not a whole search again for every change; ending it lists afresh.
            if (!searching()) refresh();
        }
        else if (event.type == QLatin1String("gone")) folderGone();
    });
}

void AppController::folderGone() {
    QString up = m_dir;
    for (int depth = 0; depth < 256; ++depth) {
        up = Core::call({{"op", "parent"}, {"id", up}})["id"].toString();
        if (up.isEmpty()) break;
        if (!Core::call({{"op", "exists"}, {"id", up}})["is_dir"].toBool()) continue;
        emit toast(QStringLiteral("“%1” is no longer there.").arg(m_title), false);
        return open(up);
    }
    m_core->drop(m_list);
    m_core->drop(m_watch);
    m_selection->clear();
    m_files->reset({});
    setLoading(false);
    setError(QStringLiteral("This folder is no longer there."));
}

// ---- The list --------------------------------------------------------------

void AppController::startListing(Fill fill) {
    m_refresh.stop();
    m_core->drop(m_list);
    m_incoming.clear();
    m_stale = false;
    m_fill = fill;
    m_firstBatch = true;
    if (fill == Fill::Fresh) {
        setError({});
        setLoading(true);
    }
    QJsonObject request{{"dir", m_dir}, {"show_hidden", m_prefs["show_hidden"]}};
    if (searching() && !inTrash()) {
        request["op"] = "search";
        request["text"] = m_query;
    } else {
        request["op"] = "list";
        for (const auto *key : {"sort", "ascending", "folders_first"}) request[key] = m_prefs[key];
    }
    m_list = m_core->start(request, [this](const CoreEvent &event) { listed(event); });
}

void AppController::listed(const CoreEvent &event) {
    if (event.type == QLatin1String("entries")) {
        Entries rows = event.entries;
        if (inTrash() && searching()) // the core searches folders; the trash is filtered here
            std::erase_if(rows, [this](const EntryPtr &e) { return !e->name.contains(m_query, Qt::CaseInsensitive); });
        if (m_fill == Fill::Update) m_incoming.insert(m_incoming.end(), rows.begin(), rows.end());
        else if (std::exchange(m_firstBatch, false) && m_files->count()) m_files->reset(std::move(rows));
        else m_files->append(rows);
        return;
    }
    if (!event.isDone()) return;
    m_list = 0;
    if (!event.error().isEmpty()) {
        if (m_fill == Fill::Update && event.errorCode() == QLatin1String("not_found")) return folderGone();
        m_marks.clear();
        m_selection->clear();
        m_files->reset({});
        setLoading(false);
        return setError(event.error());
    }
    if (m_fill == Fill::Update) {
        m_files->update(std::exchange(m_incoming, {}));
        m_selection->prune();
    } else if (m_firstBatch && m_files->count()) {
        m_files->reset({}); // a search that found nothing
    }
    setError({});
    if (m_stale) {
        m_refresh.start(); // a little apart, so a busy folder does not keep us listing
    } else {
        if (const auto id = std::exchange(m_reveal, {}); !id.isEmpty() && m_files->find(id)) emit revealed(id);
        markAsked();
    }
    setLoading(false);
    if (event.data["truncated"].toBool() && m_fill == Fill::Fresh)
        emit toast(QStringLiteral("Only the first %1 matches are shown.").arg(Format::locale().toString(m_files->count())), false);
}

void AppController::refresh() {
    if (m_dir.isEmpty()) return;
    if (m_list) m_stale = true;
    else if (!m_refresh.isActive()) startListing(Fill::Update);
}

void AppController::reload() {
    if (m_dir.isEmpty()) return;
    setLoading(true);
    if (!m_error.isEmpty()) startListing(Fill::Fresh);
    else refresh();
}

void AppController::search(const QString &text) {
    const auto query = text.trimmed();
    if (query == m_query || m_dir.isEmpty()) return;
    const bool was = searching();
    m_query = query;
    m_selection->clear();
    if (was != searching()) emit searchingChanged();
    if (query.isEmpty()) m_files->reset({});
    // Otherwise the old rows stay until the first match, so typing does not flicker.
    startListing(Fill::Fresh);
}

void AppController::setPref(const QString &name, const QVariant &value) {
    if (!m_prefs.contains(name)) return;
    auto wanted = m_prefs;
    wanted[name] = QJsonValue::fromVariant(value);
    if (wanted == m_prefs) return;
    const auto reply = m_picking ? QJsonObject() : Core::call({{"op", "prefs_set"}, {"prefs", wanted}});
    if (const auto problem = errorOf(reply); !problem.isEmpty()) {
        emit toast(QStringLiteral("This choice was not saved. ") + problem, false);
    } else {
        const auto saved = reply["prefs"].toObject();
        for (auto it = saved.begin(); it != saved.end(); ++it) wanted[it.key()] = it.value();
    }
    m_prefs = wanted;
    emit prefsChanged();
    if (name == QLatin1String("view") || name == QLatin1String("ask_open") || m_dir.isEmpty()) return;
    const bool filling = m_list && m_fill == Fill::Fresh;
    if (filling) m_files->reset({});
    startListing(filling ? Fill::Fresh : Fill::Update);
}

void AppController::setLoading(bool on) {
    if (std::exchange(m_loading, on) != on) emit loadingChanged();
}
void AppController::setError(const QString &text) {
    if (std::exchange(m_error, text) != text) emit errorChanged();
}

void AppController::limitToPicking() {
    m_picking = true;
    refreshPlaces();
}

void AppController::refreshPlaces() {
    auto places = Core::call({{"op", "places"}})["places"].toArray().toVariantList();
    if (m_picking) places.removeIf([](const QVariant &place) { return isTrash(place.toMap()["id"].toString()); });
    if (places != m_places) {
        m_places = places;
        emit placesChanged();
    }
    const auto share = findLocalSend();
    if (share != m_shareCommand) {
        m_shareCommand = share;
        emit canShareChanged();
    }
}

void AppController::returned() {
    refreshPlaces();
    if (inTrash()) refresh();
}

// ---- Opening files ---------------------------------------------------------

void AppController::activate(const QString &id) {
    const auto *entry = m_files->find(id);
    if (inTrash() && entry) return emit toast(QStringLiteral("Restore it first to open it."), false);
    if (entry && entry->broken) return emit toast(QStringLiteral("This link points to something that is not there."), false);
    if (entry ? entry->isDir : isTrash(id) || Core::call({{"op", "exists"}, {"id", id}})["is_dir"].toBool())
        return open(id);
    if (m_picking) return;
    const auto reply = Core::call({{"op", "open"}, {"id", id}});
    if (codeOf(reply) == QLatin1String("unsupported")) emit chooseApp(id);
    else if (const auto problem = errorOf(reply); !problem.isEmpty()) emit toast(problem, false);
}

void AppController::openWith(const QString &id, const QString &appId, bool remember) {
    if (m_picking) return;
    const auto reply = Core::call({{"op", "open"}, {"id", id}, {"app", appId}, {"remember", remember}});
    if (const auto problem = errorOf(reply); !problem.isEmpty()) emit toast(problem, false);
}

AppController::~AppController() { m_previews.waitForDone(); }

void AppController::preview(const QString &id, const QString &form) {
    m_previews.start([this, id, form] {
        auto info = Preview::read(PathId::toPath(id), form);
        info["id"] = id;
        QMetaObject::invokeMethod(this, [this, info] { emit previewReady(info); }, Qt::QueuedConnection);
    });
}

QVariantMap AppController::appsFor(const QString &id) {
    const auto reply = Core::call({{"op", "apps"}, {"id", id}});
    if (const auto problem = errorOf(reply); !problem.isEmpty()) emit toast(problem, false);
    // Beside the contract's fields, a picture where the app's icon can be found.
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

// ---- Changing files --------------------------------------------------------

QVariant AppController::job() const { return orNull(m_job); }

QVariant AppController::clipboard() const {
    return m_clip.isEmpty() ? orNull({}) : orNull({{"count", m_clip.size()}, {"move", m_clipMove}});
}
void AppController::setClipboard(const QStringList &ids, bool move) {
    if (ids.isEmpty()) return;
    m_clip = ids;
    m_clipMove = move;
    emit clipboardChanged();
}
void AppController::clearClipboard() {
    if (m_clip.isEmpty()) return;
    m_clip.clear();
    emit clipboardChanged();
}

bool AppController::startOperation(const QJsonObject &request, const QString &label, Finished finished) {
    if (m_picking && request["op"] != QLatin1String("mkdir")) return false;
    if (m_op) {
        const auto running = m_job["label"].toString();
        emit toast(running.isEmpty() ? QStringLiteral("Something else is still being done. Try again in a moment.")
                                     : QStringLiteral("Not started: wait for “%1” to finish, or cancel it.").arg(running), false);
        return false;
    }
    m_opName = request["op"].toString();
    m_finished = std::move(finished);
    if (!label.isEmpty()) {
        m_job = {{"op", m_opName}, {"label", label}, {"fraction", -1.0}, {"name", QString()}, {"cancellable", true}};
        emit jobChanged();
    }
    m_op = m_core->start(request, [this](const CoreEvent &event) { operationEvent(event); });
    return true;
}

void AppController::operationEvent(const CoreEvent &event) {
    if (event.type == QLatin1String("progress")) {
        if (m_job.isEmpty()) return;
        const auto share = [&](const char *done, const char *total) {
            const double all = event.data[QLatin1String(total)].toDouble();
            return all > 0 ? qBound(0.0, event.data[QLatin1String(done)].toDouble() / all, 1.0) : -1.0;
        };
        const double bytes = share("bytes", "total_bytes");
        m_job["fraction"] = bytes >= 0 ? bytes : share("files", "total_files");
        m_job["name"] = event.data["name"].toString();
        emit jobChanged();
    } else if (event.type == QLatin1String("ask")) {
        if (!m_job.isEmpty() && !m_job["cancellable"].toBool()) return; // being cancelled
        m_ask = event.data.toVariantMap();
        emit askChanged();
    } else if (event.isDone()) {
        m_op = 0;
        const auto op = m_opName;
        const auto finished = std::exchange(m_finished, {});
        if (!m_ask.toMap().isEmpty()) {
            m_ask = orNull({});
            emit askChanged();
        }
        if (!m_job.isEmpty()) {
            m_job.clear();
            emit jobChanged();
        }
        if (finished) finished(event.data);
        emit toast(resultText(op, event.data), event.data["undoable"].toBool());
        refresh();
        refreshPlaces();
    }
}

QString AppController::resultText(const QString &op, const QJsonObject &r) {
    const auto verb = verbOf(op);
    if (const auto problem = errorOf(r); !problem.isEmpty()) return problem;
    const int ok = r["ok"].toInt(), skipped = r["skipped"].toInt();
    const auto failed = r["failed"].toArray();
    const bool cancelled = r["cancelled"].toBool();
    const auto done = QStringLiteral("%1 %2").arg(Format::items(ok), verb.past);
    if (op == QLatin1String("undo") && !cancelled && failed.isEmpty() && !skipped) {
        const auto label = r["label"].toString();
        return ok == 0 ? QStringLiteral("Nothing was undone.")
             : label.isEmpty() ? QStringLiteral("Undone.") : QStringLiteral("Undone: %1").arg(label);
    }
    if (ok == 1 && !cancelled && !skipped && failed.isEmpty()) {
        if (op == QLatin1String("mkdir")) return QStringLiteral("Folder created.");
        if (op == QLatin1String("mkfile")) return QStringLiteral("File created.");
        if (op == QLatin1String("rename")) return QStringLiteral("Renamed.");
    }
    QString text;
    if (cancelled) {
        // A folder may be half done; the core counts only what is complete.
        text = ok ? QStringLiteral("%1 cancelled. %2 before that, the rest was not finished.").arg(verb.noun, done)
                  : QStringLiteral("%1 cancelled. Nothing was completely %2.").arg(verb.noun, verb.past);
    } else {
        text = (ok ? done : QStringLiteral("Nothing was %1").arg(verb.past)) + '.';
    }
    if (skipped) text += QStringLiteral(" %1 skipped.").arg(Format::items(skipped));
    if (!failed.isEmpty()) {
        const auto first = failed.first().toObject();
        text += QStringLiteral(" %1 failed: “%2”: %3").arg(Format::items(failed.size()), first["name"].toString(),
                                                             first["message"].toString());
    }
    return text;
}

void AppController::paste() {
    if (m_clip.isEmpty()) return;
    if (inTrash()) return emit toast(QStringLiteral("Nothing can be pasted into the trash."), false);
    const auto ids = m_clip;
    const bool move = m_clipMove;
    const auto label = QStringLiteral("%1 %2").arg(move ? QStringLiteral("Moving") : QStringLiteral("Copying"), Format::items(ids.size()));
    const bool started = startOperation(
        {{"op", move ? "move" : "copy"}, {"ids", QJsonArray::fromStringList(ids)}, {"dest", m_dir}}, label,
        [this, ids, move](const QJsonObject &result) {
            // Nothing even began: the files are still cut.
            if (move && result.contains("error") && m_clip.isEmpty()) setClipboard(ids, true);
        });
    if (started && move) clearClipboard();
}

void AppController::trash(const QStringList &ids) {
    if (ids.isEmpty() || inTrash()) return;
    startOperation({{"op", "trash"}, {"ids", QJsonArray::fromStringList(ids)}},
                   QStringLiteral("Moving %1 to the trash").arg(Format::items(ids.size())));
}
void AppController::restore(const QStringList &ids) {
    if (ids.isEmpty()) return;
    startOperation({{"op", "restore"}, {"ids", QJsonArray::fromStringList(ids)}},
                   QStringLiteral("Restoring %1").arg(Format::items(ids.size())));
}
void AppController::deleteForever(const QStringList &ids) {
    if (ids.isEmpty()) return;
    startOperation({{"op", "delete"}, {"ids", QJsonArray::fromStringList(ids)}, {"confirmed", true}},
                   QStringLiteral("Deleting %1").arg(Format::items(ids.size())));
}
void AppController::emptyTrash() {
    startOperation({{"op", "empty_trash"}, {"confirmed", true}}, QStringLiteral("Emptying the trash"));
}

void AppController::rename(const QString &id, const QString &name) {
    startOperation({{"op", "rename"}, {"id", id}, {"name", name}}, {}, [this](const QJsonObject &result) {
        m_reveal = result["id"].toString();
    });
}
void AppController::create(const QString &op, const QString &name) {
    if (inTrash()) return emit toast(QStringLiteral("Nothing can be created in the trash."), false);
    startOperation({{"op", op}, {"dir", m_dir}, {"name", name}}, {}, [this](const QJsonObject &result) {
        m_reveal = result["id"].toString();
    });
}
QString AppController::checkName(const QString &name) {
    const auto reply = Core::call({{"op", "check_name"}, {"dir", m_dir}, {"name", name}});
    if (reply["ok"].toBool()) return {};
    const auto problem = errorOf(reply);
    return problem.isEmpty() ? QStringLiteral("This name cannot be used.") : problem;
}

void AppController::undo() {
    const auto info = Core::call({{"op", "undo_info"}});
    if (!info["available"].toBool()) return emit toast(QStringLiteral("There is nothing to undo."), false);
    const auto label = info["label"].toString();
    startOperation({{"op", "undo"}}, label.isEmpty() ? QStringLiteral("Undoing") : QStringLiteral("Undoing: %1").arg(label));
}

void AppController::cancelJob() {
    if (!m_op || m_job.isEmpty() || !m_job["cancellable"].toBool()) return;
    m_job["cancellable"] = false;
    m_job["label"] = QStringLiteral("Stopping");
    emit jobChanged();
    if (!m_ask.toMap().isEmpty()) {
        m_ask = orNull({});
        emit askChanged();
    }
    m_core->cancel(m_op);
}

void AppController::answer(const QString &action, bool all) {
    if (m_ask.toMap().isEmpty()) return;
    m_ask = orNull({}); // before answering: the next question may follow at once
    emit askChanged();
    if (action == QLatin1String("cancel") && !m_job.isEmpty()) {
        m_job["cancellable"] = false;
        m_job["label"] = QStringLiteral("Stopping");
        emit jobChanged();
    }
    // Refused: the job has already ended, and its done event says how.
    m_core->answer(m_op, {{"action", action}, {"all", all}});
}

// ---- About files -----------------------------------------------------------

void AppController::properties(const QStringList &ids) {
    m_core->drop(m_measure);
    if (ids.isEmpty()) return;
    m_measure = m_core->start({{"op", "properties"}, {"ids", QJsonArray::fromStringList(ids)}}, [this](const CoreEvent &event) {
        auto info = event.data;
        info.remove("type");
        info["done"] = event.isDone();
        if (event.isDone()) m_measure = 0;
        if (const auto problem = event.error(); !problem.isEmpty()) info["error"] = problem;
        emit propertiesChanged(info.toVariantMap());
    });
}

void AppController::share(const QStringList &ids) {
    if (ids.isEmpty() || m_picking) return;
    if (!canShare()) return emit toast(QStringLiteral("LocalSend is not installed."), false);
    if (inTrash()) return emit toast(QStringLiteral("Restore it first to share it."), false);
    auto command = m_shareCommand;
    int unreadable = 0;
    QStringList files;
    for (const auto &id : ids) {
        // A program argument here is text; a name that is not UTF-8 would
        // arrive as a different name.
        QStringDecoder utf8(QStringDecoder::Utf8, QStringDecoder::Flag::Stateless);
        const QString path = utf8(PathId::toPath(id));
        if (utf8.hasError() || !path.startsWith('/')) ++unreadable;
        else files.append(path);
    }
    if (files.isEmpty()) return emit toast(QStringLiteral("LocalSend cannot take files with such names."), false);
    const bool forwarding = command.last() == QLatin1String("@@");
    command += files;
    if (forwarding) command.append(QStringLiteral("@@"));
    if (!QProcess::startDetached(command.takeFirst(), command))
        return emit toast(QStringLiteral("LocalSend could not be started."), false);
    if (unreadable)
        emit toast(QStringLiteral("%1 left out: LocalSend cannot take such names.").arg(Format::items(unreadable)), false);
}

void AppController::addBookmark(const QString &id) {
    if (m_picking) return;
    const auto problem = errorOf(Core::call({{"op", "bookmark_add"}, {"id", id}}));
    refreshPlaces();
    emit toast(problem.isEmpty() ? QStringLiteral("Added to the places.") : problem, false);
}
void AppController::removeBookmark(const QString &id) {
    if (m_picking) return;
    const auto problem = errorOf(Core::call({{"op", "bookmark_remove"}, {"id", id}}));
    refreshPlaces();
    emit toast(problem.isEmpty() ? QStringLiteral("Removed from the places.") : problem, false);
}
