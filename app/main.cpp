// SPDX-License-Identifier: MIT
#include "alarms.h"
#include "instance.h"
#include "setup.h"
#include "stopwatch.h"
#include "theme.h"
#include <QEventLoop>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QTimer>
#include <cstdio>
#include <cstring>

int main(int argc, char **argv) {
    QString wanted;
    bool activated = false;
    for (int i = 1; i < argc; ++i) {
        if (!std::strcmp(argv[i], "--version")) {
            std::puts("omaclock " OMALARM_VERSION);
            return 0;
        }
        if (!std::strcmp(argv[i], "--ringing")) wanted = QStringLiteral("ringing");
        else if (!std::strcmp(argv[i], "--activated")) activated = true; // by D-Bus, which then calls Open
        else {
            std::fputs("Usage: omaclock [--version | --ringing]\nThe command line for alarms is omalarm.\n", stderr);
            return std::strcmp(argv[i], "--help") ? 2 : 0;
        }
    }
    QGuiApplication application(argc, argv);
    const auto id = QStringLiteral("org.omamobile.Clock");
    Omakit::prepare(application, QStringLiteral("omaclock"), QStringLiteral("Clock"), QStringLiteral(OMALARM_VERSION), id);
    Instance instance(id);
    if (instance.handOver(wanted)) return 0;
    if (activated) {
        // Not a window before it is known what for.
        QEventLoop wait;
        QObject::connect(&instance, &Instance::openRequested, &wait, [&](const QString &what) { wanted = what; wait.quit(); });
        QTimer::singleShot(3000, &wait, &QEventLoop::quit);
        wait.exec();
    }
    Theme theme;
    Alarms alarms(wanted);
    Stopwatch stopwatch(Stopwatch::defaultFile());
    QQmlApplicationEngine engine; // after what it uses, so that it goes first
    Omakit::equip(engine, theme);
    engine.rootContext()->setContextProperty(QStringLiteral("app"), &alarms);
    engine.rootContext()->setContextProperty(QStringLiteral("stopwatch"), &stopwatch);
    engine.load(QUrl(QStringLiteral("qrc:/qml/Main.qml")));
    if (engine.rootObjects().isEmpty()) return 1;
    QObject::connect(&instance, &Instance::openRequested, &alarms, [&](const QString &what) {
        emit alarms.asked(what);
        Omakit::raise(engine);
    });
    return application.exec();
}
