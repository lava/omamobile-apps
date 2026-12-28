// SPDX-License-Identifier: MIT
#pragma once
#include <QString>
class QGuiApplication;
class QQmlApplicationEngine;
class Theme;

// The part of main() that every app has. README.md shows it in use.
namespace Omakit {
// Names, the Wayland app id (`desktopId`, without .desktop) and Qt's bare controls.
void prepare(QGuiApplication &application, const QString &name, const QString &displayName,
             const QString &version, const QString &desktopId);
// The theme's font, `theme` for QML, and image://icon, appicon, thumb and picture.
void equip(QQmlApplicationEngine &engine, Theme &theme);
// Shows the app's window and asks for it to come to the front.
void raise(const QQmlApplicationEngine &engine);
}
