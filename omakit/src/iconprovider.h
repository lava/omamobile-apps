// SPDX-License-Identifier: MIT
#pragma once
#include <QQuickImageProvider>

// image://icon/<name>?color=<#rrggbb> : an icon in that colour. The app's own
// (:/qml/icons) come before the kit's (qml/Omakit/icons).
class IconProvider : public QQuickImageProvider {
public:
    IconProvider() : QQuickImageProvider(QQuickImageProvider::Image) {}
    QImage requestImage(const QString &id, QSize *size, const QSize &requested) override;
    static QString fileOf(const QString &name); // empty if there is none
};

// image://appicon/<name or path> : an installed app's own icon, untinted.
class AppIconProvider : public QQuickImageProvider {
public:
    AppIconProvider() : QQuickImageProvider(QQuickImageProvider::Pixmap) {} // QIcon belongs to the GUI thread
    QPixmap requestPixmap(const QString &id, QSize *size, const QSize &requested) override;
    static bool exists(const QString &icon);
};
