// SPDX-License-Identifier: MIT
#include "iconprovider.h"
#include <QColor>
#include <QFile>
#include <QIcon>
#include <QPainter>
#include <QRegularExpression>
#include <QSvgRenderer>

QString IconProvider::fileOf(const QString &name) {
    for (const char *folder : {":/qml/icons/", ":/qt/qml/Omakit/icons/"})
        if (const QString file = QLatin1String(folder) + name + QStringLiteral(".svg"); QFile::exists(file)) return file;
    return {};
}

QImage IconProvider::requestImage(const QString &id, QSize *size, const QSize &requested) {
    static const QRegularExpression form(
        QStringLiteral("^([a-z0-9-]{1,40})(?:\\?color=(?:#|%23)([0-9a-fA-F]{6}))?$"));
    const auto match = form.match(id);
    QString file = match.hasMatch() ? fileOf(match.captured(1)) : QString();
    if (file.isEmpty()) file = fileOf(QStringLiteral("other"));
    int side = qMax(requested.width(), requested.height());
    side = side <= 0 ? 24 : qMin(side, 512);
    QImage image(side, side, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter painter(&image);
    painter.setRenderHint(QPainter::Antialiasing);
    QSvgRenderer svg(file);
    svg.setAspectRatioMode(Qt::KeepAspectRatio);
    svg.render(&painter, QRectF(0, 0, side, side));
    painter.setCompositionMode(QPainter::CompositionMode_SourceIn);
    const auto rgb = match.captured(2);
    painter.fillRect(image.rect(), rgb.isEmpty() ? QColor(Qt::white) : QColor('#' + rgb));
    painter.end();
    if (size) *size = image.size();
    return image;
}

namespace {
QIcon appIcon(const QString &icon) {
    if (icon.isEmpty()) return {};
    if (!icon.startsWith('/')) return QIcon::fromTheme(icon);
    return QFile::exists(icon) ? QIcon(icon) : QIcon();
}
}
bool AppIconProvider::exists(const QString &icon) { return !appIcon(icon).isNull(); }
QPixmap AppIconProvider::requestPixmap(const QString &id, QSize *size, const QSize &requested) {
    int side = qMax(requested.width(), requested.height());
    side = side <= 0 ? 48 : qMin(side, 512);
    const auto pixmap = appIcon(QString::fromUtf8(QByteArray::fromPercentEncoding(id.toUtf8()))).pixmap(QSize(side, side), 1.0);
    if (size) *size = pixmap.size();
    return pixmap;
}
