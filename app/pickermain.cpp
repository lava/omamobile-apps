// SPDX-License-Identifier: MIT
// The file dialog's process.
#include "appcontroller.h"
#include "core.h"
#include "filesmodel.h"
#include "iconprovider.h"
#include "picker.h"
#include "selection.h"
#include "theme.h"
#include "thumbprovider.h"
#include <QFont>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QSocketNotifier>
#include <cstdio>
#include <unistd.h>

namespace {
bool readRequest(QJsonObject &request) {
    QByteArray line;
    char buffer[4096];
    while (!line.contains('\n')) {
        const auto n = ::read(STDIN_FILENO, buffer, sizeof buffer);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0 || line.size() > 16 * 1024 * 1024) return false;
        line.append(buffer, n);
    }
    const auto document = QJsonDocument::fromJson(line);
    request = document.object();
    return document.isObject();
}
void say(const QJsonObject &line) {
    const auto text = QJsonDocument(line).toJson(QJsonDocument::Compact) + '\n';
    std::fwrite(text.constData(), 1, size_t(text.size()), stdout);
    std::fflush(stdout);
}
}

int runPicker(int argc, char **argv, const std::function<void(QQuickWindow *)> &shown) {
    QJsonObject request;
    if (!readRequest(request)) {
        std::fputs("omafiles: --pick is for `omafiles --portal`, which says what to pick\n", stderr);
        return 2;
    }
    QGuiApplication application(argc, argv);
    application.setApplicationName(QStringLiteral("omafiles"));
    application.setApplicationDisplayName(QStringLiteral("Omafiles"));
    application.setApplicationVersion(QStringLiteral(OMAFILES_VERSION));
    // Not Omafiles' own id: a tap on its icon must not land in an app's dialog.
    application.setDesktopFileName(QStringLiteral("org.omamobile.Files.Picker"));
    QQuickStyle::setStyle(QStringLiteral("Basic"));

    // The service holds the other end for as long as the dialog is wanted.
    QSocketNotifier wanted(STDIN_FILENO, QSocketNotifier::Read);
    QObject::connect(&wanted, &QSocketNotifier::activated, &application, [&] {
        char rest[256];
        if (::read(STDIN_FILENO, rest, sizeof rest) > 0) return;
        wanted.setEnabled(false);
        application.quit();
    });

    int status = 1;
    bool ended = false;
    {
        Core core;
        Theme theme;
        FilesModel files;
        Selection selection(&files);
        AppController app(&core, &files, &selection);
        app.limitToPicking();
        Picker picker(PickRequest::fromJson(request), &app, &files);
        application.setFont(QFont(theme.fontFamily()));
        const auto recolor = [&] { files.setIconColors(theme.folder(), theme.foreground()); };
        QObject::connect(&theme, &Theme::changed, &files, recolor);
        recolor();
        QObject::connect(&application, &QGuiApplication::applicationStateChanged, &app, [&](Qt::ApplicationState state) {
            if (state == Qt::ApplicationActive) app.returned();
        });
        {
            QQmlApplicationEngine engine;
            engine.addImageProvider(QStringLiteral("icon"), new IconProvider);
            engine.addImageProvider(QStringLiteral("thumb"), new ThumbProvider);
            engine.addImageProvider(QStringLiteral("picture"), new ThumbProvider(ThumbProvider::Picture));
            engine.addImageProvider(QStringLiteral("page"), new ThumbProvider(ThumbProvider::Page));
            auto *context = engine.rootContext();
            context->setContextProperty(QStringLiteral("app"), &app);
            context->setContextProperty(QStringLiteral("files"), &files);
            context->setContextProperty(QStringLiteral("selection"), &selection);
            context->setContextProperty(QStringLiteral("theme"), &theme);
            context->setContextProperty(QStringLiteral("picker"), &picker);
            QObject::connect(&picker, &Picker::answered, &application, [&](const QJsonObject &answer) {
                for (auto *root : engine.rootObjects())
                    if (auto *window = qobject_cast<QQuickWindow *>(root)) window->hide();
                say(answer);
                application.quit();
            }, Qt::QueuedConnection);
            engine.load(QUrl(QStringLiteral("qrc:/qml/PickerWindow.qml")));
            if (auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().value(0))) {
                picker.openFirst();
                say({{"ready", true}});
                if (shown) shown(window);
                // Closed from outside, by the recent apps for one.
                application.setQuitOnLastWindowClosed(false);
                QObject::connect(window, &QWindow::visibleChanged, &picker, [&](bool visible) { if (!visible) picker.cancel(); });
                status = application.exec();
            }
        }
        ended = core.shutdown(3000);
    }
    if (!ended) ::_exit(status);
    return status;
}
