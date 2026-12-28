// SPDX-License-Identifier: MIT
#include "pickrequest.h"
#include "uris.h"
#include <QDBusMetaType>
#include <QJsonArray>
#include <mutex>

QDBusArgument &operator<<(QDBusArgument &a, const FilterRule &r) {
    a.beginStructure(); a << r.type << r.pattern; a.endStructure();
    return a;
}
const QDBusArgument &operator>>(const QDBusArgument &a, FilterRule &r) {
    a.beginStructure(); a >> r.type >> r.pattern; a.endStructure();
    return a;
}
QDBusArgument &operator<<(QDBusArgument &a, const FileFilter &f) {
    a.beginStructure(); a << f.name << f.rules; a.endStructure();
    return a;
}
const QDBusArgument &operator>>(const QDBusArgument &a, FileFilter &f) {
    a.beginStructure(); a >> f.name >> f.rules; a.endStructure();
    return a;
}
QDBusArgument &operator<<(QDBusArgument &a, const ChoiceOption &o) {
    a.beginStructure(); a << o.id << o.label; a.endStructure();
    return a;
}
const QDBusArgument &operator>>(const QDBusArgument &a, ChoiceOption &o) {
    a.beginStructure(); a >> o.id >> o.label; a.endStructure();
    return a;
}
QDBusArgument &operator<<(QDBusArgument &a, const FileChoice &c) {
    a.beginStructure(); a << c.id << c.label << c.options << c.value; a.endStructure();
    return a;
}
const QDBusArgument &operator>>(const QDBusArgument &a, FileChoice &c) {
    a.beginStructure(); a >> c.id >> c.label >> c.options >> c.value; a.endStructure();
    return a;
}

void PickRequest::registerTypes() {
    static std::once_flag once;
    std::call_once(once, [] {
        qDBusRegisterMetaType<FilterRule>();
        qDBusRegisterMetaType<QByteArrayList>();
        qDBusRegisterMetaType<QList<FilterRule>>();
        qDBusRegisterMetaType<FileFilter>();
        qDBusRegisterMetaType<QList<FileFilter>>();
        qDBusRegisterMetaType<ChoiceOption>();
        qDBusRegisterMetaType<QList<ChoiceOption>>();
        qDBusRegisterMetaType<FileChoice>();
        qDBusRegisterMetaType<QList<FileChoice>>();
    });
}

namespace {
template <class T> T option(const QVariantMap &options, const char *key, const char *signature) {
    const auto value = options.value(QLatin1String(key));
    if (value.metaType() == QMetaType::fromType<QDBusArgument>()) {
        const auto argument = value.value<QDBusArgument>();
        return argument.currentSignature() == QLatin1String(signature) ? qdbus_cast<T>(argument) : T();
    }
    return value.metaType() == QMetaType::fromType<T>() ? value.value<T>() : T();
}
// The portal ends its byte strings with a NUL.
QByteArray upToNul(const QByteArray &bytes) { return bytes.left(qstrnlen(bytes.constData(), bytes.size())); }

QJsonObject filterJson(const FileFilter &f) {
    QJsonArray rules;
    for (const auto &r : f.rules) rules.append(QJsonObject{{"type", int(r.type)}, {"pattern", r.pattern}});
    return {{"name", f.name}, {"rules", rules}};
}
}

PickRequest PickRequest::fromOptions(const QString &method, const QString &appId, const QString &title, const QVariantMap &o) {
    PickRequest r;
    r.appId = appId;
    r.title = title;
    r.acceptLabel = option<QString>(o, "accept_label", "s");
    r.mode = method == QLatin1String("SaveFile") ? Save : method == QLatin1String("SaveFiles") ? SaveMany
           : option<bool>(o, "directory", "b") ? Folder : Open;
    r.multiple = r.mode == Open && option<bool>(o, "multiple", "b");
    r.dir = Uris::idOf(upToNul(option<QByteArray>(o, "current_folder", "ay")));
    r.choices = option<QList<FileChoice>>(o, "choices", "a(ssa(ss)s)");
    for (auto &c : r.choices)
        if (c.options.isEmpty()) c.value = c.value == QLatin1String("true") ? c.value : QStringLiteral("false");
        else if (std::none_of(c.options.cbegin(), c.options.cend(), [&](const auto &x) { return x.id == c.value; })) c.value = c.options.first().id;
    if (r.mode == Open || r.mode == Save) {
        r.filters = option<QList<FileFilter>>(o, "filters", "a(sa(us))");
        if (const auto current = option<FileFilter>(o, "current_filter", "(sa(us))"); !current.rules.isEmpty()) {
            r.filter = int(r.filters.indexOf(current));
            if (r.filter < 0) { r.filter = 0; r.filters.prepend(current); }
        } else if (!r.filters.isEmpty()) r.filter = 0;
    }
    if (r.mode == Save) {
        r.name = option<QString>(o, "current_name", "s");
        r.file = Uris::idOf(upToNul(option<QByteArray>(o, "current_file", "ay")));
    }
    if (r.mode == SaveMany)
        for (const auto &name : option<QByteArrayList>(o, "files", "aay")) r.names.append(upToNul(name));
    return r;
}

QJsonObject PickRequest::toJson() const {
    QJsonArray fs, cs, ns;
    for (const auto &f : filters) fs.append(filterJson(f));
    for (const auto &c : choices) {
        QJsonArray options;
        for (const auto &x : c.options) options.append(QJsonObject{{"id", x.id}, {"label", x.label}});
        cs.append(QJsonObject{{"id", c.id}, {"label", c.label}, {"options", options}, {"value", c.value}});
    }
    for (const auto &n : names) ns.append(QString::fromLatin1(n.toPercentEncoding()));
    return {{"mode", int(mode)}, {"multiple", multiple}, {"app", appId}, {"title", title}, {"accept", acceptLabel},
            {"name", name}, {"dir", dir}, {"file", file}, {"filters", fs}, {"filter", filter}, {"choices", cs}, {"names", ns}};
}

PickRequest PickRequest::fromJson(const QJsonObject &o) {
    PickRequest r;
    r.mode = Mode(qBound(0, o["mode"].toInt(), 3));
    r.multiple = o["multiple"].toBool();
    r.appId = o["app"].toString();
    r.title = o["title"].toString();
    r.acceptLabel = o["accept"].toString();
    r.name = o["name"].toString();
    r.dir = o["dir"].toString();
    r.file = o["file"].toString();
    r.filter = o["filter"].toInt(-1);
    for (const QJsonValue f : o["filters"].toArray()) {
        FileFilter filter{f["name"].toString(), {}};
        for (const QJsonValue x : f["rules"].toArray()) filter.rules.append({quint32(x["type"].toInt()), x["pattern"].toString()});
        r.filters.append(filter);
    }
    for (const QJsonValue c : o["choices"].toArray()) {
        FileChoice choice{c["id"].toString(), c["label"].toString(), {}, c["value"].toString()};
        for (const QJsonValue x : c["options"].toArray()) choice.options.append({x["id"].toString(), x["label"].toString()});
        r.choices.append(choice);
    }
    for (const QJsonValue n : o["names"].toArray()) r.names.append(QByteArray::fromPercentEncoding(n.toString().toLatin1()));
    return r;
}

quint32 PickRequest::results(const QJsonObject &answer, QVariantMap &out) const {
    const int response = answer["response"].toInt(2);
    if (response != 0) return response == 1 ? 1 : 2;
    QStringList uris;
    for (const QJsonValue id : answer["ids"].toArray())
        if (id.toString().startsWith('/')) uris.append(Uris::fromId(id.toString()));
    if (uris.isEmpty()) return 2;
    out.insert(QStringLiteral("uris"), uris);
    QList<ChoiceOption> chosen; // pairs of strings, as an option is
    const auto values = answer["choices"].toObject();
    for (const auto &c : choices) chosen.append({c.id, values[c.id].toString(c.value)});
    if (!chosen.isEmpty()) out.insert(QStringLiteral("choices"), QVariant::fromValue(chosen));
    const int index = answer["filter"].toInt(-1);
    if (index >= 0 && index < filters.size()) out.insert(QStringLiteral("current_filter"), QVariant::fromValue(filters[index]));
    if (mode == Open || mode == Folder) out.insert(QStringLiteral("writable"), answer["writable"].toBool());
    return 0;
}
