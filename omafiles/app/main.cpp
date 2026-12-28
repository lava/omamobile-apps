// SPDX-License-Identifier: MIT
#include "appcontroller.h"
#include "core.h"
#include "filesmodel.h"
#include "format.h"
#include "instance.h"
#include "pageprovider.h"
#include "picker.h"
#include "portalservice.h"
#include "selection.h"
#include "setup.h"
#include "showitems.h"
#include "theme.h"
#include "uris.h"
#include <QDir>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <cstdio>
#include <cstring>
#include <unistd.h>

// A folder, a file or a file:// address from the command line, as an id. Raw
// bytes throughout: a file name need not be text.
static QString idFromArgument(QByteArray argument) {
    if (argument == "trash:" || argument.startsWith("trash:/")) return QStringLiteral("trash:");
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
    // The other faces of this program, each a process of its own.
    if (argc == 2 && !std::strcmp(argv[1], "--portal")) return runPortal(argc, argv);
    if (argc == 2 && !std::strcmp(argv[1], "--pick")) return runPicker(argc, argv);
    if (argc == 2 && !std::strcmp(argv[1], "--file-manager1")) return runFileManager1(argc, argv);
    // --show items|folders|properties FILE...
    ShowRequest wanted;
    if (argc > 3 && !std::strcmp(argv[1], "--show")) {
        wanted.form = QString::fromLatin1(argv[2]);
        for (int i = 3; i < argc; ++i)
            if (const auto id = Uris::toId(QString::fromUtf8(argv[i])); !id.isEmpty()) wanted.ids.append(id);
        if (!ShowRequest::known(wanted.form) || wanted.ids.isEmpty()) {
            std::fputs("Usage: omafiles --show items|folders|properties file:///FILE...\n", stderr);
            return 2;
        }
    }

    QByteArray argument;
    for (int i = wanted.ids.isEmpty() ? 1 : argc; i < argc; ++i) {
        if (!std::strcmp(argv[i], "--version")) {
            std::puts("omafiles " OMAFILES_VERSION);
            return 0;
        }
        if (!std::strcmp(argv[i], "--help") || (argv[i][0] == '-' && std::strcmp(argv[i], "--")) || !argument.isEmpty()) {
            std::fputs("Usage: omafiles [--version] [FOLDER | file://FOLDER]\n", stderr);
            return std::strcmp(argv[i], "--help") ? 2 : 0;
        }
        if (std::strcmp(argv[i], "--")) argument = argv[i];
    }
    const QString first = wanted.ids.isEmpty() ? idFromArgument(argument) : wanted.ids.first();

    QGuiApplication application(argc, argv);
    const auto desktopId = QStringLiteral("org.omamobile.Files");
    Omakit::prepare(application, QStringLiteral("omafiles"), QStringLiteral("Omafiles"), QStringLiteral(OMAFILES_VERSION), desktopId);

    ShowTarget target;
    if (!wanted.ids.isEmpty() && ShowTarget::handOver(wanted)) return 0;
    Instance instance(desktopId);
    if (instance.handOver(first)) return 0;

    bool ended = false;
    int status = 1;
    {
        Core core;
        Theme theme;
        FilesModel files;
        Selection selection(&files);
        AppController app(&core, &files, &selection);
        const auto recolor = [&] { files.setIconColors(theme.folder(), theme.foreground()); };
        QObject::connect(&theme, &Theme::changed, &files, recolor);
        recolor();
        QObject::connect(&application, &QGuiApplication::applicationStateChanged, &app, [&](Qt::ApplicationState state) {
            if (state == Qt::ApplicationActive) app.returned();
        });
        {
            QQmlApplicationEngine engine;
            Omakit::equip(engine, theme);
            engine.addImageProvider(QStringLiteral("page"), new PageProvider);
            auto *context = engine.rootContext();
            context->setContextProperty(QStringLiteral("app"), &app);
            context->setContextProperty(QStringLiteral("files"), &files);
            context->setContextProperty(QStringLiteral("selection"), &selection);
            engine.load(QUrl(QStringLiteral("qrc:/qml/Main.qml")));
            if (!engine.rootObjects().isEmpty()) {
                if (wanted.ids.isEmpty()) app.openFirst(first);
                else app.show(wanted.form, wanted.ids);
                QObject::connect(&target, &ShowTarget::requested, &app, [&](const QString &form, const QStringList &ids) {
                    app.show(form, ids);
                    Omakit::raise(engine);
                });
                QObject::connect(&instance, &Instance::openRequested, &app, [&](const QString &id) {
                    if (!id.isEmpty()) app.openFirst(id);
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
        std::fputs("omafiles: a file job did not stop in time\n", stderr);
        ::_exit(1);
    }
    return status;
}
