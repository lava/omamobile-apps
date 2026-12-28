// SPDX-License-Identifier: MIT
#pragma once
#include <QObject>
#include <QVariant>

// Counts on the clock that never jumps, and goes on while the app is closed: what is kept is when it
// was started. Only a restart of the phone stops it.
class Stopwatch : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool running READ running NOTIFY changed)
    Q_PROPERTY(QVariantList laps READ laps NOTIFY changed)
public:
    explicit Stopwatch(const QString &file, QObject *parent = nullptr);
    bool running() const { return m_since >= 0; }
    QVariantList laps() const { return m_laps; }
    Q_INVOKABLE double elapsed() const;
    Q_INVOKABLE void start();
    Q_INVOKABLE void stop();
    Q_INVOKABLE void lap();
    Q_INVOKABLE void reset();
    static QString defaultFile();
signals:
    void changed();
private:
    void keep();
    QString m_file;
    qint64 m_since = -1; // on the boot clock, or -1
    qint64 m_before = 0; // from earlier runs
    QVariantList m_laps;
};
