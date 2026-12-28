// SPDX-License-Identifier: MIT
#include "core.h"
#include "fakecore.h"
#include "tests.h"
#include <QElapsedTimer>
#include <QJsonArray>
#include <QtTest>

class TestCore : public QObject {
    Q_OBJECT
private slots:
    void cleanup() { fake::reset(); }

    void eventsArriveInOrderOnThisThread() {
        Core core;
        QStringList seen;
        const auto home = QThread::currentThread();
        bool right = true;
        core.start({{"op", "list"}}, [&](const CoreEvent &e) {
            right &= QThread::currentThread() == home;
            seen += e.isDone() ? QString("done") : e.data["n"].toVariant().toString();
        });
        for (int i = 0; i < 200; ++i) fake::send(fake::last("list"), {{"type", "progress"}, {"n", i}});
        fake::done(fake::last("list"));
        QCOMPARE(seen.size(), 0); // nothing before the event loop runs
        QTRY_COMPARE(seen.size(), 201);
        for (int i = 0; i < 200; ++i) QCOMPARE(seen[i], QString::number(i));
        QCOMPARE(seen.last(), "done");
        QVERIFY(right);
        QCOMPARE(core.running(), 0);
    }
    void entriesAreParsed() {
        Core core;
        Entries got;
        core.start({{"op", "list"}}, [&](const CoreEvent &e) { got.insert(got.end(), e.entries.begin(), e.entries.end()); });
        fake::send(fake::last("list"), {{"type", "entries"}, {"entries", QJsonArray{
            QJsonObject{{"id", "/a%FF"}, {"name", "a\uFFFD"}, {"is_dir", true}, {"items", 3}, {"size", 5e12}, {"modified", 1700000000}}}}});
        QTRY_COMPARE(got.size(), size_t(1));
        QCOMPARE(got[0]->id, "/a%FF");
        QCOMPARE(got[0]->items, 3);
        QCOMPARE(got[0]->size, 5'000'000'000'000);
        QVERIFY(got[0]->isDir && !got[0]->broken);
    }
    void droppedJobIsSilentAndCancelled() {
        Core core;
        int heard = 0;
        auto token = core.start({{"op", "list"}}, [&](const CoreEvent &) { ++heard; });
        const auto job = fake::last("list");
        fake::send(job, {{"type", "progress"}});
        fake::drain(); // the event is queued for this thread already
        core.drop(token);
        QCOMPARE(token, Core::Token(0));
        QVERIFY(fake::cancelled(job));
        fake::drain();
        QTest::qWait(20);
        QCOMPARE(heard, 0);
        QCOMPARE(core.running(), 0);
    }
    void handlerMayDropItself() {
        Core core;
        int heard = 0;
        Core::Token token = 0;
        token = core.start({{"op", "watch"}}, [&](const CoreEvent &) { ++heard; core.drop(token); });
        for (int i = 0; i < 3; ++i) fake::send(fake::last("watch"), {{"type", "changed"}});
        QTRY_COMPARE(heard, 1);
        QTest::qWait(20);
        QCOMPARE(heard, 1);
    }
    void refusedStartStillEnds() {
        Core core;
        fake::refuse(true);
        QString error;
        bool returned = false, late = false;
        core.start({{"op", "copy"}}, [&](const CoreEvent &e) { late = returned; if (e.isDone()) error = e.error(); });
        returned = true;
        QTRY_VERIFY(!error.isEmpty());
        QVERIFY(late);
        QCOMPARE(core.running(), 0);
    }
    void rubbishIsIgnored() {
        Core core;
        int heard = 0;
        core.start({{"op", "list"}}, [&](const CoreEvent &) { ++heard; });
        fake::send(fake::last("list"), {{"no", "type"}});
        fake::done(fake::last("list"));
        QTRY_COMPARE(heard, 1);
    }
    void shutdownWaitsForJobs() {
        fake::cancelTakes(120);
        auto core = std::make_unique<Core>();
        int heard = 0;
        for (int i = 0; i < 5; ++i) core->start({{"op", "copy"}}, [&](const CoreEvent &) { ++heard; });
        QElapsedTimer clock;
        clock.start();
        QVERIFY(core->shutdown(5000));
        QVERIFY(clock.elapsed() >= 100 && clock.elapsed() < 4000);
        QCOMPARE(fake::unfinished(), 0);
        core.reset();
        QTest::qWait(10);
        QCOMPARE(heard, 0);
    }
    void shutdownIsBoundedAndLateEventsHarmless() {
        fake::cancelTakes(-1);
        fake::Job job;
        {
            Core core;
            core.start({{"op", "copy"}}, [](const CoreEvent &) { QFAIL("told after shutdown"); });
            job = fake::last("copy");
            QElapsedTimer clock;
            clock.start();
            QVERIFY(!core.shutdown(100));
            QVERIFY(clock.elapsed() < 2000);
        }
        fake::send(job, {{"type", "progress"}}); // the receiver is gone
        fake::done(job);
        fake::drain();
        QTest::qWait(10);
    }
    void destructionUnderFire() {
        for (int round = 0; round < 50; ++round) {
            Core core;
            for (int i = 0; i < 4; ++i) {
                core.start({{"op", "list"}}, [](const CoreEvent &) {});
                for (int n = 0; n < 20; ++n) fake::send(fake::last("list"), {{"type", "progress"}});
            }
            if (round % 2) QCoreApplication::processEvents();
        }
        QCOMPARE(fake::unfinished(), 0);
    }
};
int runCoreTests(int c, char **v) { TestCore t; return QTest::qExec(&t, c, v); }
#include "test_core.moc"
