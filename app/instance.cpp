// SPDX-License-Identifier: MIT
#include "instance.h"
#include <QDBusConnection>
#include <QDBusMessage>

namespace {
const QString service = QStringLiteral("org.omamobile.Files");
const QString path = QStringLiteral("/Files");
}

bool Instance::handOver(const QString &id) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) return false;
    // The object first: whoever finds the name taken must find it there.
    bus.registerObject(path, this, QDBusConnection::ExportScriptableSlots);
    if (bus.registerService(service)) return false;
    auto message = QDBusMessage::createMethodCall(service, path, service, QStringLiteral("Open"));
    message << id << qEnvironmentVariable("XDG_ACTIVATION_TOKEN");
    // If it does not answer (hung, or just leaving), run on our own.
    return bus.call(message, QDBus::Block, 3000).type() == QDBusMessage::ReplyMessage;
}

void Instance::Open(const QString &id, const QString &activationToken) {
    // Qt's Wayland plugin uses this token to be allowed to come to the front.
    if (!activationToken.isEmpty()) qputenv("XDG_ACTIVATION_TOKEN", activationToken.toUtf8());
    emit openRequested(id);
}
