// SPDX-License-Identifier: MIT
#include "appcontroller.h"
#include "instance.h"
#include "pageprovider.h"
#include "picker.h"
#include "portalservice.h"
#include "robot.h"
#include "setup.h"
#include "showitems.h"
#include "theme.h"
#include "uris.h"
#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDBusInterface>
#include <QDBusPendingReply>
#include <QGuiApplication>
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QSignalSpy>
#include <QtTest>
#include <csignal>
#include <sys/stat.h>

using Reply = QDBusPendingReply<uint, QVariantMap>;
namespace {
const QString backend = QStringLiteral("org.freedesktop.impl.portal.desktop.omafiles");
const QString desktopPath = QStringLiteral("/org/freedesktop/portal/desktop");
const QString manager = QStringLiteral("org.freedesktop.FileManager1");
const QString files = QStringLiteral("org.omamobile.Files");
QByteArray home() { return qgetenv("HOME"); }

void write(const QByteArray &path, const QByteArray &text) {
    FILE *f = ::fopen(path.constData(), "wb");
    QVERIFY2(f, path.constData());
    ::fwrite(text.constData(), 1, size_t(text.size()), f);
    ::fclose(f);
}
QByteArray read(const QByteArray &path) {
    FILE *f = ::fopen(path.constData(), "rb");
    if (!f) return "(none)";
    QByteArray out(4096, 0);
    out.truncate(qsizetype(::fread(out.data(), 1, size_t(out.size()), f)));
    ::fclose(f);
    return out;
}
QString uri(const QByteArray &path) { return Uris::fromId(PathId::fromPath(path)); }
QByteArray nul(QByteArray bytes) { return bytes.append('\0'); }

// What a program of ours is doing, by its children. Kernel's word, not ours.
QStringList childrenOf(qint64 pid) {
    QFile file(QStringLiteral("/proc/%1/task/%1/children").arg(pid));
    return file.open(QIODevice::ReadOnly) ? QString::fromLatin1(file.readAll()).split(' ', Qt::SkipEmptyParts) : QStringList();
}
bool alive(const QString &pid) {
    QFile stat("/proc/" + pid + "/stat");
    return stat.open(QIODevice::ReadOnly) && !stat.readAll().contains(") Z ");
}
}

// An app, or the portal's front, with a connection of its own.
struct Client {
    QString name;
    QDBusConnection bus;
    static inline int count = 0;
    explicit Client(const QString &label) : name(label + QString::number(++count)), bus(QDBusConnection::connectToBus(QDBusConnection::SessionBus, name)) {}
    ~Client() { leave(); }
    void leave() { QDBusConnection::disconnectFromBus(name); bus = QDBusConnection(QString()); }
    static QString handle() { return desktopPath + "/request/t/" + QString::number(++count); }
    Reply ask(const QString &method, const QString &robot, const QVariantMap &options = {}, const QString &path = handle(), const QString &app = {}) {
        auto call = QDBusMessage::createMethodCall(backend, desktopPath, "org.freedesktop.impl.portal.FileChooser", method);
        call << QVariant::fromValue(QDBusObjectPath(path)) << app << QString() << robot << options;
        return bus.asyncCall(call, 60000);
    }
    QDBusMessage close(const QString &path) {
        return bus.call(QDBusMessage::createMethodCall(backend, path, "org.freedesktop.impl.portal.Request", "Close"));
    }
};
#define ANSWER(reply, code) \
    QTRY_VERIFY_WITH_TIMEOUT((reply).isFinished(), 40000); \
    QVERIFY2(!(reply).isError(), qPrintable((reply).error().message())); \
    QCOMPARE((reply).argumentAt<0>(), uint(code))

class TestPortal : public QObject {
    Q_OBJECT
    QProcess m_service;
    QByteArray m_dir;
    // A name that is no text, and one with all that means something in an address.
    const QByteArray m_odd = "0 odd \xff\xfe #1?%41&.txt", m_plain = "1 plain.txt";

    void startService() {
        m_service.setProcessChannelMode(QProcess::ForwardedChannels);
        m_service.start(QCoreApplication::applicationFilePath(), {"--portal"});
        QTRY_VERIFY_WITH_TIMEOUT(QDBusConnection::sessionBus().interface()->isServiceRegistered(backend), 15000);
    }
    QVariantMap in(QVariantMap more = {}) const { more["current_folder"] = nul(m_dir); return more; }
    QStringList dialogs() const { return childrenOf(m_service.processId()); }
private slots:
    void initTestCase() {
        QVERIFY(home().startsWith("/tmp/omafiles.") && QFile::exists(QFile::decodeName(home()) + "/.omafiles-test-home"));
        PickRequest::registerTypes();
        startService();
    }
    void init() {
        static int n = 0;
        m_dir = home() + "/case " + QByteArray::number(++n);
        QVERIFY(QDir().mkpath(QFile::decodeName(m_dir) + "/zsub"));
        write(m_dir + '/' + m_odd, "odd");
        write(m_dir + '/' + m_plain, "plain");
        write(m_dir + "/2 picture.png", "\x89PNG\r\n\x1a\n");
        write(m_dir + "/3 nameless", "just words\n");
    }
    void cleanup() { QTRY_COMPARE_WITH_TIMEOUT(dialogs().size(), 0, 10000); } // no dialog outlives its request
    void cleanupTestCase() { m_service.terminate(); m_service.waitForFinished(5000); }

    // xdg-desktop-portal does this when it starts, and waits for it.
    void answers_for_its_properties() {
        Client c("c");
        auto call = QDBusMessage::createMethodCall(backend, desktopPath, "org.freedesktop.DBus.Properties", "GetAll");
        call << "org.freedesktop.impl.portal.FileChooser";
        const auto answer = c.bus.call(call, QDBus::Block, 3000);
        QVERIFY2(answer.type() == QDBusMessage::ReplyMessage, qPrintable(answer.errorMessage()));
        const auto xml = c.bus.call(QDBusMessage::createMethodCall(backend, desktopPath, "org.freedesktop.DBus.Introspectable", "Introspect")).arguments().value(0).toString();
        for (const char *method : {"OpenFile", "SaveFile", "SaveFiles"}) QVERIFY(xml.contains(QStringLiteral("<method name=\"%1\">").arg(method)));
        QVERIFY(!xml.contains("Close"));
    }

    // Folders come first: row 0 is zsub.
    void open_a_file_with_an_odd_name() {
        Client c("c");
        const auto r = c.ask("OpenFile", "tap:1 accept", in());
        ANSWER(r, 0);
        const auto out = r.argumentAt<1>();
        QCOMPARE(out["uris"].toStringList(), QStringList{uri(m_dir + '/' + m_odd)});
        QVERIFY(out["uris"].toStringList()[0].endsWith("/0%20odd%20%FF%FE%20%231%3F%2541%26.txt"));
        QCOMPARE(out["writable"].toBool(), true);
        QVERIFY(!out.contains("choices") && !out.contains("current_filter"));
        QCOMPARE(read(m_dir + '/' + m_odd), QByteArray("odd"));
    }
    void open_several_through_a_folder() {
        write(m_dir + "/zsub/a", "a"); write(m_dir + "/zsub/b", "b");
        Client c("c");
        const auto r = c.ask("OpenFile", "tap:0 tap:0 tap:1 accept", in({{"multiple", true}}));
        ANSWER(r, 0);
        QCOMPARE(r.argumentAt<1>()["uris"].toStringList(), (QStringList{uri(m_dir + "/zsub/a"), uri(m_dir + "/zsub/b")}));
    }
    void only_readable() {
        if (::geteuid() == 0) QSKIP("root may write anything");
        QVERIFY(::chmod((m_dir + '/' + m_plain).constData(), 0400) == 0);
        Client c("c");
        const auto r = c.ask("OpenFile", "tap:2 accept", in());
        ANSWER(r, 0);
        QCOMPARE(r.argumentAt<1>()["writable"].toBool(), false);
    }
    void filters_and_choices_come_back() {
        const FileFilter text{"Text", {{1, "text/plain"}}}, pictures{"Pictures", {{0, "*.png"}, {0, "*.[jJ]pg"}}};
        const FileChoice encoding{"enc", "Encoding", {{"u8", "UTF-8"}, {"l1", "Latin-1"}}, ""}, tick{"t", "Tick", {}, "true"};
        QVariantMap options = in({{"filters", QVariant::fromValue(QList<FileFilter>{text, pictures})},
                                  {"current_filter", QVariant::fromValue(pictures)},
                                  {"choices", QVariant::fromValue(QList<FileChoice>{encoding, tick})}});
        Client c("c");
        // Only the picture may be tapped, then only text, with or without an ending.
        auto r = c.ask("OpenFile", "tap:2 tap:3 accept", options);
        ANSWER(r, 0);
        QCOMPARE(r.argumentAt<1>()["uris"].toStringList(), QStringList{uri(m_dir + "/2 picture.png")});
        QCOMPARE(qdbus_cast<FileFilter>(r.argumentAt<1>()["current_filter"]), pictures);
        r = c.ask("OpenFile", "filter:0 choice:0:l1 choice:1 back tap:4 tap:3 accept", options);
        ANSWER(r, 0);
        QCOMPARE(r.argumentAt<1>()["uris"].toStringList(), QStringList{uri(m_dir + "/3 nameless")});
        QCOMPARE(qdbus_cast<FileFilter>(r.argumentAt<1>()["current_filter"]), text);
        const auto chosen = qdbus_cast<QList<ChoiceOption>>(r.argumentAt<1>()["choices"]);
        QCOMPARE(chosen.size(), 2);
        QCOMPARE(chosen[0].id + '=' + chosen[0].label, "enc=l1");
        QCOMPARE(chosen[1].id + '=' + chosen[1].label, "t=false");
    }
    void a_folder() {
        Client c("c");
        const auto r = c.ask("OpenFile", "tap:0 accept", in({{"directory", true}}));
        ANSWER(r, 0);
        QCOMPARE(r.argumentAt<1>()["uris"].toStringList(), QStringList{uri(m_dir + "/zsub")});
    }
    void save_a_new_file() {
        Client c("c");
        const auto r = c.ask("SaveFile", "accept", in({{"current_name", "Brief für Ü.odt"}}));
        ANSWER(r, 0);
        QCOMPARE(r.argumentAt<1>()["uris"].toStringList(), QStringList{uri(m_dir + "/Brief für Ü.odt")});
        QCOMPARE(read(m_dir + "/Brief für Ü.odt"), QByteArray("(none)")); // the app writes it
    }
    void save_over_a_file_with_an_odd_name() {
        Client c("c");
        const auto r = c.ask("SaveFile", "accept replace", {{"current_file", nul(m_dir + '/' + m_odd)}});
        ANSWER(r, 0);
        QCOMPARE(r.argumentAt<1>()["uris"].toStringList(), QStringList{uri(m_dir + '/' + m_odd)});
        QCOMPARE(read(m_dir + '/' + m_odd), QByteArray("odd"));
    }
    void save_several_under_free_names() {
        Client c("c");
        const QByteArrayList names{nul(m_plain), nul("new \xff"), nul("same.tar.gz"), nul("same.tar.gz")};
        const auto r = c.ask("SaveFiles", "accept", in({{"files", QVariant::fromValue(names)}}));
        ANSWER(r, 0);
        QCOMPARE(r.argumentAt<1>()["uris"].toStringList(),
                 (QStringList{uri(m_dir + "/1 plain (1).txt"), uri(m_dir + "/new \xff"), uri(m_dir + "/same.tar.gz"), uri(m_dir + "/same (1).tar.gz")}));
        QCOMPARE(read(m_dir + '/' + m_plain), QByteArray("plain"));
    }
    void names_that_lead_elsewhere_are_refused() {
        Client c("c");
        const auto path = Client::handle();
        const auto r = c.ask("SaveFiles", "accept wait", in({{"files", QVariant::fromValue(QByteArrayList{nul("../out")})}}), path);
        QTest::qWait(3000);
        QVERIFY(!r.isFinished());
        c.close(path);
        ANSWER(r, 2);
    }
    void cancelled_data() {
        QTest::addColumn<QString>("robot");
        for (const char *way : {"cancel", "back", "close"}) QTest::newRow(way) << way;
    }
    void cancelled() {
        QFETCH(QString, robot);
        Client c("c");
        const auto r = c.ask("OpenFile", robot, in());
        ANSWER(r, 1);
        QVERIFY(r.argumentAt<1>().isEmpty());
    }
    void options_of_wrong_types() {
        Client c("c");
        const auto r = c.ask("OpenFile", "cancel", {{"filters", "x"}, {"choices", 7}, {"current_folder", QStringList{"a"}}, {"multiple", "yes"},
                                                    {"current_filter", QVariant::fromValue(QList<ChoiceOption>{{"a", "b"}})}, {"files", nul("x")}});
        ANSWER(r, 1);
    }

    void close_is_for_the_caller_only() {
        Client c("c"), other("o");
        const auto path = Client::handle();
        QSignalSpy created(this, &TestPortal::created);
        c.bus.connect(backend, path, "org.freedesktop.impl.portal.Request", "Created", this, SIGNAL(created()));
        const auto r = c.ask("OpenFile", "wait", in(), path);
        QTRY_COMPARE_WITH_TIMEOUT(created.size(), 1, 5000);
        QTRY_COMPARE(dialogs().size(), 1);
        QCOMPARE(other.close(path).errorName(), "org.freedesktop.DBus.Error.AccessDenied");
        QTest::qWait(500);
        QVERIFY(!r.isFinished());
        QCOMPARE(dialogs().size(), 1);
        QCOMPARE(c.close(path).type(), QDBusMessage::ReplyMessage);
        ANSWER(r, 2);
        QCOMPARE(c.close(path).type(), QDBusMessage::ErrorMessage); // it is gone
    }
    void a_handle_in_use() {
        Client c("c"), other("o");
        const auto path = Client::handle();
        const auto first = c.ask("OpenFile", "wait", in(), path);
        QTRY_COMPARE_WITH_TIMEOUT(dialogs().size(), 1, 10000);
        const auto second = other.ask("OpenFile", "wait", in(), path);
        QTRY_VERIFY(second.isFinished());
        QVERIFY(second.isError());
        QVERIFY(!first.isFinished());
        c.close(path);
        ANSWER(first, 2);
    }
    void several_at_once_and_one_crashes() {
        Client a("a"), b("b");
        const auto stays = Client::handle();
        const auto waiting = a.ask("OpenFile", "wait", in(), stays);
        const auto crashes = a.ask("SaveFile", "crash", in({{"current_name", "x"}}));
        const auto picks = b.ask("OpenFile", "tap:2 accept", in());
        ANSWER(crashes, 2);
        ANSWER(picks, 0);
        QCOMPARE(picks.argumentAt<1>()["uris"].toStringList(), QStringList{uri(m_dir + '/' + m_plain)});
        QVERIFY(!waiting.isFinished());
        QTRY_COMPARE(dialogs().size(), 1);
        a.close(stays);
        ANSWER(waiting, 2);
    }
    void a_caller_that_goes_takes_only_its_own() {
        Client stays("s");
        const auto path = Client::handle();
        const auto r = stays.ask("OpenFile", "wait", in(), path);
        QTRY_COMPARE_WITH_TIMEOUT(dialogs().size(), 1, 10000);
        {
            Client goes("g");
            goes.ask("OpenFile", "wait", in());
            goes.ask("OpenFile", "wait", in());
            QTRY_COMPARE_WITH_TIMEOUT(dialogs().size(), 3, 10000);
        }
        QTRY_COMPARE_WITH_TIMEOUT(dialogs().size(), 1, 10000);
        QVERIFY(!r.isFinished());
        stays.close(path);
        ANSWER(r, 2);
    }
    void too_many() {
        Client c("c");
        QList<Reply> all;
        for (int i = 0; i < 9; ++i) all.append(c.ask("OpenFile", "wait", in()));
        QTRY_VERIFY(all.last().isFinished());
        QVERIFY(all.last().isError());
        QCOMPARE(dialogs().size(), 8);
        c.leave();
    }
    void the_service_dies() {
        Client c("c");
        const auto r = c.ask("OpenFile", "wait", in());
        QTRY_COMPARE_WITH_TIMEOUT(dialogs().size(), 1, 10000);
        QTest::qWait(2500);
        const auto dialog = dialogs().value(0);
        ::kill(pid_t(m_service.processId()), SIGKILL);
        QTRY_VERIFY(r.isFinished());
        QVERIFY(r.isError()); // the portal makes a failure of that
        QTRY_VERIFY_WITH_TIMEOUT(!alive(dialog), 10000);
        m_service.waitForFinished();
        startService();
    }
    void remembers_the_folder_by_app() {
        Client c("c");
        auto r = c.ask("OpenFile", "tap:2 accept", in(), Client::handle(), "org.example.One");
        ANSWER(r, 0);
        r = c.ask("OpenFile", "accept", {{"directory", true}}, Client::handle(), "org.example.One");
        ANSWER(r, 0);
        QCOMPARE(r.argumentAt<1>()["uris"].toStringList(), QStringList{uri(m_dir)});
        r = c.ask("OpenFile", "accept", {{"directory", true}}, Client::handle(), "org.example.Two");
        ANSWER(r, 0);
        QCOMPARE(r.argumentAt<1>()["uris"].toStringList(), QStringList{uri(home())});
    }
signals:
    void created();
};

// The dialog's rules, without a window.
class TestPicker : public QObject {
    Q_OBJECT
private slots:
    void changes_nothing() {
        const auto dir = home() + "/kept";
        QDir().mkpath(dir);
        write(dir + "/a", "a"); write(dir + "/b", "b");
        const auto a = PathId::fromPath(dir + "/a");
        const auto prefs = Core::call({{"op", "prefs_get"}});
        Core core; FilesModel model; Selection selection(&model);
        AppController app(&core, &model, &selection);
        app.limitToPicking();
        for (const auto &place : app.places()) QVERIFY(place.toMap()["kind"] != "trash");
        app.open(PathId::fromPath(dir));
        QTRY_VERIFY(!app.loading() && model.count() == 2);
        app.copy({a}); app.paste();
        app.cut({a}); app.paste();
        app.trash({a}); app.deleteForever({a}); app.emptyTrash(); app.restore({a});
        app.rename(a, "c"); app.mkfile("d"); app.undo(); app.openWith(a, "x", true); app.activate(a); app.addBookmark(a);
        app.setPref("sort", "size"); app.setPref("show_hidden", true);
        app.open("trash:");
        QTest::qWait(500);
        QCOMPARE(app.dir(), PathId::fromPath(dir));
        QCOMPARE(core.running(), 1); // the watch
        QCOMPARE(QDir(dir).entryList(QDir::Files), (QStringList{"a", "b"}));
        QCOMPARE(Core::call({{"op", "prefs_get"}}), prefs);
        QCOMPARE(app.prefs()["sort"].toString(), "size");
        app.mkdir("made");
        QTRY_VERIFY(QFileInfo(QString::fromUtf8(dir) + "/made").isDir());
    }
    void names() {
        const auto dir = home() + "/names";
        QDir().mkpath(QString::fromUtf8(dir) + "/folder");
        write(dir + "/file", "x");
        PickRequest request;
        request.mode = PickRequest::Save;
        request.name = "../../etc/passwd";
        request.acceptLabel = "_Save __all";
        Core core; FilesModel model; Selection selection(&model);
        AppController app(&core, &model, &selection);
        app.limitToPicking();
        Picker picker(request, &app, &model);
        QCOMPARE(picker.suggestedName(), "passwd");
        QCOMPARE(picker.acceptLabel(), "Save _all");
        app.open(PathId::fromPath(dir));
        QVERIFY(picker.canWrite());
        QCOMPARE(picker.nameProblem("fine.txt"), "");
        QCOMPARE(picker.nameProblem("file"), "");
        QVERIFY(picker.replaces("file") && !picker.replaces("fine.txt"));
        QCOMPARE(picker.nameProblem("folder"), "A folder has this name.");
        for (const auto &bad : {QString("a/b"), QString(".."), QString("a\nb"), QString(300, 'x'), QString(" ")}) {
            QVERIFY2(!picker.nameProblem(bad).isEmpty(), qPrintable(bad));
            QVERIFY(!picker.save(bad));
        }
        QSignalSpy answers(&picker, &Picker::answered);
        QVERIFY(!picker.choose({PathId::fromPath(dir + "/file")})); // not what was asked
        QVERIFY(picker.save("fine.txt"));
        picker.cancel();
        QCOMPARE(answers.size(), 1);
    }
    void uris() {
        QCOMPARE(Uris::toId("file:///a%20b/%FF"), "/a%20b/%FF");
        QCOMPARE(Uris::toId("file:///a b/ü#1"), "/a%20b/%C3%BC%231");
        QCOMPARE(Uris::toId("FILE://localhost/a/../b/"), "/b");
        QCOMPARE(Uris::toId("file:/a"), "/a");
        for (const char *other : {"file://elsewhere/a", "https://x/a", "/a", "", "file:a", "file://", "file:///a%00b", "trash:///"})
            QCOMPARE(Uris::toId(other), "");
    }
    void app_names() {
        const auto dir = QString::fromUtf8(home()) + "/.local/share/applications";
        QDir().mkpath(dir);
        write(dir.toUtf8() + "/org.example.App.desktop", "[Other]\nName=No\n[Desktop Entry]\nName[de]=Nein\nName=An App\n");
        QCOMPARE(Picker::nameOfApp("org.example.App"), "An App");
        QCOMPARE(Picker::nameOfApp("org.example.None"), "org.example.None");
        QCOMPARE(Picker::nameOfApp("../x"), "");
        QCOMPARE(Picker::nameOfApp(""), "");
    }
};

// "Show in folder", in the app itself.
class TestShow : public QObject {
    Q_OBJECT
    Core m_core;
    FilesModel m_model;
    Selection m_selection{&m_model};
    std::unique_ptr<AppController> m_app;
    Theme m_theme;
    QQmlApplicationEngine m_engine;
    QByteArray m_dir;
    QObject *shell() { return m_engine.rootObjects().value(0)->findChild<QObject *>("page")->parent(); }
    QStringList marked() { return shell()->property("markedIds").toStringList(); }
    QString id(const char *name) const { return PathId::fromPath(m_dir + '/' + name); }
private slots:
    void initTestCase() {
        m_dir = home() + "/shown";
        QDir().mkpath(QString::fromUtf8(m_dir) + "/sub");
        for (int i = 0; i < 60; ++i) write(m_dir + "/file " + QByteArray::number(100 + i), "x");
        write(m_dir + "/odd \xff", "x"); write(m_dir + "/.hidden", "x"); write(m_dir + "/sub/inner", "x");
        m_app = std::make_unique<AppController>(&m_core, &m_model, &m_selection);
        Omakit::equip(m_engine, m_theme);
        m_engine.addImageProvider("page", new PageProvider);
        m_engine.rootContext()->setContextProperty("app", m_app.get());
        m_engine.rootContext()->setContextProperty("files", &m_model);
        m_engine.rootContext()->setContextProperty("selection", &m_selection);
        m_engine.load(QUrl("qrc:/qml/Main.qml"));
        QVERIFY(!m_engine.rootObjects().isEmpty());
        m_app->openFirst({});
        QTRY_VERIFY(!m_app->loading());
    }
    void marks_and_scrolls() {
        m_app->show("items", {id("odd \xff"), id("file 159"), id("nothing"), PathId::fromPath(home() + "/other")});
        QTRY_COMPARE(marked(), (QStringList{id("odd \xff"), id("file 159")}));
        QCOMPARE(m_app->dir(), PathId::fromPath(m_dir));
        QCOMPARE(m_selection.count(), 0);
        auto *rows = m_engine.rootObjects().value(0)->findChild<QObject *>("rows");
        QTRY_VERIFY(rows->property("contentY").toReal() > 1000);
    }
    void again_in_the_same_folder_and_over_an_open_sheet() {
        shell()->setProperty("overlay", "menu");
        m_selection.selectAll();
        m_app->show("items", {id("file 100")});
        QCOMPARE(shell()->property("overlay").toString(), "");
        QTRY_COMPARE(marked(), QStringList{id("file 100")});
        QCOMPARE(m_selection.count(), 0);
        m_app->open(id("sub"));
        QCOMPARE(marked(), QStringList());
    }
    void folders() {
        m_app->show("folders", {id("sub")});
        QTRY_COMPARE(m_app->dir(), id("sub"));
        m_app->show("folders", {id("file 100")}); // no folder: shown in its own
        QTRY_COMPARE(marked(), QStringList{id("file 100")});
        m_app->show("folders", {"/"});
        QCOMPARE(m_app->dir(), "/");
    }
    void missing_and_hidden() {
        QSignalSpy toasts(m_app.get(), &AppController::toast);
        m_app->show("items", {id("gone.txt")});
        QTRY_COMPARE(m_app->dir(), PathId::fromPath(m_dir));
        QCOMPARE(toasts.takeLast()[0].toString(), "“gone.txt” is no longer there.");
        m_app->show("items", {id("no/such/folder/x")});
        QCOMPARE(m_app->dir(), PathId::fromPath(m_dir));
        QCOMPARE(toasts.takeLast()[0].toString(), "“x” is no longer there.");
        QTRY_VERIFY(!m_app->loading());
        toasts.clear();
        m_app->show("items", {id(".hidden")});
        QTRY_COMPARE(toasts.size(), 1);
        QVERIFY(toasts[0][0].toString().contains("“.hidden” is hidden"));
    }
    void properties() {
        QSignalSpy info(m_app.get(), &AppController::propertiesChanged);
        m_app->show("properties", {id("file 101")});
        QTRY_COMPARE(shell()->property("overlay").toString(), "properties");
        QTRY_VERIFY(!info.isEmpty() && info.last()[0].toMap()["name"] == "file 101");
        QMetaObject::invokeMethod(shell(), "closeOverlay");
    }
};

// The FileManager1 helper. "omafiles" is this program with --show (below), started through a pretend omamobile-launch.
class TestFileManager : public QObject {
    Q_OBJECT
    QProcess m_helper;
    QByteArray m_log = home() + "/shown.log", m_launches = home() + "/launches.log";
    QDBusMessage call(const QString &method, const QStringList &uris) {
        auto message = QDBusMessage::createMethodCall(manager, "/org/freedesktop/FileManager1", manager, method);
        message << uris << "token";
        return QDBusConnection::sessionBus().call(message, QDBus::Block, 5000);
    }
    static bool owned(const QString &name) { return QDBusConnection::sessionBus().interface()->isServiceRegistered(name); }
    void startHelper() { m_helper.start(QCoreApplication::applicationFilePath(), {"--file-manager1"}); }
private slots:
    void initTestCase() {
        const auto bin = home() + "/bin";
        QDir().mkpath(bin);
        write(bin + "/omamobile-launch", "#!/bin/sh\necho \"$1 $2\" >> '" + m_launches + "'\n[ \"$1\" = cmd ] || exit 0\nshift 2\nexec \"$@\"\n");
        ::chmod((bin + "/omamobile-launch").constData(), 0755);
        qputenv("PATH", bin + ':' + qgetenv("PATH"));
        qputenv("HYPRLAND_INSTANCE_SIGNATURE", "test");
        qputenv("SHOW_LOG", m_log);
        m_helper.setProcessChannelMode(QProcess::ForwardedChannels);
        startHelper();
        QTRY_VERIFY_WITH_TIMEOUT(owned(manager), 10000);
    }
    void foreign_addresses_start_nothing() {
        QCOMPARE(call("ShowItems", {"https://x/y", "sftp://h/a", ""}).type(), QDBusMessage::ReplyMessage);
        QCOMPARE(call("ShowFolders", {}).type(), QDBusMessage::ReplyMessage);
        QTest::qWait(500);
        QCOMPARE(read(m_launches), QByteArray("(none)"));
    }
    void starts_one_and_then_uses_it() {
        // Two at once are one start.
        QCOMPARE(call("ShowItems", {"file:///a%20b/%FF", "http://no", "file:///a%20b/c"}).type(), QDBusMessage::ReplyMessage);
        QCOMPARE(call("ShowFolders", {"file:///d"}).type(), QDBusMessage::ReplyMessage);
        QTRY_COMPARE_WITH_TIMEOUT(read(m_log), QByteArray("start items /a%20b/%FF /a%20b/c\nfolders /d\n"), 15000);
        QTRY_COMPARE(read(m_launches), QByteArray("cmd --\napp org.omamobile.Files\n"));
        call("ShowItemProperties", {"file:///e"});
        QTRY_VERIFY(read(m_log).endsWith("properties /e\n"));
    }
    void very_many() {
        QStringList many;
        for (int i = 0; i < 5000; ++i) many.append("file:///many/" + QString::number(i));
        call("ShowItems", many);
        QTRY_VERIFY(read(m_log).contains("items /many/0 /many/1 "));
    }
    void leaves_another_file_manager_its_name() {
        m_helper.kill();
        m_helper.waitForFinished();
        QTRY_VERIFY(!owned(manager));
        Client nautilus("n");
        QVERIFY(nautilus.bus.registerService(manager));
        startHelper();
        QVERIFY(m_helper.waitForFinished(10000));
        QCOMPARE(m_helper.exitCode(), 0);
        QCOMPARE(QDBusConnection::sessionBus().interface()->serviceOwner(manager).value(), nautilus.bus.baseService());
    }
    void cleanupTestCase() {
        QFile pid(QFile::decodeName(home()) + "/fake.pid");
        if (pid.open(QIODevice::ReadOnly)) ::kill(pid.readAll().toInt(), SIGTERM);
    }
};

// Through xdg-desktop-portal itself, which starts our service by D-Bus, as apps do it. run.sh has set all that up.
class TestFrontend : public QObject {
    Q_OBJECT
    QByteArray m_dir = home() + "/front";
    const QByteArray m_name = "odd \xff #%.txt";
    // The app's side: the answer is a signal on an object whose path is known beforehand.
    QString ask(Client &app, const QString &method, const QString &robot, QVariantMap options) {
        static int n = 0;
        const auto token = "t" + QString::number(++n);
        const auto path = desktopPath + "/request/" + app.bus.baseService().mid(1).replace('.', '_') + '/' + token;
        app.bus.connect(QString(), path, "org.freedesktop.portal.Request", "Response", this, SIGNAL(response(uint,QVariantMap)));
        options["handle_token"] = token;
        options["current_folder"] = nul(m_dir);
        auto call = QDBusMessage::createMethodCall("org.freedesktop.portal.Desktop", desktopPath, "org.freedesktop.portal.FileChooser", method);
        call << QString() << robot << options;
        const auto reply = app.bus.call(call, QDBus::Block, 60000);
        return reply.type() == QDBusMessage::ReplyMessage ? reply.arguments().value(0).value<QDBusObjectPath>().path() : "error: " + reply.errorMessage();
    }
    static QStringList dialogs() {
        const auto pid = QDBusConnection::sessionBus().interface()->servicePid(backend).value();
        return pid ? childrenOf(pid) : QStringList();
    }
private slots:
    void initTestCase() {
        PickRequest::registerTypes();
        QDir().mkpath(QFile::decodeName(m_dir));
        write(m_dir + '/' + m_name, "x"); write(m_dir + "/p.png", "x");
    }
    void open_save_cancel() {
        Client app("app");
        QSignalSpy spy(this, &TestFrontend::response);
        const FileFilter text{"Text", {{1, "text/plain"}}};
        const FileChoice tick{"t", "Tick", {}, "true"};
        auto path = ask(app, "OpenFile", "tap:0 accept", {{"filters", QVariant::fromValue(QList<FileFilter>{text})}, {"choices", QVariant::fromValue(QList<FileChoice>{tick})}});
        QVERIFY2(path.startsWith('/'), qPrintable(path));
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 1, 40000);
        auto got = spy.takeFirst();
        QCOMPARE(got[0].toUInt(), 0u);
        QCOMPARE(got[1].toMap()["uris"].toStringList(), QStringList{uri(m_dir + '/' + m_name)});
        QCOMPARE(qdbus_cast<FileFilter>(got[1].toMap()["current_filter"]), text);
        QCOMPARE(qdbus_cast<QList<ChoiceOption>>(got[1].toMap()["choices"]).value(0).label, "true");

        path = ask(app, "SaveFile", "accept", {{"current_name", "new.txt"}});
        QVERIFY2(path.startsWith('/'), qPrintable(path));
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 1, 40000);
        got = spy.takeFirst();
        QCOMPARE(got[0].toUInt(), 0u);
        QCOMPARE(got[1].toMap()["uris"].toStringList(), QStringList{uri(m_dir + "/new.txt")});

        path = ask(app, "SaveFiles", "accept", {{"files", QVariant::fromValue(QByteArrayList{nul("p.png"), nul("q")})}});
        QVERIFY2(path.startsWith('/'), qPrintable(path));
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 1, 40000);
        QCOMPARE(spy.takeFirst()[1].toMap()["uris"].toStringList(), (QStringList{uri(m_dir + "/p (1).png"), uri(m_dir + "/q")}));

        ask(app, "OpenFile", "cancel", {});
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 1, 40000);
        QCOMPARE(spy.takeFirst()[0].toUInt(), 1u);
        ask(app, "OpenFile", "crash", {});
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 1, 40000);
        QCOMPARE(spy.takeFirst()[0].toUInt(), 2u);
    }
    void an_app_closes_its_dialog_or_goes_away() {
        Client stays("stays");
        const auto path = ask(stays, "OpenFile", "wait", {});
        QTRY_COMPARE_WITH_TIMEOUT(dialogs().size(), 1, 20000);
        {
            Client goes("goes");
            ask(goes, "OpenFile", "wait", {});
            QTRY_COMPARE_WITH_TIMEOUT(dialogs().size(), 2, 20000);
        }
        QTRY_COMPARE_WITH_TIMEOUT(dialogs().size(), 1, 20000);
        stays.bus.call(QDBusMessage::createMethodCall("org.freedesktop.portal.Desktop", path, "org.freedesktop.portal.Request", "Close"));
        QTRY_COMPARE_WITH_TIMEOUT(dialogs().size(), 0, 20000);
    }
signals:
    void response(uint code, const QVariantMap &results);
};

// Stands in for Omafiles where the helper starts it: writes down what it is to show.
static int pretendApp(int argc, char **argv) {
    QCoreApplication application(argc, argv);
    const auto log = [](const QByteArray &line) {
        if (FILE *f = ::fopen(qgetenv("SHOW_LOG").constData(), "ab")) { ::fputs((line + '\n').constData(), f); ::fclose(f); }
    };
    ShowRequest request{argv[2], {}};
    for (int i = 3; i < argc; ++i) request.ids.append(Uris::toId(argv[i]));
    log("start " + request.form.toLatin1() + ' ' + request.ids.join(' ').toLatin1());
    write(home() + "/fake.pid", QByteArray::number(QCoreApplication::applicationPid()));
    ShowTarget target;
    Instance instance(files);
    if (ShowTarget::handOver(request) || instance.handOver({})) return 0;
    QObject::connect(&target, &ShowTarget::requested, [&](const QString &form, const QStringList &ids) { log((form + ' ' + ids.join(' ')).toLatin1()); });
    return application.exec();
}

int main(int argc, char **argv) {
    const QByteArray face = argc > 1 ? argv[1] : "";
    if (face == "--portal") return runPortal(argc, argv);
    if (face == "--pick") return runPicker(argc, argv, letRobotAt);
    if (face == "--file-manager1") return runFileManager1(argc, argv);
    if (face == "--show") return pretendApp(argc, argv);
    QGuiApplication application(argc, argv);
    Omakit::prepare(application, "omafiles", "Omafiles", "0", files);
    if (face == "--frontend") {
        TestFrontend t;
        return QTest::qExec(&t, {argv[0]});
    }
    int failed = 0;
    { TestPicker t; failed += QTest::qExec(&t, argc, argv); }
    { TestShow t; failed += QTest::qExec(&t, argc, argv); }
    { TestFileManager t; failed += QTest::qExec(&t, argc, argv); }
    { TestPortal t; failed += QTest::qExec(&t, argc, argv); }
    std::printf("%s: %d failed\n", failed ? "FAIL" : "PASS", failed);
    return failed ? 1 : 0;
}
#include "test_portal.moc"
