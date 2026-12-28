// SPDX-License-Identifier: MIT
#include "stopwatch.h"
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSaveFile>
#include <ctime>

namespace {
qint64 bootClock() {
    timespec t{};
    clock_gettime(CLOCK_BOOTTIME, &t);
    return qint64(t.tv_sec) * 1000 + t.tv_nsec / 1000000;
}
QString bootId() {
    QFile file(QStringLiteral("/proc/sys/kernel/random/boot_id"));
    return file.open(QIODevice::ReadOnly) ? QString::fromLatin1(file.readAll().trimmed()) : QString();
}
}

QString Stopwatch::defaultFile() {
    const auto base = qEnvironmentVariable("XDG_STATE_HOME", QDir::homePath() + QStringLiteral("/.local/state"));
    return base + QStringLiteral("/omalarm/stopwatch.json");
}

Stopwatch::Stopwatch(const QString &file, QObject *parent) : QObject(parent), m_file(file) {
    QFile old(m_file);
    if (!old.open(QIODevice::ReadOnly)) return;
    const auto o = QJsonDocument::fromJson(old.read(1 << 20)).object();
    m_before = qMax<qint64>(0, o["before"].toInteger());
    m_laps = o["laps"].toArray().toVariantList();
    const auto since = o["since"].toInteger(-1);
    if (since >= 0 && since <= bootClock() && o["boot"].toString() == bootId()) m_since = since;
}

double Stopwatch::elapsed() const { return double(m_before + (running() ? bootClock() - m_since : 0)); }

void Stopwatch::start() {
    if (running()) return;
    m_since = bootClock();
    keep();
}
void Stopwatch::stop() {
    if (!running()) return;
    m_before += bootClock() - m_since;
    m_since = -1;
    keep();
}
void Stopwatch::lap() {
    if (!running() || m_laps.size() >= 999) return;
    m_laps.append(elapsed());
    keep();
}
void Stopwatch::reset() {
    m_since = -1;
    m_before = 0;
    m_laps.clear();
    keep();
}

void Stopwatch::keep() {
    QDir().mkpath(QFileInfo(m_file).path());
    QSaveFile file(m_file);
    const QJsonObject o{{"since", m_since}, {"before", m_before}, {"boot", bootId()}, {"laps", QJsonArray::fromVariantList(m_laps)}};
    if (file.open(QIODevice::WriteOnly)) {
        file.write(QJsonDocument(o).toJson(QJsonDocument::Compact));
        file.commit();
    }
    emit changed();
}
