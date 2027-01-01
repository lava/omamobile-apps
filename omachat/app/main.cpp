// SPDX-License-Identifier: MIT
#include "bridge.h"
#include "instance.h"
#include "setup.h"
#include "theme.h"
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>

int main(int argc, char **argv) {
    QGuiApplication application(argc, argv);
    Omakit::prepare(application, "omachat", "Assistant", "0.1.0", "org.omamobile.Assistant");
    Instance instance("org.omamobile.Assistant");
    if (instance.handOver({})) return 0;
    Theme theme;
    Bridge bridge(qEnvironmentVariable("OMACHAT_BACKEND", "/usr/local/share/omachat/backend"));
    QQmlApplicationEngine engine; // after the theme and the bridge, so that it goes first
    Omakit::equip(engine, theme);
    engine.rootContext()->setContextProperty("bridge", &bridge);
    engine.load(QUrl("qrc:/qml/Main.qml"));
    if (engine.rootObjects().isEmpty()) return 1;
    QObject::connect(&instance, &Instance::openRequested, &engine, [&] { Omakit::raise(engine); });
    return application.exec();
}
