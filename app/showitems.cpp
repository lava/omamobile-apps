// SPDX-License-Identifier: MIT
#include "showitems.h"
#include "uris.h"
#include <QCoreApplication>
#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QDBusServiceWatcher>
#include <QFile>
#include <QProcess>
#include <QStandardPaths>
#include <cstdio>

namespace {
const QString app = QStringLiteral("org.omamobile.Files");
const QString showPath = QStringLiteral("/Show");
const QString showInterface = QStringLiteral("org.omamobile.Files.Show");
const QString manager = QStringLiteral("org.freedesktop.FileManager1");
// A command line has its limits. What is beyond them is not marked, the folder shows it all the same.
constexpr int maxItems = 200, maxLength = 64 * 1024;

QDBusMessage showCall(const ShowRequest &request, const QString &token) {
    auto message = QDBusMessage::createMethodCall(app, showPath, showInterface, QStringLiteral("Show"));
    message << request.form << request.ids << token;
    message.setAutoStartService(false);
    return message;
}
bool running() { return QDBusConnection::sessionBus().interface()->isServiceRegistered(app); }
QString launcher() {
    return qEnvironmentVariableIsEmpty("HYPRLAND_INSTANCE_SIGNATURE")
        ? QString() : QStandardPaths::findExecutable(QStringLiteral("omamobile-launch"));
}
}

ShowTarget::ShowTarget(QObject *parent) : QObject(parent) {
    auto bus = QDBusConnection::sessionBus();
    if (bus.isConnected()) bus.registerObject(showPath, this, QDBusConnection::ExportScriptableSlots);
}

bool ShowTarget::handOver(const ShowRequest &request) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected() || !running()) return false;
    return bus.call(showCall(request, qEnvironmentVariable("XDG_ACTIVATION_TOKEN")), QDBus::Block, 3000).type()
        == QDBusMessage::ReplyMessage;
}

void ShowTarget::Show(const QString &form, const QStringList &ids, const QString &activationToken) {
    // Qt's Wayland plugin uses this token to be allowed to come to the front.
    if (!activationToken.isEmpty()) qputenv("XDG_ACTIVATION_TOKEN", activationToken.toUtf8());
    if (ShowRequest::known(form) && !ids.isEmpty()) emit requested(form, ids);
}

FileManager1::FileManager1(QObject *parent) : QObject(parent) {
    m_idle.setSingleShot(true);
    m_idle.setInterval(20000);
    connect(&m_idle, &QTimer::timeout, this, [this] {
        // Give the name up first and hear out what still came in; the next call starts a new helper.
        QDBusConnection::sessionBus().unregisterService(manager);
        QTimer::singleShot(200, this, [this] { if (!m_busy) QCoreApplication::quit(); else m_idle.start(); });
    });
    m_idle.start();
    // How long a started Omafiles may take to appear.
    m_patience.setSingleShot(true);
    m_patience.setInterval(20000);
    const auto done = [this] {
        if (!m_busy) return;
        m_patience.stop();
        m_busy = false;
        next();
    };
    connect(&m_patience, &QTimer::timeout, this, done);
    auto *watcher = new QDBusServiceWatcher(app, QDBusConnection::sessionBus(), QDBusServiceWatcher::WatchForRegistration, this);
    connect(watcher, &QDBusServiceWatcher::serviceRegistered, this, [this, done] { if (m_patience.isActive()) done(); });
}

bool FileManager1::own() {
    auto bus = QDBusConnection::sessionBus();
    return bus.isConnected() && bus.registerObject('/' + QString(manager).replace('.', '/'), this, QDBusConnection::ExportScriptableSlots)
        && bus.registerService(manager);
}

void FileManager1::take(const QString &form, const QStringList &uris, const QString &token) {
    m_idle.start();
    ShowRequest request{form, {}};
    qsizetype length = 0;
    for (const auto &uri : uris) {
        const auto id = Uris::toId(uri);
        if (id.isEmpty() || request.ids.contains(id)) continue;
        length += id.size() + 8;
        if (request.ids.size() == maxItems || length > maxLength) break;
        request.ids.append(id);
    }
    if (request.ids.isEmpty()) return; // nothing on this machine; not worth a complaint
    m_calls.enqueue({request, token});
    // After the caller has its answer.
    QMetaObject::invokeMethod(this, [this] { next(); }, Qt::QueuedConnection);
}

// One at a time, so that two quick calls do not start two of them.
void FileManager1::next() {
    if (m_busy || m_calls.isEmpty()) return;
    m_busy = true;
    m_idle.start();
    const auto call = m_calls.dequeue();
    if (!running()) return start(call.request);
    auto *watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(showCall(call.request, call.token), 3000), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, watcher, request = call.request] {
        watcher->deleteLater();
        // Hung, just leaving, or a version that does not know this.
        if (watcher->isError()) return start(request);
        focus();
        m_busy = false;
        next();
    });
}

// A token is often missing, and without one Hyprland keeps a window where it is.
void FileManager1::focus() {
    if (const auto launch = launcher(); !launch.isEmpty()) QProcess::startDetached(launch, {QStringLiteral("app"), app});
}

void FileManager1::start(const ShowRequest &request) {
    QStringList command;
    if (const auto launch = launcher(); !launch.isEmpty()) {
        command = {launch, QStringLiteral("cmd"), QStringLiteral("--")};
    } else if (QFile::exists(qEnvironmentVariable("XDG_RUNTIME_DIR") + QStringLiteral("/systemd/private"))) {
        const auto run = QStandardPaths::findExecutable(QStringLiteral("systemd-run"));
        if (!run.isEmpty()) command = {run, QStringLiteral("--user"), QStringLiteral("--scope"), QStringLiteral("--quiet"),
                                       QStringLiteral("--collect"), QStringLiteral("--")};
    }
    command << QCoreApplication::applicationFilePath() << QStringLiteral("--show") << request.form;
    for (const auto &id : request.ids) command << Uris::fromId(id);
    m_patience.start();
    const auto program = command.takeFirst();
    if (!QProcess::startDetached(program, command)) {
        std::fprintf(stderr, "omafiles: could not start %s\n", qPrintable(program));
        m_patience.stop();
        m_busy = false;
        next();
    }
}

int runFileManager1(int argc, char **argv) {
    QCoreApplication application(argc, argv);
    FileManager1 service;
    if (!service.own()) return 0;
    return application.exec();
}
