// SPDX-License-Identifier: MIT
#include "picker.h"
#include "appcontroller.h"
#include "filesmodel.h"
#include "uris.h"
#include <QFile>
#include <QJsonArray>
#include <QRegularExpression>
#include <QStandardPaths>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

namespace {
bool present(const QByteArray &path) {
    struct stat info;
    return ::lstat(path.constData(), &info) == 0;
}
bool isDir(const QByteArray &path) {
    struct stat info;
    return ::stat(path.constData(), &info) == 0 && S_ISDIR(info.st_mode);
}
QByteArray under(const QString &dir, const QByteArray &name) {
    const auto path = PathId::toPath(dir);
    return path.endsWith('/') ? path + name : path + '/' + name;
}
// Usable as the name of a file, whatever bytes it is made of.
bool plainName(const QByteArray &name) {
    return !name.isEmpty() && name.size() <= 255 && name != "." && name != ".." && !name.contains('/') && !name.contains('\0');
}
// "a.tar.gz" and 2 make "a (2).tar.gz".
QByteArray numbered(const QByteArray &name, int n) {
    auto dot = name.lastIndexOf('.');
    if (dot > 4 && name.first(dot).endsWith(".tar")) dot -= 4;
    if (dot <= 0) dot = name.size();
    const auto number = " (" + QByteArray::number(n) + ')';
    const auto end = name.mid(dot);
    return name.left(qMax<qsizetype>(1, qMin(dot, 255 - number.size() - end.size()))) + number + end;
}
}

Picker::Picker(const PickRequest &request, AppController *app, FilesModel *files, QObject *parent)
    : QObject(parent), m_request(request), m_app(app), m_files(files), m_appName(nameOfApp(request.appId)) {
    if (m_request.filter >= m_request.filters.size()) m_request.filter = -1;
    if (!m_request.file.isEmpty()) m_rawName = Uris::nameOf(m_request.file);
    if (!m_request.name.isEmpty()) m_rawName = m_request.name.toUtf8();
    m_rawName = m_rawName.mid(m_rawName.lastIndexOf('/') + 1); // a path is not asked for
    m_name = QString::fromUtf8(m_rawName);
    connect(app, &AppController::dirChanged, this, &Picker::look);
    connect(app, &AppController::loadingChanged, this, &Picker::look);
}

QString Picker::mode() const {
    static const QStringList names{QStringLiteral("open"), QStringLiteral("folder"), QStringLiteral("save"), QStringLiteral("saveMany")};
    return names[m_request.mode];
}

QString Picker::acceptLabel() const {
    // "_Open" underlines a key on a desktop; "__" is one underscore.
    QString out;
    const auto text = m_request.acceptLabel.simplified();
    for (qsizetype i = 0; i < text.size(); ++i) {
        if (text[i] == '_' && ++i == text.size()) break;
        out += text[i];
    }
    return out;
}

QStringList Picker::filters() const {
    QStringList out;
    for (const auto &f : m_request.filters) out.append(f.name.simplified());
    return out;
}

void Picker::setFilter(int index) {
    if (index < 0 || index >= m_request.filters.size() || index == m_request.filter) return;
    m_request.filter = index;
    emit filterChanged();
}

QVariantList Picker::choices() const {
    QVariantList out;
    for (const auto &c : m_request.choices) {
        QVariantList options;
        for (const auto &o : c.options) options.append(QVariantMap{{"id", o.id}, {"label", o.label}});
        out.append(QVariantMap{{"id", c.id}, {"label", c.label}, {"options", options}, {"value", c.value}});
    }
    return out;
}

void Picker::setChoice(const QString &id, const QString &value) {
    for (auto &c : m_request.choices) {
        if (c.id != id || c.value == value) continue;
        const bool known = c.options.isEmpty() ? value == "true" || value == "false"
            : std::any_of(c.options.cbegin(), c.options.cend(), [&](const auto &o) { return o.id == value; });
        if (!known) return;
        c.value = value;
        emit choicesChanged();
    }
}

void Picker::openFirst() {
    for (const auto &id : {m_request.dir, m_request.file.isEmpty() ? QString() : m_request.file.section('/', 0, -2)})
        if (!id.isEmpty() && isDir(PathId::toPath(id))) return m_app->open(id);
    m_app->openFirst({});
}

void Picker::look() {
    const auto dir = PathId::toPath(m_app->dir());
    const bool can = ::access(dir.constData(), W_OK | X_OK) == 0;
    if (std::exchange(m_canWrite, can) != can) emit canWriteChanged();
}

// ---- Which files -----------------------------------------------------------

QString Picker::mimeOf(const QString &id, const QString &name) const {
    const auto byName = m_types.mimeTypeForFile(name, QMimeDatabase::MatchExtension);
    if (!byName.isDefault()) return byName.name();
    if (const auto known = m_sniffed.constFind(id); known != m_sniffed.cend()) return *known;
    // Only ordinary files, and never one that would make us wait.
    QByteArray head;
    const int fd = ::open(PathId::toPath(id).constData(), O_RDONLY | O_NONBLOCK | O_CLOEXEC | O_NOCTTY);
    if (fd >= 0) {
        struct stat info;
        if (::fstat(fd, &info) == 0 && S_ISREG(info.st_mode)) {
            head.resize(4096);
            head.truncate(qMax<ssize_t>(0, ::read(fd, head.data(), size_t(head.size()))));
        }
        ::close(fd);
    }
    return *m_sniffed.insert(id, m_types.mimeTypeForData(head).name());
}

bool Picker::accepts(const QString &id) const {
    const auto *entry = m_files->find(id);
    if (!entry || (entry->broken && m_request.mode != PickRequest::Save)) return false;
    if (entry->isDir) return true;
    if (m_request.mode == PickRequest::Folder || m_request.mode == PickRequest::SaveMany) return false;
    if (m_request.filter < 0) return true;
    const auto &rules = m_request.filters[m_request.filter].rules;
    return std::any_of(rules.cbegin(), rules.cend(), [&](const FilterRule &rule) {
        if (rule.type == 0) {
            // Upper and lower case count, as the portal's description says.
            const auto pattern = QRegularExpression::fromWildcard(rule.pattern, Qt::CaseSensitive, QRegularExpression::NonPathWildcardConversion);
            return pattern.match(entry->name).hasMatch();
        }
        if (rule.type != 1) return false;
        if (rule.pattern == "*" || rule.pattern == "*/*" || rule.pattern == "application/octet-stream") return true;
        const auto mime = mimeOf(id, entry->name);
        if (rule.pattern.endsWith("/*")) return mime.startsWith(QStringView(rule.pattern).chopped(1)) || entry->mime.startsWith(QStringView(rule.pattern).chopped(1));
        return entry->mime == rule.pattern || m_types.mimeTypeForName(mime).inherits(rule.pattern);
    });
}

// ---- Names to save as ------------------------------------------------------

QByteArray Picker::rawName(const QString &name) const { return name == m_name ? m_rawName : name.toUtf8(); }

void Picker::takeName(const QString &id) {
    m_rawName = Uris::nameOf(id);
    m_name = Uris::label(id);
    emit suggestedNameChanged(); // also for the same name: the field may say something else
}

QString Picker::nameProblem(const QString &name) const {
    const auto reply = Core::call({{"op", "check_name"}, {"dir", m_app->dir()}, {"name", name}});
    const auto problem = reply["error"].toObject();
    if (!problem.isEmpty() && problem["code"] != QLatin1String("exists")) return problem["message"].toString();
    const auto raw = rawName(name);
    if (!plainName(raw)) return QStringLiteral("This name cannot be used.");
    if (isDir(under(m_app->dir(), raw))) return QStringLiteral("A folder has this name.");
    return {};
}

bool Picker::replaces(const QString &name) const { return present(under(m_app->dir(), rawName(name))); }

QStringList Picker::saveIds(int *renamed) const {
    QStringList out;
    int others = 0;
    for (const auto &name : m_request.names) {
        if (!plainName(name)) return {};
        auto free = name;
        for (int n = 1; n < 10000 && (present(under(m_app->dir(), free)) || out.contains(PathId::fromPath(under(m_app->dir(), free)))); ++n)
            free = numbered(name, n);
        others += free != name;
        out.append(PathId::fromPath(under(m_app->dir(), free)));
    }
    if (renamed) *renamed = others;
    return out;
}

int Picker::renamedHere() const {
    int n = 0;
    saveIds(&n);
    return n;
}

// ---- The answer ------------------------------------------------------------

bool Picker::choose(const QStringList &ids) {
    if (m_request.mode != PickRequest::Open || ids.isEmpty() || (ids.size() > 1 && !m_request.multiple)) return false;
    bool writable = true;
    for (const auto &id : ids) {
        const auto *entry = m_files->find(id);
        if (!entry || entry->isDir || !accepts(id)) return false;
        writable = writable && ::access(PathId::toPath(id).constData(), W_OK) == 0;
    }
    return answer(ids, writable);
}
bool Picker::chooseFolder() {
    if (m_request.mode != PickRequest::Folder || !isDir(PathId::toPath(m_app->dir()))) return false;
    return answer({m_app->dir()}, m_canWrite);
}
bool Picker::save(const QString &name) {
    if (m_request.mode != PickRequest::Save || !m_canWrite || !nameProblem(name).isEmpty()) return false;
    return answer({PathId::fromPath(under(m_app->dir(), rawName(name)))}, true);
}
bool Picker::saveAll() {
    if (m_request.mode != PickRequest::SaveMany || !m_canWrite) return false;
    const auto ids = saveIds(nullptr);
    return !ids.isEmpty() && answer(ids, true);
}
void Picker::cancel() {
    if (!std::exchange(m_answered, true)) emit answered({{"response", 1}});
}
bool Picker::answer(const QStringList &ids, bool writable) {
    if (std::exchange(m_answered, true)) return false;
    QJsonObject chosen;
    for (const auto &c : m_request.choices) chosen[c.id] = c.value;
    emit answered({{"response", 0}, {"ids", QJsonArray::fromStringList(ids)}, {"writable", writable},
                   {"filter", m_request.filter}, {"choices", chosen}, {"dir", m_app->dir()}});
    return true;
}

QString Picker::nameOfApp(const QString &appId) {
    if (appId.isEmpty() || appId.contains('/')) return {};
    const auto entry = QStandardPaths::locate(QStandardPaths::GenericDataLocation, QStringLiteral("applications/%1.desktop").arg(appId));
    QFile file(entry);
    if (entry.isEmpty() || !file.open(QIODevice::ReadOnly)) return appId;
    bool inside = false;
    while (!file.atEnd()) {
        const auto line = QString::fromUtf8(file.readLine(4096)).trimmed();
        if (line.startsWith('[')) inside = line == QLatin1String("[Desktop Entry]");
        else if (inside && line.section('=', 0, 0).trimmed() == QLatin1String("Name")) return line.section('=', 1).trimmed();
    }
    return appId;
}
