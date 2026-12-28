// SPDX-License-Identifier: MIT
#include "instance.h"
#include "setup.h"
#include "theme.h"
#include <QGuiApplication>
#include <QQmlApplicationEngine>

int main(int argc, char **argv) {
    QGuiApplication application(argc, argv);
    Omakit::prepare(application, "hello", "Hello", "0.1.0", "org.omamobile.Hello");
    Instance instance("org.omamobile.Hello");
    if (instance.handOver({})) return 0;
    Theme theme;
    QQmlApplicationEngine engine; // after the theme, so that it goes first
    Omakit::equip(engine, theme);
    // The app's own objects: engine.rootContext()->setContextProperty("app", &app);
    engine.load(QUrl("qrc:/qml/Main.qml"));
    if (engine.rootObjects().isEmpty()) return 1;
    QObject::connect(&instance, &Instance::openRequested, &engine, [&] { Omakit::raise(engine); });
    return application.exec();
}
