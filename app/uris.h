// SPDX-License-Identifier: MIT
#pragma once
#include "format.h"
#include <QDir>
#include <QSysInfo>

// file:// addresses to and from ids. Raw bytes throughout: a file name need not be text.
namespace Uris {
// `path` made absolute-looking and tidy, or empty if it is no absolute path.
inline QString idOf(const QByteArray &path) {
    if (!path.startsWith('/') || path.contains('\0')) return {};
    // Latin-1 carries every byte through QDir's tidying of "." and "..".
    return PathId::fromPath(QDir::cleanPath(QString::fromLatin1(path)).toLatin1());
}
// The id of a file on this machine; empty for every other address.
inline QString toId(const QString &uri) {
    auto rest = uri.toUtf8();
    if (!rest.left(5).toLower().startsWith("file:")) return {};
    rest.remove(0, 5);
    if (rest.startsWith("//")) {
        const auto slash = rest.indexOf('/', 2);
        if (slash < 0) return {};
        const auto host = rest.mid(2, slash - 2).toLower();
        if (!host.isEmpty() && host != "localhost" && host != QSysInfo::machineHostName().toUtf8().toLower()) return {};
        rest.remove(0, slash);
    }
    return idOf(QByteArray::fromPercentEncoding(rest));
}
inline QString fromId(const QString &id) { return QStringLiteral("file://") + id; }
inline QByteArray nameOf(const QString &id) { return PathId::toPath(id.section('/', -1)); }
// For showing only: what is not UTF-8 becomes a replacement character.
inline QString label(const QString &id) {
    const auto name = nameOf(id);
    return name.isEmpty() ? QStringLiteral("/") : QString::fromUtf8(name);
}
}
