// SPDX-License-Identifier: MIT
#include "appcontroller.h"
#include "format.h"
#include "instance.h"
#include "setup.h"
#include "shotprovider.h"
#include "theme.h"
#include <QDir>
#include <QFile>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QThreadPool>
#include <QTimer>
#include <cstdio>
#include <cstring>
#include <unistd.h>

// A file or a file:// address from the command line, as an id. Raw bytes
// throughout: a file name need not be text.
static QString idFromArgument(QByteArray argument) {
    if (argument.startsWith("file:")) {
        argument.remove(0, 5);
        if (argument.startsWith("//")) argument = argument.mid(qMax<qsizetype>(argument.indexOf('/', 2), 0)); // the host
        argument = QByteArray::fromPercentEncoding(argument);
    }
    if (argument.isEmpty()) return {};
    if (!argument.startsWith('/')) argument = QFile::encodeName(QDir::currentPath()) + '/' + argument;
    // Latin-1 carries every byte through QDir's tidying of "." and "..".
    return PathId::fromPath(QDir::cleanPath(QString::fromLatin1(argument)).toLatin1());
}

int main(int argc, char **argv) {
    QByteArray argument;
    for (int i = 1; i < argc; ++i) {
        if (!std::strcmp(argv[i], "--version")) {
            std::puts("omagallery " OMAGALLERY_VERSION);
            return 0;
        }
        if (!std::strcmp(argv[i], "--help") || (argv[i][0] == '-' && std::strcmp(argv[i], "--")) || !argument.isEmpty()) {
            std::fputs("Usage: omagallery [--version] [FILE | file://FILE]\n", stderr);
            return std::strcmp(argv[i], "--help") ? 2 : 0;
        }
        if (std::strcmp(argv[i], "--")) argument = argv[i];
    }
    const QString first = idFromArgument(argument);
    const QString id = QStringLiteral("org.omamobile.Gallery");

    QGuiApplication application(argc, argv);
    Omakit::prepare(application, QStringLiteral("omagallery"), QStringLiteral("Gallery"), QStringLiteral(OMAGALLERY_VERSION), id);
    Instance instance(id);
    if (instance.handOver(first)) return 0;

    bool ended = false;
    int status = 1;
    {
        Core core;
        Theme theme;
        AppController app(&core);
        Selection selection;
        QObject::connect(&application, &QGuiApplication::applicationStateChanged, &app, [&](Qt::ApplicationState state) {
            if (state == Qt::ApplicationActive) app.returned();
        });
        // Not while the first photos are being shown.
        QTimer::singleShot(20000, &app, [] {
            QThreadPool::globalInstance()->start([] { ShotProvider::trim(ShotProvider::defaultFolder(), 400ll << 20); });
        });
        {
            QQmlApplicationEngine engine;
            Omakit::equip(engine, theme);
            engine.addImageProvider(QStringLiteral("shot"), new ShotProvider);
            engine.rootContext()->setContextProperty(QStringLiteral("app"), &app);
            engine.rootContext()->setContextProperty(QStringLiteral("selection"), &selection);
            engine.load(QUrl(QStringLiteral("qrc:/qml/Main.qml")));
            if (!engine.rootObjects().isEmpty()) {
                app.show(first);
                QObject::connect(&instance, &Instance::openRequested, &app, [&](const QString &file) {
                    app.show(file);
                    Omakit::raise(engine);
                });
                status = application.exec();
            }
        }
        // The window is gone. Let the core put half-done work in order.
        ended = core.shutdown(10000);
    }
    if (!ended) {
        // A job is stuck in the kernel, most likely on a drive that went away.
        std::fputs("omagallery: a file job did not stop in time\n", stderr);
        ::_exit(1);
    }
    return status;
}
