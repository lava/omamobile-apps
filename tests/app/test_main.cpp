// SPDX-License-Identifier: MIT
#include "tests.h"
#include <QDir>
#include <QGuiApplication>
#include <QTemporaryDir>
#include <cstdio>

int main(int argc, char **argv) {
    // No test sees the real home, whatever the caller's environment says.
    QTemporaryDir home;
    if (!home.isValid()) return 2;
    const auto set = [&](const char *name, const char *below) {
        QDir(home.path()).mkpath(below);
        qputenv(name, QFile::encodeName(home.filePath(below)));
    };
    set("HOME", "home");
    set("XDG_CONFIG_HOME", "home/.config");
    set("XDG_DATA_HOME", "home/.local/share");
    set("XDG_STATE_HOME", "home/.local/state");
    set("XDG_CACHE_HOME", "home/.cache");
    qputenv("XDG_DATA_DIRS", QFile::encodeName(home.filePath("share")));
    qputenv("QT_QPA_PLATFORM", "offscreen");
    qputenv("QT_QUICK_BACKEND", "software");
    for (const char *name : {"HYPRLAND_INSTANCE_SIGNATURE", "OMARCHY_MENU_FONT", "DBUS_SESSION_BUS_ADDRESS", "WAYLAND_DISPLAY"}) qunsetenv(name);
    QGuiApplication app(argc, argv);
    int failed = 0;
    failed += runCoreTests(argc, argv);
    failed += runModelTests(argc, argv);
    failed += runThemeTests(argc, argv);
    failed += runImageTests(argc, argv);
    failed += runPreviewTests(argc, argv);
    failed += runAppTests(argc, argv);
    std::printf("%s: %d failed\n", failed ? "FAIL" : "PASS", failed);
    return failed ? 1 : 0;
}
