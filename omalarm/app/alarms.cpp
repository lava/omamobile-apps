// SPDX-License-Identifier: MIT
#include "alarms.h"
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QDateTime>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTimer>
#include <functional>

namespace {
const QString service = QStringLiteral("org.omamobile.Alarm1");
const QString path = QStringLiteral("/org/omamobile/Alarm1");

using Answer = std::function<void(const QVariantMap &reply, const QString &error)>;
void ask(QObject *owner, const QVariantMap &what, const Answer &answer) {
    auto message = QDBusMessage::createMethodCall(service, path, service, QStringLiteral("Request"));
    message << QString::fromUtf8(QJsonDocument(QJsonObject::fromVariantMap(what)).toJson(QJsonDocument::Compact));
    auto *call = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(message, 8000), owner);
    QObject::connect(call, &QDBusPendingCallWatcher::finished, owner, [call, answer] {
        call->deleteLater();
        const QDBusPendingReply<QString> reply = *call;
        if (reply.isError()) return answer({}, QStringLiteral("The alarm service does not answer."));
        const auto map = QJsonDocument::fromJson(reply.value().toUtf8()).object().toVariantMap();
        answer(map, map.value(QStringLiteral("error")).toMap().value(QStringLiteral("message")).toString());
    });
}
}

Alarms::Alarms(const QString &startedFor, QObject *parent)
    : QObject(parent), m_startedFor(startedFor),
      m_watcher(service, QDBusConnection::sessionBus(), QDBusServiceWatcher::WatchForOwnerChange) {
    QDBusConnection::sessionBus().connect(service, path, service, QStringLiteral("Changed"), this, SLOT(changed(QString)));
    connect(&m_watcher, &QDBusServiceWatcher::serviceOwnerChanged, this, [this](const QString &, const QString &, const QString &owner) {
        if (!owner.isEmpty()) return load();
        m_connected = false;
        emit stateChanged();
        // Asking is what makes D-Bus start it again, should systemd not.
        QTimer::singleShot(2000, this, &Alarms::load);
    });
    load();
}

double Alarms::now() const { return double(QDateTime::currentMSecsSinceEpoch()); }

void Alarms::load() {
    if (m_sounds.isEmpty()) {
        ask(this, {{QStringLiteral("op"), QStringLiteral("sounds")}}, [this](const QVariantMap &reply, const QString &) {
            m_sounds = reply.value(QStringLiteral("sounds")).toList();
            emit stateChanged();
        });
    }
    ask(this, {{QStringLiteral("op"), QStringLiteral("state")}}, [this](const QVariantMap &reply, const QString &error) {
        m_connected = error.isEmpty() && !reply.isEmpty();
        if (m_connected) m_state = reply;
        emit stateChanged();
    });
}

void Alarms::changed(const QString &json) {
    const auto map = QJsonDocument::fromJson(json.toUtf8()).object().toVariantMap();
    if (map.isEmpty()) return;
    m_connected = true;
    m_state = map;
    emit stateChanged();
}

void Alarms::send(const QVariantMap &what, bool tell) {
    ask(this, what, [this, tell](const QVariantMap &reply, const QString &error) {
        const auto warning = reply.value(QStringLiteral("warning")).toString();
        if (!error.isEmpty() || !warning.isEmpty()) emit failed(error.isEmpty() ? warning : error);
        else if (tell) emit saved(reply);
    });
}
