// SPDX-License-Identifier: MIT
#include "setup.h"
#include "iconprovider.h"
#include "theme.h"
#include "thumbprovider.h"
#include <QFont>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QQuickWindow>

void Omakit::prepare(QGuiApplication &application, const QString &name, const QString &displayName,
                     const QString &version, const QString &desktopId) {
    application.setApplicationName(name);
    application.setApplicationDisplayName(displayName);
    application.setApplicationVersion(version);
    application.setDesktopFileName(desktopId);
    // Basic is Qt's bare style. Without this a desktop style from the
    // environment could draw any control the interface uses.
    QQuickStyle::setStyle(QStringLiteral("Basic"));
}

void Omakit::equip(QQmlApplicationEngine &engine, Theme &theme) {
    QGuiApplication::setFont(QFont(theme.fontFamily()));
    engine.addImageProvider(QStringLiteral("icon"), new IconProvider);
    engine.addImageProvider(QStringLiteral("appicon"), new AppIconProvider);
    engine.addImageProvider(QStringLiteral("thumb"), new ThumbProvider);
    engine.addImageProvider(QStringLiteral("picture"), new ThumbProvider(ThumbProvider::Picture));
    engine.rootContext()->setContextProperty(QStringLiteral("theme"), &theme);
}

void Omakit::raise(const QQmlApplicationEngine &engine) {
    if (auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().value(0))) {
        window->show();
        window->requestActivate();
    }
}
