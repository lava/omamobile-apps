// SPDX-License-Identifier: MIT
#include "iconprovider.h"
#include "setup.h"
#include "tests.h"
#include "theme.h"
#include <QDirIterator>
#include <QFontInfo>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQuickItem>
#include <QQuickWindow>
#include <QtTest>

class TestSetup : public QObject {
    Q_OBJECT
private slots:
    void appIconsComeFirst() {
        QCOMPARE(IconProvider::fileOf("own"), ":/qml/icons/own.svg");
        QCOMPARE(IconProvider::fileOf("menu"), ":/qml/icons/menu.svg");
        QCOMPARE(IconProvider::fileOf("back"), ":/qt/qml/Omakit/icons/back.svg");
        QCOMPARE(IconProvider::fileOf("none"), "");
        QSize size;
        const auto image = IconProvider().requestImage("own?color=#00ff00", &size, {8, 8});
        QCOMPARE(image.pixelColor(4, 4), QColor("#00ff00"));
    }
    // What is in the source tree and what is compiled in: the same, and all of it listed.
    void resourcesAreComplete() {
        const auto below = [](const QString &root) {
            QStringList out;
            QDirIterator it(root, QDir::Files, QDirIterator::Subdirectories);
            while (it.hasNext()) out += it.next().mid(root.size());
            out.removeIf([](const QString &f) { return f.startsWith("/Test/") || f.endsWith(".md"); });
            out.sort();
            return out;
        };
        const QString source = QFINDTESTDATA("../../qml/Omakit");
        QVERIFY(!source.isEmpty());
        QCOMPARE(below(":/qt/qml/Omakit"), below(source));
        QFile file(":/qt/qml/Omakit/qmldir");
        QVERIFY(file.open(QIODevice::ReadOnly));
        const QString qmldir = file.readAll();
        for (const auto &name : below(source))
            if (name.endsWith(".qml")) QVERIFY2(qmldir.contains(' ' + name.mid(1) + '\n'), qPrintable(name));
    }
    void exampleRuns() {
        Theme theme;
        QQmlApplicationEngine engine;
        QStringList warnings;
        connect(&engine, &QQmlEngine::warnings, this, [&](const QList<QQmlError> &list) { for (const auto &e : list) warnings += e.toString(); });
        Omakit::prepare(*qGuiApp, "hello", "Hello", "1", "org.omamobile.Hello");
        Omakit::equip(engine, theme);
        engine.load(QUrl("qrc:/qml/Main.qml"));
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().value(0));
        QVERIFY(window);
        window->hide();
        Omakit::raise(engine);
        QVERIFY(window->isVisible());
        QCOMPARE(QGuiApplication::desktopFileName(), "org.omamobile.Hello");
        auto *button = window->findChild<QQuickItem *>("menuButton");
        QVERIFY(button);
        QVERIFY(QMetaObject::invokeMethod(button, "tapped"));
        QTest::qWait(300); // the icons arrive
        QVERIFY2(warnings.isEmpty(), qPrintable(warnings.join('\n')));
    }
};
int runSetupTests(int c, char **v) { TestSetup t; return QTest::qExec(&t, c, v); }
#include "test_setup.moc"
