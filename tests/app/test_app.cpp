// SPDX-License-Identifier: MIT
#include "appcontroller.h"
#include "fakecore.h"
#include "tests.h"
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QSignalSpy>
#include <QtTest>

namespace {
QJsonObject file(const QString &id, bool dir = false) {
    return {{"id", id}, {"name", id.section('/', -1)}, {"is_dir", dir}, {"kind", dir ? "folder" : "text"}, {"size", 1}};
}
QJsonObject entries(const QStringList &ids) {
    QJsonArray list;
    for (const auto &id : ids) list.append(file(id, id.endsWith("dir")));
    return {{"type", "entries"}, {"entries", list}};
}
QJsonObject error(const char *code, const char *message) {
    return {{"error", QJsonObject{{"code", code}, {"message", message}}}};
}
QJsonObject result(int ok, bool undoable = true) {
    return {{"ok", ok}, {"skipped", 0}, {"failed", QJsonArray()}, {"cancelled", false}, {"undoable", undoable}};
}
}

class TestApp : public QObject {
    Q_OBJECT
    // What the pretend disk holds, by folder.
    QMap<QString, QStringList> m_disk;
    struct Rig {
        Core core;
        FilesModel files;
        Selection selection{&files};
        AppController app{&core, &files, &selection};
        QSignalSpy toasts{&app, &AppController::toast};
        QString toast() const { return toasts.isEmpty() ? QString() : toasts.last()[0].toString(); }
        bool toastUndo() const { return !toasts.isEmpty() && toasts.last()[1].toBool(); }
        QStringList shown() const {
            QStringList out;
            for (const auto &e : files.entries()) out += e->id;
            return out;
        }
        QVariant job(const char *key) const { return app.job().toMap()[key]; }
    };
    // Open /h and wait until it is listed.
    static void settle(Rig &rig, const QString &dir = "/h") {
        rig.app.open(dir);
        QTRY_VERIFY(!rig.app.loading());
    }
private slots:
    void init() {
        m_disk = {{"/h", {"/h/adir", "/h/b", "/h/c"}}, {"/h/adir", {"/h/adir/x"}}, {"trash:", {"trash:1"}}};
        fake::onStart("list", [this](fake::Job job, const QJsonObject &r) {
            const auto dir = r["dir"].toString();
            if (!m_disk.contains(dir)) return fake::done(job, error("not_found", "This folder does not exist."));
            for (const auto &id : m_disk[dir]) fake::send(job, entries({id})); // one per batch
            fake::done(job, {{"count", m_disk[dir].size()}});
        });
        fake::onCall("parent", [](const QJsonObject &r) {
            const auto id = r["id"].toString();
            const auto up = id.section('/', 0, -2);
            return QJsonObject{{"id", up.isEmpty() ? QJsonValue() : QJsonValue(up)}};
        });
        fake::onCall("crumbs", [](const QJsonObject &r) {
            return QJsonObject{{"crumbs", QJsonArray{QJsonObject{{"id", r["id"]}, {"label", r["id"].toString().section('/', -1)}}}}};
        });
        fake::onCall("exists", [this](const QJsonObject &r) {
            const auto id = r["id"].toString();
            bool known = m_disk.contains(id);
            for (const auto &list : std::as_const(m_disk)) known |= list.contains(id);
            return QJsonObject{{"exists", known}, {"is_dir", m_disk.contains(id)}};
        });
        fake::onCall("prefs_set", [](const QJsonObject &r) { return QJsonObject{{"prefs", r["prefs"]}}; });
        fake::onCall("places", [](const QJsonObject &) {
            return QJsonObject{{"places", QJsonArray{QJsonObject{{"id", "/h"}, {"label", "Home"}, {"kind", "home"}}}}};
        });
        fake::onCall("undo_info", [](const QJsonObject &) { return QJsonObject{{"available", true}, {"label", "Copy of 2 items"}}; });
    }
    void cleanup() { fake::reset(); }

    void opensAndGoesUp() {
        Rig rig;
        QSignalSpy dirs(&rig.app, &AppController::dirChanged);
        // The interface restores its scroll position in this signal.
        connect(&rig.app, &AppController::dirChanged, &rig.app, [&] {
            QCOMPARE(rig.files.count(), 0);
            QVERIFY(rig.app.loading());
        });
        rig.app.openFirst({});
        QCOMPARE(rig.app.dir(), "/h");
        QTRY_COMPARE(rig.files.count(), 3);
        QTRY_VERIFY(!rig.app.loading());
        QVERIFY(!rig.app.canGoUp());
        QVERIFY(!rig.app.goUp());
        rig.app.activate("/h/adir");
        QCOMPARE(rig.app.dir(), "/h/adir");
        QCOMPARE(rig.app.title(), "adir");
        QVERIFY(rig.app.canGoUp());
        QTRY_COMPARE(rig.shown(), QStringList({"/h/adir/x"}));
        QVERIFY(rig.app.goUp());
        QTRY_COMPARE(rig.files.count(), 3);
        QCOMPARE(dirs.size(), 3);
        // Watches of folders we left are cancelled.
        int live = 0;
        for (const auto job : fake::jobs("watch")) live += !fake::cancelled(job);
        QCOMPARE(live, 1);
    }
    void opensAFileInItsFolder() {
        Rig rig;
        QSignalSpy revealed(&rig.app, &AppController::revealed);
        rig.app.openFirst("/h/adir/x");
        QCOMPARE(rig.app.dir(), "/h/adir");
        QTRY_COMPARE(revealed.size(), 1);
        QCOMPARE(revealed[0][0].toString(), "/h/adir/x");
        rig.app.openFirst("/nowhere");
        QCOMPARE(rig.app.dir(), "/h");
        QVERIFY(rig.toast().contains("does not exist"));
    }
    void staleListingIsDropped() {
        Rig rig;
        fake::onStart("list", {});
        rig.app.open("/h");
        const auto slow = fake::last("list");
        fake::send(slow, entries({"/h/b"}));
        fake::drain(); // waiting in our queue when the folder changes
        rig.app.open("/h/adir");
        const auto quick = fake::last("list");
        QVERIFY(fake::cancelled(slow));
        fake::send(quick, entries({"/h/adir/x"}));
        fake::done(quick);
        QTRY_VERIFY(!rig.app.loading());
        QCOMPARE(rig.shown(), QStringList({"/h/adir/x"}));
    }
    void watchReloadKeepsRowsAndSelection() {
        Rig rig;
        settle(rig);
        rig.selection.toggle("/h/b");
        rig.selection.toggle("/h/c");
        QSignalSpy resets(&rig.files, &QAbstractItemModel::modelReset), loading(&rig.app, &AppController::loadingChanged);
        m_disk["/h"] = {"/h/adir", "/h/aa", "/h/c", "/h/d"};
        for (int i = 0; i < 5; ++i) fake::send(fake::last("watch"), {{"type", "changed"}});
        QTRY_COMPARE(rig.shown(), m_disk["/h"]);
        QCOMPARE(resets.size(), 0);
        QCOMPARE(rig.selection.ids(), QStringList({"/h/c"}));
        QTest::qWait(400);
        QCOMPARE(loading.size(), 0); // in the background
        QVERIFY(fake::jobs("list").size() <= 4); // five changes, not five more listings
        rig.app.open("/h/adir");
        QVERIFY(!rig.selection.active());
    }
    void changeDuringListingIsNotLost() {
        Rig rig;
        fake::onStart("list", {});
        rig.app.open("/h");
        const auto first = fake::last("list");
        fake::send(first, entries({"/h/b"}));
        fake::send(fake::last("watch"), {{"type", "changed"}});
        fake::done(first);
        QTRY_VERIFY(fake::last("list") != first);
        fake::send(fake::last("list"), entries({"/h/b", "/h/new"}));
        fake::done(fake::last("list"));
        QTRY_COMPARE(rig.shown(), QStringList({"/h/b", "/h/new"}));
    }
    void folderGoneOpensTheNearestLeft() {
        Rig rig;
        settle(rig, "/h/adir");
        m_disk.remove("/h/adir");
        fake::send(fake::last("watch"), {{"type", "gone"}});
        QTRY_COMPARE(rig.app.dir(), "/h");
        QVERIFY(rig.toast().contains("no longer there"));
    }
    void listingErrorIsShown() {
        Rig rig;
        settle(rig, "/nowhere");
        QCOMPARE(rig.app.error(), "This folder does not exist.");
        QCOMPARE(rig.files.count(), 0);
        m_disk["/nowhere"] = {"/nowhere/a"};
        rig.app.reload();
        QTRY_COMPARE(rig.files.count(), 1);
        QCOMPARE(rig.app.error(), "");
    }
    void search() {
        Rig rig;
        settle(rig);
        rig.selection.toggle("/h/b");
        rig.app.search("n");
        QVERIFY(rig.app.searching() && rig.app.loading() && !rig.selection.active());
        QCOMPARE(rig.files.count(), 3); // no blank screen while typing
        const auto first = fake::last("search");
        rig.app.search("ne");
        QVERIFY(fake::cancelled(first));
        const auto second = fake::last("search");
        QCOMPARE(fake::request(second)["text"].toString(), "ne");
        fake::send(second, entries({"/h/adir/needle"}));
        fake::done(second, {{"count", 1}, {"truncated", true}});
        QTRY_VERIFY(!rig.app.loading());
        QCOMPARE(rig.shown(), QStringList({"/h/adir/needle"}));
        QVERIFY(rig.toast().contains("first 1 matches"));
        rig.app.search("nothing");
        fake::done(fake::last("search"), {{"count", 0}});
        QTRY_COMPARE(rig.files.count(), 0);
        rig.app.search("");
        QVERIFY(!rig.app.searching());
        QTRY_COMPARE(rig.files.count(), 3);
    }
    void prefs() {
        Rig rig;
        settle(rig);
        const auto before = fake::jobs("list").size();
        rig.app.setPref("view", "grid");
        QCOMPARE(rig.app.prefs()["view"].toString(), "grid");
        QCOMPARE(fake::jobs("list").size(), before);
        rig.app.setPref("sort", "size");
        QCOMPARE(fake::request(fake::last("list"))["sort"].toString(), "size");
        rig.app.setPref("nonsense", 1);
        QVERIFY(!rig.app.prefs().contains("nonsense"));
        fake::onCall("prefs_set", [](const QJsonObject &) { return error("no_space", "The disk is full."); });
        rig.app.setPref("show_hidden", true);
        QVERIFY(rig.app.prefs()["show_hidden"].toBool()); // works, but says it will not last
        QVERIFY(rig.toast().contains("not saved") && rig.toast().contains("full"));
    }
    void openingFiles() {
        Rig rig;
        settle(rig);
        QSignalSpy choose(&rig.app, &AppController::chooseApp);
        rig.app.activate("/h/b");
        QCOMPARE(fake::calls("open").size(), 1);
        QCOMPARE(rig.toasts.size(), 0);
        fake::onCall("open", [](const QJsonObject &) { return error("unsupported", "No app."); });
        rig.app.activate("/h/b");
        QCOMPARE(choose.size(), 1);
        fake::onCall("open", [](const QJsonObject &) { return error("io", "It broke."); });
        rig.app.openWith("/h/b", "x.desktop", true);
        QCOMPARE(rig.toast(), "It broke.");
        QCOMPARE(fake::calls("open").last()["remember"].toBool(), true);
        fake::onCall("apps", [](const QJsonObject &) {
            return QJsonObject{{"default", QJsonValue()}, {"apps", QJsonArray{QJsonObject{{"id", "a"}, {"name", "A"}, {"icon", "none-such"}}}}};
        });
        const auto apps = rig.app.appsFor("/h/b")["apps"].toList();
        QCOMPARE(apps.size(), 1);
        QVERIFY(!apps[0].toMap().contains("iconSource"));
    }
    void copyWithQuestion() {
        Rig rig;
        settle(rig);
        rig.app.copy({"/h/b", "/h/c"});
        QCOMPARE(rig.app.clipboard().toMap()["count"].toInt(), 2);
        rig.app.open("/h/adir");
        rig.app.paste();
        const auto job = fake::last("copy");
        QCOMPARE(fake::request(job)["dest"].toString(), "/h/adir");
        QCOMPARE(rig.job("label").toString(), "Copying 2 items");
        QCOMPARE(rig.job("fraction").toDouble(), -1.0);
        fake::send(job, {{"type", "progress"}, {"bytes", 50}, {"total_bytes", 200}, {"files", 0}, {"total_files", 2}, {"name", "b"}});
        QTRY_COMPARE(rig.job("fraction").toDouble(), 0.25);
        fake::send(job, {{"type", "ask"}, {"name", "b"}});
        QTRY_COMPARE(rig.app.ask().toMap()["name"].toString(), "b");
        rig.app.answer("keep_both", true);
        QVERIFY(rig.app.ask().toMap().isEmpty());
        QCOMPARE(fake::answers(job).size(), 1);
        QCOMPARE(fake::answers(job)[0]["action"].toString(), "keep_both");
        QVERIFY(fake::answers(job)[0]["all"].toBool());
        rig.app.answer("replace", true); // no question open: must not reach the core
        QCOMPARE(fake::answers(job).size(), 1);
        QCOMPARE(rig.toasts.size(), 0); // nothing claimed yet
        fake::done(job, result(2));
        QTRY_COMPARE(rig.toast(), "2 items copied.");
        QVERIFY(rig.toastUndo());
        QVERIFY(rig.app.job().toMap().isEmpty());
        QVERIFY(!rig.app.clipboard().toMap().isEmpty()); // may be pasted again
    }
    void oneOperationAtATime() {
        Rig rig;
        settle(rig);
        rig.app.trash({"/h/b"});
        rig.app.cut({"/h/c"});
        rig.app.paste();
        QCOMPARE(fake::last("move"), fake::Job(0));
        QVERIFY(rig.toast().startsWith("Not started"));
        QVERIFY(!rig.app.clipboard().toMap().isEmpty()); // refused, so still cut
        rig.app.mkdir("new");
        QCOMPARE(fake::last("mkdir"), fake::Job(0));
        fake::done(fake::last("trash"), result(1));
        QTRY_VERIFY(rig.app.job().toMap().isEmpty());
        rig.app.paste();
        QVERIFY(fake::last("move") != 0);
        QVERIFY(rig.app.clipboard().toMap().isEmpty());
    }
    void cutThatNeverStartedStaysCut() {
        Rig rig;
        settle(rig);
        rig.app.cut({"/h/c"});
        rig.app.paste();
        fake::done(fake::last("move"), error("read_only", "This drive is read-only."));
        QTRY_COMPARE(rig.toast(), "This drive is read-only.");
        QVERIFY(!rig.toastUndo());
        QCOMPARE(rig.app.clipboard().toMap()["move"].toBool(), true);
    }
    void cancelling() {
        Rig rig;
        settle(rig);
        fake::cancelTakes(80);
        rig.app.copy({"/h/b"});
        rig.app.paste();
        const auto job = fake::last("copy");
        fake::send(job, {{"type", "ask"}, {"name", "b"}});
        QTRY_VERIFY(!rig.app.ask().toMap().isEmpty());
        rig.app.cancelJob();
        QVERIFY(fake::cancelled(job));
        QVERIFY(rig.app.ask().toMap().isEmpty());
        QVERIFY(!rig.app.job().toMap().isEmpty()); // still ending
        QCOMPARE(rig.job("cancellable").toBool(), false);
        QCOMPARE(rig.toasts.size(), 0);
        QTRY_COMPARE(rig.toast(), "Copy cancelled. Nothing was completely copied.");
        QVERIFY(rig.app.job().toMap().isEmpty());
    }
    void cancelRacingWithTheEnd() {
        Rig rig;
        settle(rig);
        rig.app.trash({"/h/b"});
        fake::done(fake::last("trash"), result(1));
        fake::drain(); // done, but we have not heard yet
        rig.app.cancelJob();
        QTRY_COMPARE(rig.toasts.size(), 1);
        QCOMPARE(rig.toast(), "1 item moved to the trash."); // what happened, not what was asked
    }
    void resultsAreToldPlainly() {
        const auto text = [](const char *op, QJsonObject r) { return AppController::resultText(op, r); };
        const QJsonArray failed{QJsonObject{{"name", "a"}, {"code", "permission"}, {"message", "Not allowed."}}};
        auto r = result(2);
        r["failed"] = failed;
        QCOMPARE(text("copy", r), "2 items copied. 1 item failed: “a”: Not allowed.");
        r = result(0);
        r["failed"] = failed;
        QCOMPARE(text("delete", r), "Nothing was deleted for ever. 1 item failed: “a”: Not allowed.");
        r = result(0);
        r["skipped"] = 3;
        QCOMPARE(text("move", r), "Nothing was moved. 3 items skipped.");
        r = result(1);
        r["cancelled"] = true;
        QCOMPARE(text("move", r), "Move cancelled. 1 item moved before that, the rest was not finished.");
        QCOMPARE(text("trash", {}), "Nothing was moved to the trash."); // an empty result claims nothing
        r = result(1);
        r["label"] = "Copy";
        QCOMPARE(text("undo", r), "Undone: Copy");
        r["failed"] = failed;
        QVERIFY(!text("undo", r).startsWith("Undone"));
    }
    void createRenameReveal() {
        Rig rig;
        settle(rig);
        QSignalSpy revealed(&rig.app, &AppController::revealed);
        rig.app.mkdir("new");
        QVERIFY(rig.app.job().toMap().isEmpty()); // too quick for a progress bar
        m_disk["/h"].append("/h/new");
        auto r = result(1);
        r["id"] = "/h/new";
        fake::done(fake::last("mkdir"), r);
        QTRY_COMPARE(revealed.size(), 1);
        QCOMPARE(revealed[0][0].toString(), "/h/new");
        QCOMPARE(rig.toast(), "Folder created.");
        rig.app.rename("/h/new", "b");
        fake::done(fake::last("rename"), error("exists", "That name is taken."));
        QTRY_COMPARE(rig.toast(), "That name is taken.");
        fake::onCall("check_name", [](const QJsonObject &q) {
            return q["name"] == "ok" ? QJsonObject{{"ok", true}} : error("invalid_name", "Not a name.");
        });
        QCOMPARE(rig.app.checkName("ok"), "");
        QCOMPARE(rig.app.checkName("/"), "Not a name.");
    }
    void trashFolder() {
        Rig rig;
        settle(rig, "trash:");
        QVERIFY(rig.app.inTrash());
        QCOMPARE(rig.app.title(), "trash:");
        for (const auto job : fake::jobs("watch")) QVERIFY(fake::request(job)["dir"] != "trash:");
        rig.app.activate("trash:1");
        QCOMPARE(fake::calls("open").size(), 0);
        rig.app.mkdir("x");
        rig.app.copy({"/h/b"});
        rig.app.paste();
        QVERIFY(!fake::last("mkdir") && !fake::last("copy"));
        rig.app.deleteForever({"trash:1"});
        QVERIFY(fake::request(fake::last("delete"))["confirmed"].toBool());
        m_disk["trash:"] = {};
        fake::done(fake::last("delete"), result(1, false));
        QTRY_COMPARE(rig.files.count(), 0);
        QVERIFY(!rig.toastUndo());
        rig.app.search("zzz"); // filtered here, not by the core
        QTRY_VERIFY(!rig.app.loading());
        QCOMPARE(fake::last("search"), fake::Job(0));
    }
    void undo() {
        Rig rig;
        settle(rig);
        rig.app.undo();
        auto r = result(2, false);
        r["label"] = "Copy of 2 items";
        fake::done(fake::last("undo"), r);
        QTRY_COMPARE(rig.toast(), "Undone: Copy of 2 items");
        fake::onCall("undo_info", [](const QJsonObject &) { return QJsonObject{{"available", false}}; });
        rig.app.undo();
        QCOMPARE(fake::jobs("undo").size(), 1);
        QVERIFY(rig.toast().contains("nothing to undo"));
    }
    void propertiesOfTheLatestOnly() {
        Rig rig;
        QSignalSpy info(&rig.app, &AppController::propertiesChanged);
        rig.app.properties({"/h/adir"});
        const auto old = fake::last("properties");
        fake::send(old, {{"type", "progress"}, {"bytes", 5}});
        fake::drain();
        rig.app.properties({"/h/b"});
        const auto job = fake::last("properties");
        fake::send(job, {{"type", "progress"}, {"bytes", 7}});
        fake::done(job, {{"bytes", 9}, {"name", "b"}});
        QTRY_COMPARE(info.size(), 2);
        QCOMPARE(info[0][0].toMap()["bytes"].toInt(), 7);
        QCOMPARE(info[0][0].toMap()["done"].toBool(), false);
        QCOMPARE(info[1][0].toMap()["bytes"].toInt(), 9);
        QCOMPARE(info[1][0].toMap()["done"].toBool(), true);
        QVERIFY(fake::cancelled(old));
    }
    void shareThroughLocalSend() {
        const auto path = qgetenv("PATH");
        const QString bin = QDir::homePath() + "/bin", log = QDir::homePath() + "/shared";
        QDir().mkpath(bin);
        qputenv("PATH", QFile::encodeName(bin));
        {
            Rig rig;
            QVERIFY(!rig.app.canShare());
            QFile script(bin + "/localsend");
            QVERIFY(script.open(QIODevice::WriteOnly));
            script.write("#!/bin/sh\nprintf '%s\\n' \"$@\" > '" + log.toUtf8() + ".new'\n/bin/mv '" + log.toUtf8() + ".new' '" + log.toUtf8() + "'\n");
            script.close();
            script.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
            rig.app.returned();
            QVERIFY(rig.app.canShare());
            settle(rig);
            rig.app.share({"/h/a%20b", "/h/%FF"});
            QTRY_VERIFY(QFile::exists(log));
            QFile out(log);
            QVERIFY(out.open(QIODevice::ReadOnly));
            QCOMPARE(out.readAll(), "/h/a b\n");
            QVERIFY(rig.toast().contains("1 item left out"));
        }
        qputenv("PATH", path);
    }
    void quittingDuringACopy() {
        fake::cancelTakes(60);
        {
            Rig rig;
            settle(rig);
            rig.app.copy({"/h/b"});
            rig.app.paste();
            for (int i = 0; i < 50; ++i) fake::send(fake::last("copy"), {{"type", "progress"}, {"bytes", i}}, i);
            QTest::qWait(20);
        } // everything is torn down with the job, the watch and events in flight
        QVERIFY(fake::cancelled(fake::last("copy")));
        QCOMPARE(fake::unfinished(), 0);
        QCoreApplication::processEvents();
    }
};
int runAppTests(int c, char **v) { TestApp t; return QTest::qExec(&t, c, v); }
#include "test_app.moc"
