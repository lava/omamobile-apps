// SPDX-License-Identifier: MIT
#include "portalservice.h"
#include <QCoreApplication>
#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDBusError>
#include <QJsonDocument>
#include <cstdio>

namespace {
const QString service = QStringLiteral("org.freedesktop.impl.portal.desktop.omafiles");
const QString desktopPath = QStringLiteral("/org/freedesktop/portal/desktop");
// More dialogs than anybody can want; an app that asks in a loop must not fill the phone.
constexpr int maxDialogs = 8;
const QJsonObject failed{{"response", 2}};
}

PortalService::PortalService(QObject *parent) : QObject(parent) { PickRequest::registerTypes(); }

bool PortalService::own() {
    auto bus = QDBusConnection::sessionBus();
    return bus.isConnected() && bus.registerObject(desktopPath, this, QDBusConnection::ExportScriptableContents)
        && bus.registerService(service);
}

uint PortalService::OpenFile(const QDBusObjectPath &handle, const QString &app_id, const QString &, const QString &title,
                             const QVariantMap &options, QVariantMap &) {
    begin("OpenFile", handle, app_id, title, options);
    return 2;
}
uint PortalService::SaveFile(const QDBusObjectPath &handle, const QString &app_id, const QString &, const QString &title,
                             const QVariantMap &options, QVariantMap &) {
    begin("SaveFile", handle, app_id, title, options);
    return 2;
}
uint PortalService::SaveFiles(const QDBusObjectPath &handle, const QString &app_id, const QString &, const QString &title,
                              const QVariantMap &options, QVariantMap &) {
    begin("SaveFiles", handle, app_id, title, options);
    return 2;
}

// The parent window and `modal` are not used: the phone shows one window at a
// time, and a dialog with a parent would float there at a desktop's size.
void PortalService::begin(const char *method, const QDBusObjectPath &handle, const QString &appId, const QString &title,
                          const QVariantMap &options) {
    setDelayedReply(true);
    auto request = PickRequest::fromOptions(QLatin1String(method), appId, title, options);
    if (request.dir.isEmpty() && request.file.isEmpty()) request.dir = m_lastDir.value(appId);
    m_sessions.removeAll(nullptr);
    if (m_sessions.size() >= maxDialogs) {
        connection().send(message().createErrorReply(QDBusError::LimitsExceeded, QStringLiteral("Too many file dialogs are open.")));
        return;
    }
    auto *session = new PickSession(request, message(), connection(), handle.path(), this);
    // Fails for a handle that is in use, and must then leave the other dialog alone.
    if (!connection().registerObject(handle.path(), session, QDBusConnection::ExportScriptableSlots | QDBusConnection::ExportAllProperties)) {
        connection().send(message().createErrorReply(QDBusError::InvalidArgs, QStringLiteral("This handle cannot be used.")));
        delete session;
        return;
    }
    connect(session, &PickSession::answered, this, [this, appId](const QString &dir) {
        if (!dir.isEmpty()) m_lastDir.insert(appId, dir);
    });
    m_sessions.append(session);
    session->begin();
}

PickSession::PickSession(const PickRequest &request, const QDBusMessage &call, const QDBusConnection &bus, const QString &path, QObject *parent)
    : QObject(parent), m_request(request), m_call(call), m_bus(bus), m_path(path),
      m_caller(call.service(), bus, QDBusServiceWatcher::WatchForUnregistration) {
    m_start.setSingleShot(true);
    m_start.setInterval(30000);
}

PickSession::~PickSession() {
    if (m_dialog.state() == QProcess::NotRunning) return;
    m_dialog.disconnect(this);
    m_dialog.kill();
    m_dialog.waitForFinished(1000);
}

void PickSession::begin() {
    m_bus.send(QDBusMessage::createTargetedSignal(m_call.service(), m_path, QStringLiteral("org.freedesktop.impl.portal.Request"),
                                                  QStringLiteral("Created")));
    // Nobody is left to answer when the portal itself goes; it closes the dialogs of apps that go.
    connect(&m_caller, &QDBusServiceWatcher::serviceUnregistered, this, [this] { finish(failed); });
    if (!m_bus.interface()->isServiceRegistered(m_call.service())) { // gone already
        finish(failed);
        return deleteLater();
    }
    connect(&m_dialog, &QProcess::readyReadStandardOutput, this, &PickSession::read);
    connect(&m_dialog, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart) { finish(failed); deleteLater(); }
    });
    connect(&m_dialog, &QProcess::finished, this, [this] {
        read();
        if (!m_finished) std::fprintf(stderr, "omafiles: a file dialog ended without an answer\n");
        finish(failed);
        deleteLater();
    });
    connect(&m_start, &QTimer::timeout, this, [this] {
        std::fprintf(stderr, "omafiles: a file dialog did not appear in time\n");
        finish(failed);
    });
    m_start.start();
    m_dialog.setProcessChannelMode(QProcess::ForwardedErrorChannel);
    m_dialog.start(QCoreApplication::applicationFilePath(), {QStringLiteral("--pick")});
    m_dialog.write(QJsonDocument(m_request.toJson()).toJson(QJsonDocument::Compact) + '\n');
}

void PickSession::read() {
    while (m_dialog.canReadLine()) {
        const auto line = QJsonDocument::fromJson(m_dialog.readLine()).object();
        if (line.contains("ready")) m_start.stop();
        else if (line.contains("response")) finish(line);
    }
}

void PickSession::Close() {
    // The portal's to call, and nobody else's.
    if (calledFromDBus() && message().service() != m_call.service())
        return sendErrorReply(QDBusError::AccessDenied, QStringLiteral("This request belongs to somebody else."));
    finish(failed);
}

void PickSession::finish(const QJsonObject &answer) {
    if (m_finished) return;
    m_finished = true;
    m_start.stop();
    QVariantMap results;
    const uint response = m_request.results(answer, results);
    m_bus.send(m_call.createReply({response, results}));
    m_bus.unregisterObject(m_path);
    emit answered(response == 0 ? answer["dir"].toString() : QString());
    if (m_dialog.state() == QProcess::NotRunning) return;
    m_dialog.closeWriteChannel(); // its sign to go
    QTimer::singleShot(3000, this, [this] { m_dialog.kill(); });
}

int runPortal(int argc, char **argv) {
    // No QGuiApplication: that would ask xdg-desktop-portal for its settings,
    // which is waiting for this process when it starts.
    QCoreApplication application(argc, argv);
    PortalService portal;
    if (!portal.own()) {
        std::fputs("omafiles: the file dialog service runs already, or there is no session bus\n", stderr);
        return 1;
    }
    return application.exec();
}
