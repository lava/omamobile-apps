// SPDX-License-Identifier: MIT
#pragma once
#include <QByteArray>
#include <QDateTime>
#include <QLocale>
#include <QString>

namespace Format {
inline const QLocale &locale() {
    static const QLocale english(QLocale::English, QLocale::UnitedKingdom);
    return english;
}
inline QString size(qint64 bytes) {
    return locale().formattedDataSize(bytes, bytes < 1000 ? 0 : 1, QLocale::DataSizeSIFormat);
}
inline QString count(qint64 n, const QString &one, const QString &many) {
    return locale().toString(n) + ' ' + (n == 1 ? one : many);
}
inline QString items(qint64 n) { return count(n, QStringLiteral("item"), QStringLiteral("items")); }
// Short, for a list: the time today, the day this year, else the full date.
inline QString date(qint64 seconds, const QDateTime &now = QDateTime::currentDateTime()) {
    if (seconds <= 0) return {};
    const auto when = QDateTime::fromSecsSinceEpoch(seconds);
    if (when.date() == now.date()) return locale().toString(when, "HH:mm");
    if (when.date() == now.date().addDays(-1)) return QStringLiteral("Yesterday");
    if (when.date().year() == now.date().year()) return locale().toString(when, "d MMM");
    return locale().toString(when, "d MMM yyyy");
}
inline QString fullDate(qint64 seconds) {
    return seconds <= 0 ? QString()
                        : locale().toString(QDateTime::fromSecsSinceEpoch(seconds), "d MMMM yyyy, HH:mm");
}
}

// Ids are absolute paths with every byte outside A-Za-z0-9/._~- percent-encoded.
namespace PathId {
inline QByteArray toPath(const QString &id) { return QByteArray::fromPercentEncoding(id.toUtf8()); }
inline QString fromPath(const QByteArray &path) {
    return QString::fromLatin1(path.toPercentEncoding(QByteArrayLiteral("/")));
}
}
