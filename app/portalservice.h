// SPDX-License-Identifier: MIT
#pragma once
#include "pickrequest.h"
#include <QDBusConnection>
#include <QDBusContext>
#include <QDBusMessage>
#include <QDBusObjectPath>
#include <QDBusServiceWatcher>
#include <QHash>
#include <QPointer>
#include <QProcess>
#include <QTimer>

// The file dialogs of all apps: xdg-desktop-portal's FileChooser backend
// (`omafiles --portal`).
//
// This process shows nothing and stays up. Each dialog is a process of its own
// (`omafiles --pick`), so one that crashes or hangs takes down neither another
// app's dialog nor the user's own Omafiles, and its caller still gets an
// answer. The request goes to the dialog's standard input, which then stays
// open for as long as the dialog is wanted; the answer comes back as a line.

class PickSession;

class PortalService : public QObject, protected QDBusContext {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.impl.portal.FileChooser")
public:
    explicit PortalService(QObject *parent = nullptr);
    bool own();
public slots:
    Q_SCRIPTABLE uint OpenFile(const QDBusObjectPath &handle, const QString &app_id, const QString &parent_window,
                               const QString &title, const QVariantMap &options, QVariantMap &results);
    Q_SCRIPTABLE uint SaveFile(const QDBusObjectPath &handle, const QString &app_id, const QString &parent_window,
                               const QString &title, const QVariantMap &options, QVariantMap &results);
    Q_SCRIPTABLE uint SaveFiles(const QDBusObjectPath &handle, const QString &app_id, const QString &parent_window,
                                const QString &title, const QVariantMap &options, QVariantMap &results);
private:
    void begin(const char *method, const QDBusObjectPath &handle, const QString &appId, const QString &title, const QVariantMap &options);
    QList<QPointer<PickSession>> m_sessions;
    QHash<QString, QString> m_lastDir; // by app, until this process ends
};

// One request, from the call to its answer. Also its Request object on the bus.
class PickSession : public QObject, protected QDBusContext {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.impl.portal.Request")
    Q_PROPERTY(uint version READ version)
public:
    PickSession(const PickRequest &request, const QDBusMessage &call, const QDBusConnection &bus, const QString &path, QObject *parent);
    ~PickSession() override;
    uint version() const { return 2; }
    void begin();
public slots:
    Q_SCRIPTABLE void Close();
signals:
    void answered(const QString &dir); // where it ended; empty if nothing was chosen
private:
    void read();
    void finish(const QJsonObject &answer);
    PickRequest m_request;
    QDBusMessage m_call;
    QDBusConnection m_bus;
    QString m_path;
    QDBusServiceWatcher m_caller;
    QProcess m_dialog;
    QTimer m_start;
    bool m_finished = false;
};

int runPortal(int argc, char **argv);
