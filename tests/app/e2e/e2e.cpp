// SPDX-License-Identifier: MIT
// One long walk through the app with the real core and the real interface, in
// a home folder made for it. Every claim is checked on the disk.
#include "appcontroller.h"
#include "format.h"
#include "iconprovider.h"
#include "theme.h"
#include "thumbprovider.h"
#include <QDir>
#include <QElapsedTimer>
#include <QGuiApplication>
#include <QImage>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QRegularExpression>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QtTest>

static QStringList g_qmlWarnings;

class EndToEnd : public QObject {
    Q_OBJECT
    QString m_home = QDir::homePath();
    std::unique_ptr<Core> m_core;
    std::unique_ptr<FilesModel> m_files;
    std::unique_ptr<Selection> m_selection;
    std::unique_ptr<AppController> m_app;
    std::unique_ptr<Theme> m_theme;
    std::unique_ptr<QQmlApplicationEngine> m_engine;
    std::unique_ptr<QSignalSpy> m_toasts;

    static void write(const QString &path, const QByteArray &text) {
        QDir().mkpath(QFileInfo(path).path());
        QFile file(path);
        QVERIFY(file.open(QIODevice::WriteOnly));
        QCOMPARE(file.write(text), text.size());
    }
    static QByteArray read(const QString &path) {
        QFile file(path);
        return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray("(none)");
    }
    static QString id(const QString &path) { return PathId::fromPath(path.toUtf8()); }
    QStringList names() const {
        QStringList out;
        for (const auto &e : m_files->entries()) out += e->name;
        return out;
    }
    QString toast() const { return m_toasts->isEmpty() ? QString() : m_toasts->last()[0].toString(); }
    bool undoOffered() const { return !m_toasts->isEmpty() && m_toasts->last()[1].toBool(); }
    void go(const QString &path) {
        m_app->open(path == "trash:" ? path : id(path));
        QTRY_VERIFY(!m_app->loading());
        QCOMPARE(m_app->error(), "");
    }
    // Run one operation to its end.
    void finish(const std::function<void()> &begin) {
        m_toasts->clear();
        begin();
        QTRY_COMPARE_WITH_TIMEOUT(m_toasts->size(), 1, 10000);
    }
    void picture(const char *name) {
        const auto dir = qEnvironmentVariable("E2E_PICTURES");
        if (dir.isEmpty()) return;
        QTest::qWait(600);
        auto *window = qobject_cast<QQuickWindow *>(m_engine->rootObjects().value(0));
        QVERIFY(window->grabWindow().save(dir + '/' + name + ".png"));
    }
private slots:
    void initTestCase() {
        // Never anywhere but in the folder e2e.sh made.
        QVERIFY(m_home.startsWith("/tmp/omafiles.") && QFile::exists(m_home + "/.omafiles-test-home"));
        write(m_home + "/Documents/a.txt", "a");
        write(m_home + "/Documents/b.txt", "b");
        write(m_home + "/Documents/Trip/one.txt", "1");
        write(m_home + "/Downloads/a.txt", "other a");
        QDir().mkpath(m_home + "/Pictures");
        QImage image(1200, 800, QImage::Format_RGB32);
        for (int y = 0; y < 800; ++y) for (int x = 0; x < 1200; ++x) image.setPixel(x, y, qRgb(x / 5, y / 4, 140));
        QVERIFY(image.save(m_home + "/Pictures/sky.jpg"));

        m_core = std::make_unique<Core>();
        m_theme = std::make_unique<Theme>();
        m_files = std::make_unique<FilesModel>();
        m_selection = std::make_unique<Selection>(m_files.get());
        m_app = std::make_unique<AppController>(m_core.get(), m_files.get(), m_selection.get());
        m_toasts = std::make_unique<QSignalSpy>(m_app.get(), &AppController::toast);
        m_files->setIconColors(m_theme->accent(), m_theme->foreground());
        m_engine = std::make_unique<QQmlApplicationEngine>();
        m_engine->addImageProvider("icon", new IconProvider);
        m_engine->addImageProvider("appicon", new AppIconProvider);
        m_engine->addImageProvider("thumb", new ThumbProvider);
        auto *context = m_engine->rootContext();
        context->setContextProperty("app", m_app.get());
        context->setContextProperty("files", m_files.get());
        context->setContextProperty("selection", m_selection.get());
        context->setContextProperty("theme", m_theme.get());
        m_engine->load(QUrl("qrc:/qml/Main.qml"));
        QCOMPARE(m_engine->rootObjects().size(), 1);
        m_app->openFirst({});
    }
    void list() {
        QTRY_VERIFY(!m_app->loading());
        QCOMPARE(m_app->dir(), id(m_home));
        QVERIFY2(names().contains("Documents") && names().contains("Pictures"), qPrintable(names().join(' ')));
        QVERIFY(!names().contains(".omafiles-test-home")); // hidden
        QVERIFY(!m_app->canGoUp() || !m_app->crumbs().isEmpty());
        picture("home");
        m_app->activate(id(m_home + "/Documents"));
        QTRY_COMPARE(names(), QStringList({"Trip", "a.txt", "b.txt"}));
        QCOMPARE(m_app->title(), "Documents");
        QCOMPARE(m_app->crumbs().size(), 2);
        QVERIFY(m_app->goUp());
        QTRY_VERIFY(names().contains("Documents"));
        go(m_home + "/Pictures");
        picture("pictures");
    }
    void create() {
        go(m_home + "/Documents");
        QSignalSpy revealed(m_app.get(), &AppController::revealed);
        QCOMPARE(m_app->checkName("New folder"), "");
        QVERIFY(!m_app->checkName("a.txt").isEmpty());
        QVERIFY(!m_app->checkName("a/b").isEmpty());
        finish([&] { m_app->mkdir("New folder"); });
        QCOMPARE(toast(), "Folder created.");
        QVERIFY(QFileInfo(m_home + "/Documents/New folder").isDir());
        QTRY_COMPARE(revealed.size(), 1);
        QCOMPARE(revealed[0][0].toString(), id(m_home + "/Documents/New folder"));
        finish([&] { m_app->mkfile("note.txt"); });
        QCOMPARE(read(m_home + "/Documents/note.txt"), "");
        QTRY_VERIFY(names().contains("note.txt"));
        finish([&] { m_app->mkfile("a.txt"); }); // taken: refused, and untouched
        QVERIFY2(toast().contains("already") || toast().contains("exists"), qPrintable(toast()));
        QCOMPARE(read(m_home + "/Documents/a.txt"), "a");
    }
    void watching() {
        QSignalSpy resets(m_files.get(), &QAbstractItemModel::modelReset);
        write(m_home + "/Documents/from-outside.txt", "x");
        QTRY_VERIFY(names().contains("from-outside.txt"));
        QFile::remove(m_home + "/Documents/from-outside.txt");
        QTRY_VERIFY(!names().contains("from-outside.txt"));
        QCOMPARE(resets.size(), 0);
    }
    void copyWithConflict() {
        m_app->copy({id(m_home + "/Documents/a.txt"), id(m_home + "/Documents/Trip")});
        go(m_home + "/Downloads");
        m_toasts->clear();
        m_app->paste();
        QTRY_COMPARE(m_app->ask().toMap()["name"].toString(), "a.txt");
        picture("conflict");
        QCOMPARE(read(m_home + "/Downloads/a.txt"), "other a"); // nothing touched before the answer
        m_app->answer("keep_both", false);
        QTRY_COMPARE(m_toasts->size(), 1);
        QCOMPARE(toast(), "2 items copied.");
        QVERIFY(undoOffered());
        QCOMPARE(read(m_home + "/Downloads/a.txt"), "other a");
        QCOMPARE(read(m_home + "/Downloads/Trip/one.txt"), "1");
        QTRY_COMPARE(names().size(), 3);
        const auto second = names().filter("a").filter(".txt");
        QCOMPARE(second.size(), 2);
        // Undo takes the copies away again and leaves the rest.
        finish([&] { m_app->undo(); });
        QVERIFY2(toast().startsWith("Undone"), qPrintable(toast()));
        QTRY_COMPARE(names(), QStringList({"a.txt"}));
        QCOMPARE(read(m_home + "/Downloads/a.txt"), "other a");
        QCOMPARE(read(m_home + "/Documents/a.txt"), "a");
    }
    void replaceAndCancel() {
        m_app->copy({id(m_home + "/Documents/a.txt")});
        go(m_home + "/Downloads");
        m_toasts->clear();
        m_app->paste();
        QTRY_VERIFY(!m_app->ask().toMap().isEmpty());
        m_app->cancelJob();
        QTRY_COMPARE(m_toasts->size(), 1);
        QVERIFY2(toast().contains("cancelled"), qPrintable(toast()));
        QCOMPARE(read(m_home + "/Downloads/a.txt"), "other a");
        m_toasts->clear();
        m_app->paste();
        QTRY_VERIFY(!m_app->ask().toMap().isEmpty());
        m_app->answer("replace", false);
        QTRY_COMPARE(m_toasts->size(), 1);
        QCOMPARE(read(m_home + "/Downloads/a.txt"), "a");
        // The replaced one comes back, and goes again for good measure.
        finish([&] { m_app->undo(); });
        QCOMPARE(read(m_home + "/Downloads/a.txt"), "other a");
        QCOMPARE(read(m_home + "/Documents/a.txt"), "a");
        m_toasts->clear();
        m_app->copy({id(m_home + "/Documents/a.txt")});
        m_app->paste();
        QTRY_VERIFY(!m_app->ask().toMap().isEmpty());
        m_app->answer("replace", false);
        QTRY_COMPARE(m_toasts->size(), 1);
        QCOMPARE(read(m_home + "/Downloads/a.txt"), "a");
    }
    void move() {
        m_app->cut({id(m_home + "/Documents/b.txt")});
        go(m_home + "/Downloads");
        finish([&] { m_app->paste(); });
        QCOMPARE(toast(), "1 item moved.");
        QVERIFY(m_app->clipboard().toMap().isEmpty());
        QCOMPARE(read(m_home + "/Downloads/b.txt"), "b");
        QVERIFY(!QFile::exists(m_home + "/Documents/b.txt"));
        QTRY_VERIFY(names().contains("b.txt"));
        finish([&] { m_app->undo(); });
        QCOMPARE(read(m_home + "/Documents/b.txt"), "b");
        QVERIFY(!QFile::exists(m_home + "/Downloads/b.txt"));
        // A folder into itself.
        m_app->cut({id(m_home + "/Documents")});
        go(m_home + "/Documents/Trip");
        finish([&] { m_app->paste(); });
        QVERIFY2(!toast().startsWith("1 item moved"), qPrintable(toast()));
        QVERIFY(QFile::exists(m_home + "/Documents/Trip/one.txt"));
        m_app->clearClipboard();
    }
    void rename() {
        go(m_home + "/Documents");
        finish([&] { m_app->rename(id(m_home + "/Documents/b.txt"), "c \u00e4#%.txt"); });
        QCOMPARE(toast(), "Renamed.");
        QCOMPARE(read(m_home + "/Documents/c \u00e4#%.txt"), "b");
        QTRY_VERIFY(names().contains("c \u00e4#%.txt"));
        finish([&] { m_app->rename(id(m_home + "/Documents/a.txt"), "c \u00e4#%.txt"); });
        QCOMPARE(read(m_home + "/Documents/c \u00e4#%.txt"), "b");
        QCOMPARE(read(m_home + "/Documents/a.txt"), "a");
    }
    void trashUndoRestoreDelete() {
        const QString a = m_home + "/Documents/a.txt";
        go(m_home + "/Documents");
        QTRY_VERIFY(m_files->find(id(a)));
        m_selection->toggle(id(a));
        finish([&] { m_app->trash(m_selection->ids()); });
        QCOMPARE(toast(), "1 item moved to the trash.");
        QVERIFY(undoOffered());
        QVERIFY(!QFile::exists(a));
        QTRY_VERIFY(!names().contains("a.txt"));
        QCOMPARE(m_selection->count(), 0);
        finish([&] { m_app->undo(); });
        QCOMPARE(read(a), "a");
        finish([&] { m_app->trash({id(a)}); });
        go("trash:");
        QVERIFY(m_app->inTrash());
        QTRY_VERIFY(names().contains("a.txt"));
        picture("trash");
        const auto trashed = [&] { return names().filter(QRegularExpression("^a.*\\.txt$")); };
        // Besides this one: copies undone earlier, and the one that was replaced.
        const int others = trashed().size() - 1;
        QVERIFY(others >= 2);
        const auto replaced = [&] {
            for (const auto &e : m_files->entries())
                if (e->name.startsWith("a") && e->origin.contains("Downloads") && read(m_home + "/.local/share/Trash/files/" + e->id.section('/', -1)) == "other a") return true;
            return false;
        };
        QVERIFY(replaced());
        QString mine;
        for (const auto &e : m_files->entries()) if (e->name == "a.txt" && e->origin.contains("Documents")) mine = e->id;
        QVERIFY(!mine.isEmpty());
        finish([&] { m_app->restore({mine}); });
        QCOMPARE(toast(), "1 item restored.");
        QCOMPARE(read(a), "a");
        QTRY_COMPARE(trashed().size(), others);
        const int before = m_files->count();
        QString other;
        for (const auto &e : m_files->entries()) if (e->name == trashed().first()) other = e->id;
        finish([&] { m_app->deleteForever({other}); });
        QCOMPARE(toast(), "1 item deleted for ever.");
        QVERIFY(!undoOffered());
        QTRY_COMPARE(m_files->count(), before - 1);
        finish([&] { m_app->emptyTrash(); });
        QTRY_COMPARE(m_files->count(), 0);
        QVERIFY(QDir(m_home + "/.local/share/Trash/files").isEmpty());
        QCOMPARE(read(a), "a");
    }
    void searchAndProperties() {
        go(m_home);
        m_app->search("one");
        QTRY_COMPARE(names(), QStringList({"one.txt"}));
        QVERIFY(m_files->data(m_files->index(0), FilesModel::Where).toString().contains("Trip"));
        picture("search");
        m_app->search("");
        QTRY_VERIFY(names().contains("Documents"));
        QSignalSpy info(m_app.get(), &AppController::propertiesChanged);
        m_app->properties({id(m_home + "/Documents/Trip")});
        QTRY_VERIFY(!info.isEmpty() && info.last()[0].toMap()["done"].toBool());
        QCOMPARE(info.last()[0].toMap()["files"].toInt(), 1);
        m_app->setPref("view", "grid");
        m_app->setPref("show_hidden", true);
        QTRY_VERIFY(names().contains(".omafiles-test-home"));
        QVERIFY(read(m_home + "/.config/omafiles/prefs.json").contains("grid"));
        picture("grid");
    }
    void bigFolder() {
        const QString big = m_home + "/big";
        QDir().mkpath(big);
        for (int i = 0; i < 10000; ++i) {
            QFile file(big + "/file " + QString::number(i) + ".txt");
            QVERIFY(file.open(QIODevice::WriteOnly));
        }
        QElapsedTimer clock;
        clock.start();
        go(big);
        qInfo("10 000 files listed and shown: %lld ms", clock.elapsed());
        QCOMPARE(m_files->count(), 10000);
        QSignalSpy resets(m_files.get(), &QAbstractItemModel::modelReset);
        clock.start();
        QFile::remove(big + "/file 5000.txt");
        QTRY_COMPARE(m_files->count(), 9999);
        qInfo("one removed outside, seen after: %lld ms", clock.elapsed());
        QCOMPARE(resets.size(), 0);
    }
    void quitWhileACopyWaits() {
        m_app->copy({id(m_home + "/Documents/a.txt")});
        write(m_home + "/Downloads/a.txt", "keep me");
        go(m_home + "/Downloads");
        m_app->paste();
        QTRY_VERIFY(!m_app->ask().toMap().isEmpty());
        QElapsedTimer clock;
        clock.start();
        m_engine.reset();
        QVERIFY(m_core->shutdown(5000));
        QVERIFY(clock.elapsed() < 3000);
        QCOMPARE(read(m_home + "/Downloads/a.txt"), "keep me");
        QCOMPARE(QDir(m_home + "/Downloads").entryList(QDir::AllEntries | QDir::Hidden | QDir::System | QDir::NoDotAndDotDot), QStringList({"a.txt"}));
    }
    void cleanupTestCase() {
        m_engine.reset();
        QVERIFY(m_core->shutdown(5000));
        m_app.reset();
        m_core.reset();
        QVERIFY2(g_qmlWarnings.isEmpty(), qPrintable(g_qmlWarnings.join('\n')));
    }
};

static QtMessageHandler g_before;
int main(int argc, char **argv) {
    QGuiApplication app(argc, argv);
    QQuickStyle::setStyle("Basic");
    g_before = qInstallMessageHandler([](QtMsgType type, const QMessageLogContext &context, const QString &text) {
        if (type != QtInfoMsg && type != QtDebugMsg && text.contains("qrc:/")) g_qmlWarnings += text;
        g_before(type, context, text);
    });
    EndToEnd test;
    return QTest::qExec(&test, argc, argv);
}
#include "e2e.moc"
