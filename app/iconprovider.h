// SPDX-License-Identifier: MIT
#pragma once
#include <QQuickImageProvider>

// image://icon/<name>?color=<#rrggbb> : one of app/qml/icons, in that colour.
class IconProvider : public QQuickImageProvider {
public:
    IconProvider() : QQuickImageProvider(QQuickImageProvider::Image) {}
    QImage requestImage(const QString &id, QSize *size, const QSize &requested) override;
};

// image://appicon/<name or path> : an installed app's own icon, untinted.
class AppIconProvider : public QQuickImageProvider {
public:
    AppIconProvider() : QQuickImageProvider(QQuickImageProvider::Pixmap) {} // QIcon belongs to the GUI thread
    QPixmap requestPixmap(const QString &id, QSize *size, const QSize &requested) override;
    static bool exists(const QString &icon);
};
