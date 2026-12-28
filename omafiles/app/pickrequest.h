// SPDX-License-Identifier: MIT
#pragma once
#include <QByteArrayList>
#include <QDBusArgument>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QVariantMap>

// What an app asks of a file dialog, as org.freedesktop.portal.FileChooser
// describes it, and its way over D-Bus and through a pipe.

struct FilterRule { // (us)
    quint32 type = 0; // 0 a glob pattern, 1 a MIME type
    QString pattern;
    bool operator==(const FilterRule &) const = default;
};
struct FileFilter { // (sa(us))
    QString name;
    QList<FilterRule> rules;
    bool operator==(const FileFilter &) const = default;
};
struct ChoiceOption { QString id, label; };    // (ss)
struct FileChoice {                            // (ssa(ss)s)
    QString id, label;
    QList<ChoiceOption> options;               // none: a yes or no
    QString value;
};
Q_DECLARE_METATYPE(FilterRule)
Q_DECLARE_METATYPE(FileFilter)
Q_DECLARE_METATYPE(ChoiceOption)
Q_DECLARE_METATYPE(FileChoice)
QDBusArgument &operator<<(QDBusArgument &, const FilterRule &);
const QDBusArgument &operator>>(const QDBusArgument &, FilterRule &);
QDBusArgument &operator<<(QDBusArgument &, const FileFilter &);
const QDBusArgument &operator>>(const QDBusArgument &, FileFilter &);
QDBusArgument &operator<<(QDBusArgument &, const ChoiceOption &);
const QDBusArgument &operator>>(const QDBusArgument &, ChoiceOption &);
QDBusArgument &operator<<(QDBusArgument &, const FileChoice &);
const QDBusArgument &operator>>(const QDBusArgument &, FileChoice &);

struct PickRequest {
    enum Mode { Open, Folder, Save, SaveMany };
    Mode mode = Open;
    bool multiple = false;
    QString appId, title, acceptLabel, name; // `name` is a name to save as
    QString dir, file;                       // ids; `file` is the one being saved again
    QList<FileFilter> filters;
    int filter = -1;
    QList<FileChoice> choices;
    QByteArrayList names;                    // for SaveMany, as raw bytes

    static void registerTypes(); // before any of this meets D-Bus
    // An option of a wrong type is left out, as if it had not been given.
    // `method` is OpenFile, SaveFile or SaveFiles.
    static PickRequest fromOptions(const QString &method, const QString &appId, const QString &title, const QVariantMap &options);
    QJsonObject toJson() const;
    static PickRequest fromJson(const QJsonObject &);

    // The answer of the dialog as the portal's response code and `results`.
    quint32 results(const QJsonObject &answer, QVariantMap &out) const;
};
