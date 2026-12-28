// SPDX-License-Identifier: MIT
// The app's C++ against the real service, which program.sh starts on a bus of its own.
#include "alarms.h"
#include "stopwatch.h"
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

class AppTest : public QObject {
    Q_OBJECT
private slots:
    void stopwatchGoesOnWhileClosed() {
        QTemporaryDir dir;
        const auto file = dir.filePath("a/stopwatch.json");
        double before = 0;
        {
            Stopwatch watch(file);
            QVERIFY(!watch.running());
            QCOMPARE(watch.elapsed(), 0.0);
            watch.start();
            QTest::qWait(60);
            watch.lap();
            before = watch.elapsed();
            QVERIFY(before >= 55);
        }
        QTest::qWait(60);
        Stopwatch watch(file);
        QVERIFY(watch.running());
        QVERIFY(watch.elapsed() >= before + 55);
        QCOMPARE(watch.laps().size(), 1);
        watch.stop();
        const auto held = watch.elapsed();
        QTest::qWait(30);
        QCOMPARE(Stopwatch(file).elapsed(), held);
        watch.reset();
        QCOMPARE(Stopwatch(file).elapsed(), 0.0);
        QVERIFY(Stopwatch(file).laps().isEmpty());
    }
    void stopwatchAfterARestartOfThePhone() {
        QTemporaryDir dir;
        const auto file = dir.filePath("s.json");
        const auto put = [&](const QByteArray &text) { QFile f(file); QVERIFY(f.open(QIODevice::WriteOnly)); f.write(text); };
        put(R"({"since":5,"before":7000,"boot":"another","laps":[100]})");
        QVERIFY(!Stopwatch(file).running());
        QCOMPARE(Stopwatch(file).elapsed(), 7000.0);
        put("{\"since\":");
        QCOMPARE(Stopwatch(file).elapsed(), 0.0);
    }
    void setsAnAlarm() {
        Alarms app;
        QTRY_VERIFY(app.connected());
        QTRY_COMPARE(app.sounds().size(), 4);
        QVERIFY(app.sounds().first().toMap().contains("label"));
        QSignalSpy saved(&app, &Alarms::saved), failed(&app, &Alarms::failed);
        app.save({{"op", "add"}, {"time", "07:30"}, {"days", "mon,fri"}, {"label", "Gym"}, {"snooze_minutes", 9}, {"vibrate", true}});
        QTRY_COMPARE(saved.size(), 1);
        const auto alarm = saved[0][0].toMap()["alarm"].toMap();
        QCOMPARE(alarm["label"].toString(), "Gym");
        QVERIFY(alarm["next"].toMap()["unix_ms"].toDouble() > app.now());
        QTRY_COMPARE(app.state()["alarms"].toList().size(), 1);
        app.request({{"op", "disable"}, {"id", alarm["id"]}});
        QTRY_COMPARE(app.state()["alarms"].toList()[0].toMap()["enabled"].toBool(), false);
        QCOMPARE(failed.size(), 0);
        app.request({{"op", "edit"}, {"id", "a99"}, {"label", "x"}});
        QTRY_COMPARE(failed.size(), 1);
        QVERIFY(failed[0][0].toString().contains("a99"));
        app.request({{"op", "remove"}, {"id", alarm["id"]}});
        QTRY_VERIFY(app.state()["alarms"].toList().isEmpty());
    }
};
QTEST_GUILESS_MAIN(AppTest)
#include "test_app.moc"
