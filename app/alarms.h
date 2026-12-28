// SPDX-License-Identifier: MIT
#pragma once
#include <QDBusServiceWatcher>
#include <QObject>
#include <QVariant>

// The alarm service as QML sees it: `app` (docs/CONTRACT.md). It has no opinion of its own; what is
// shown is always what the service said last.
class Alarms : public QObject {
    Q_OBJECT
    Q_PROPERTY(QVariantMap state READ state NOTIFY stateChanged)
    Q_PROPERTY(bool connected READ connected NOTIFY stateChanged)
    Q_PROPERTY(QVariantList sounds READ sounds NOTIFY stateChanged)
    Q_PROPERTY(QString startedFor MEMBER m_startedFor CONSTANT)
public:
    explicit Alarms(const QString &startedFor = {}, QObject *parent = nullptr);
    QVariantMap state() const { return m_state; }
    bool connected() const { return m_connected; }
    QVariantList sounds() const { return m_sounds; }
    Q_INVOKABLE double now() const;
    // Only a failure is told.
    Q_INVOKABLE void request(const QVariantMap &what) { send(what, false); }
    // The answer is told as well.
    Q_INVOKABLE void save(const QVariantMap &what) { send(what, true); }
signals:
    void stateChanged();
    void failed(const QString &message);
    void saved(const QVariantMap &reply);
    void asked(const QString &what);
private slots:
    void changed(const QString &json);
private:
    void send(const QVariantMap &what, bool tell);
    void load();
    QVariantMap m_state;
    QVariantList m_sounds;
    QString m_startedFor;
    bool m_connected = false;
    QDBusServiceWatcher m_watcher;
};
