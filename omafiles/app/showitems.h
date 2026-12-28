// SPDX-License-Identifier: MIT
#pragma once
#include <QObject>
#include <QQueue>
#include <QStringList>
#include <QTimer>

// "Show in folder" for other programs.
//
// org.freedesktop.FileManager1 is served by a small process of its own
// (`omafiles --file-manager1`, started by D-Bus and gone again after a while).
// It passes each call to the running Omafiles, or starts one the way the phone
// starts every app: on a screen and in a systemd scope of its own. An Omafiles
// that D-Bus started itself would open on top of the calling app, and all that
// was opened from it would end with its unit.

// What to show. `form` is "items", "folders" or "properties".
struct ShowRequest {
    QString form;
    QStringList ids;
    static bool known(const QString &form) { return form == "items" || form == "folders" || form == "properties"; }
};

// In the app: takes such requests from the helper or from a second start.
class ShowTarget : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.omamobile.Files.Show")
public:
    // Make it before the app takes its D-Bus name: whoever finds the name must find this.
    explicit ShowTarget(QObject *parent = nullptr);
    // True if a running Omafiles took it over.
    static bool handOver(const ShowRequest &request);
public slots:
    Q_SCRIPTABLE void Show(const QString &form, const QStringList &ids, const QString &activationToken);
signals:
    void requested(const QString &form, const QStringList &ids);
};

// In the helper.
class FileManager1 : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.FileManager1")
public:
    explicit FileManager1(QObject *parent = nullptr);
    // False if another file manager has the name; that is its good right.
    bool own();
public slots:
    Q_SCRIPTABLE void ShowFolders(const QStringList &uris, const QString &startupId) { take(QStringLiteral("folders"), uris, startupId); }
    Q_SCRIPTABLE void ShowItems(const QStringList &uris, const QString &startupId) { take(QStringLiteral("items"), uris, startupId); }
    Q_SCRIPTABLE void ShowItemProperties(const QStringList &uris, const QString &startupId) { take(QStringLiteral("properties"), uris, startupId); }
private:
    struct Call { ShowRequest request; QString token; };
    void take(const QString &form, const QStringList &uris, const QString &token);
    void next();
    void start(const ShowRequest &request);
    void focus();
    QQueue<Call> m_calls;
    bool m_busy = false;
    QTimer m_idle, m_patience;
};

// The helper's main().
int runFileManager1(int argc, char **argv);
