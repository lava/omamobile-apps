// SPDX-License-Identifier: MIT
#pragma once
#include <QObject>
#include <QString>

// Keeps the app to one process. The first one owns the D-Bus name; a later
// start hands over its folder and leaves. Without a session bus every start
// is its own.
class Instance : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.omamobile.Files")
public:
    using QObject::QObject;
    // True if another process took `id` over; false if we are the one to run.
    bool handOver(const QString &id);
public slots:
    Q_SCRIPTABLE void Open(const QString &id, const QString &activationToken);
signals:
    void openRequested(const QString &id);
};
