// SPDX-License-Identifier: MIT
#pragma once
#include "pickrequest.h"
#include <QHash>
#include <QMimeDatabase>
#include <QObject>
#include <QStringList>
#include <functional>

class AppController;
class FilesModel;

// `picker` in QML (docs/CONTRACT.md, section 5): one file dialog, what may be
// chosen in it and its answer. It only names files; the calling app opens or
// writes them.
class Picker : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString mode READ mode CONSTANT) // open, folder, save, saveMany
    Q_PROPERTY(bool multiple READ multiple CONSTANT)
    Q_PROPERTY(QString title READ title CONSTANT)
    Q_PROPERTY(QString appName READ appName CONSTANT) // empty when not known
    Q_PROPERTY(QString acceptLabel READ acceptLabel CONSTANT) // empty: the interface's own word
    Q_PROPERTY(QStringList filters READ filters CONSTANT)
    Q_PROPERTY(int filter READ filter WRITE setFilter NOTIFY filterChanged)
    Q_PROPERTY(QVariantList choices READ choices NOTIFY choicesChanged)
    Q_PROPERTY(QString suggestedName READ suggestedName NOTIFY suggestedNameChanged)
    Q_PROPERTY(int fileCount READ fileCount CONSTANT) // for saveMany
    Q_PROPERTY(bool canWrite READ canWrite NOTIFY canWriteChanged) // into the folder shown
public:
    Picker(const PickRequest &request, AppController *app, FilesModel *files, QObject *parent = nullptr);

    QString mode() const;
    bool multiple() const { return m_request.multiple; }
    QString title() const { return m_request.title.simplified(); }
    QString appName() const { return m_appName; }
    QString acceptLabel() const;
    QStringList filters() const;
    int filter() const { return m_request.filter; }
    void setFilter(int index);
    QVariantList choices() const;
    QString suggestedName() const { return m_name; }
    int fileCount() const { return int(m_request.names.size()); }
    bool canWrite() const { return m_canWrite; }

    // Opens the folder to begin with.
    void openFirst();

    // Whether this file of the list may be chosen; a folder may always be opened.
    Q_INVOKABLE bool accepts(const QString &id) const;
    Q_INVOKABLE void setChoice(const QString &id, const QString &value);
    // Take over the name of a file in the list, to save in its place.
    Q_INVOKABLE void takeName(const QString &id);
    Q_INVOKABLE QString nameProblem(const QString &name) const; // "" fine
    Q_INVOKABLE bool replaces(const QString &name) const;
    // How many of the files to save would get another name, as theirs is taken here.
    Q_INVOKABLE int renamedHere() const;

    // Each ends the dialog. False if it cannot be, and the dialog stays.
    Q_INVOKABLE bool choose(const QStringList &ids);
    Q_INVOKABLE bool chooseFolder();
    Q_INVOKABLE bool save(const QString &name);
    Q_INVOKABLE bool saveAll();
    Q_INVOKABLE void cancel();

    // The name of an installed app, from its desktop entry.
    static QString nameOfApp(const QString &appId);
signals:
    void filterChanged();
    void choicesChanged();
    void suggestedNameChanged();
    void canWriteChanged();
    void answered(const QJsonObject &answer); // once
private:
    QByteArray rawName(const QString &name) const;
    QString mimeOf(const QString &id, const QString &name) const;
    QStringList saveIds(int *renamed) const;
    void look(); // at the folder shown
    bool answer(const QStringList &ids, bool writable);
    PickRequest m_request;
    AppController *m_app;
    FilesModel *m_files;
    QString m_appName, m_name; // m_name: suggested, as shown
    QByteArray m_rawName;      // the same, as on the disk
    bool m_canWrite = false, m_answered = false;
    QMimeDatabase m_types;
    mutable QHash<QString, QString> m_sniffed; // by id, where the name says nothing
};

// `omafiles --pick`: reads a request (portalservice.h), shows the dialog and
// writes the answer. `shown` lets a test at the window.
class QQuickWindow;
int runPicker(int argc, char **argv, const std::function<void(QQuickWindow *)> &shown = {});
