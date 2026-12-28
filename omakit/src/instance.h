// SPDX-License-Identifier: MIT
#pragma once
#include <QObject>
#include <QString>

// Keeps the app to one process. The first one owns the D-Bus name; a later
// start hands over its argument and leaves. Without a session bus every start
// is its own.
class Instance : public QObject {
    Q_OBJECT
public:
    // `service` is the app's id, such as org.omamobile.Files. It is also the
    // interface, and its last part is the object: /Files.
    explicit Instance(const QString &service, QObject *parent = nullptr);
    // True if another process took `argument` over; false if we are the one to run.
    bool handOver(const QString &argument);
public slots:
    Q_SCRIPTABLE void Open(const QString &argument, const QString &activationToken);
signals:
    void openRequested(const QString &argument);
private:
    QString m_service, m_path;
};
