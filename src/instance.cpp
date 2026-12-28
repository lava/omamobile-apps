// SPDX-License-Identifier: MIT
#include "instance.h"
#include <QDBusConnection>
#include <QDBusMessage>

Instance::Instance(const QString &service, QObject *parent)
    : QObject(parent), m_service(service), m_path('/' + service.section('.', -1)) {}

bool Instance::handOver(const QString &argument) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) return false;
    // The object first: whoever finds the name taken must find it there.
    bus.registerObject(m_path, m_service, this, QDBusConnection::ExportScriptableSlots);
    if (bus.registerService(m_service)) return false;
    auto message = QDBusMessage::createMethodCall(m_service, m_path, m_service, QStringLiteral("Open"));
    message << argument << qEnvironmentVariable("XDG_ACTIVATION_TOKEN");
    // If it does not answer (hung, or just leaving), run on our own.
    return bus.call(message, QDBus::Block, 3000).type() == QDBusMessage::ReplyMessage;
}

void Instance::Open(const QString &argument, const QString &activationToken) {
    // Qt's Wayland plugin uses this token to be allowed to come to the front.
    if (!activationToken.isEmpty()) qputenv("XDG_ACTIVATION_TOKEN", activationToken.toUtf8());
    emit openRequested(argument);
}
