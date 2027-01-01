// SPDX-License-Identifier: MIT
#pragma once
#include <QJsonObject>
#include <QObject>
#include <QProcess>
#include <QTimer>
#include <QVariant>

// Runs the assistant (backend/omachat) as a child, one JSON object a line in
// each direction, and starts it again if it dies.
class Bridge : public QObject {
    Q_OBJECT
public:
    explicit Bridge(const QString &backend, QObject *parent = nullptr);
    ~Bridge() override;
    Q_INVOKABLE void send(const QVariantMap &command);
    Q_INVOKABLE QString remembered() const; // the model of last time
    Q_INVOKABLE void remember(const QString &model);
signals:
    void received(const QJsonObject &message); // as QVariantMap, a list in it would be no array to the interface
private:
    void start();
    QProcess m_process;
    QTimer m_again;
    int m_starts = 0;
};
