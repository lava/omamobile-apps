// SPDX-License-Identifier: MIT
#include "filesmodel.h"
#include "format.h"
#include "selection.h"
#include "tests.h"
#include <QAbstractItemModelTester>
#include <QElapsedTimer>
#include <QQmlComponent>
#include <QQmlContext>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickWindow>
#include <QRandomGenerator>
#include <QSignalSpy>
#include <QtTest>
#include <algorithm>

namespace {
EntryPtr entry(const QString &name, qint64 size = 1) {
    Entry e;
    e.id = "/t/" + name;
    e.name = name;
    e.kind = "text";
    e.size = size;
    return std::make_shared<const Entry>(e);
}
Entries list(const QString &letters) {
    Entries out;
    for (const auto letter : letters) out.push_back(entry(QString(letter)));
    return out;
}
QString shown(const FilesModel &m) {
    QString out;
    for (const auto &e : m.entries()) out += e->name;
    return out;
}
}

class TestModel : public QObject {
    Q_OBJECT
private slots:
    void changesAreRowChanges_data() {
        QTest::addColumn<QString>("from");
        QTest::addColumn<QString>("to");
        QTest::addColumn<int>("inserts");
        QTest::addColumn<int>("removes");
        QTest::addColumn<int>("moves");
        QTest::newRow("same") << "abcd" << "abcd" << 0 << 0 << 0;
        QTest::newRow("add in the middle") << "abd" << "abcd" << 1 << 0 << 0;
        QTest::newRow("two runs") << "bd" << "abcde" << 3 << 0 << 0;
        QTest::newRow("remove run") << "abcde" << "ae" << 0 << 1 << 0;
        QTest::newRow("first to last") << "abcde" << "bcdea" << 0 << 0 << 1;
        QTest::newRow("last to first") << "abcde" << "eabcd" << 0 << 0 << 1;
        QTest::newRow("reverse") << "abcd" << "dcba" << 0 << 0 << 3;
        QTest::newRow("all at once") << "abcdef" << "xfbdy" << 2 << 3 << 1;
        QTest::newRow("to empty") << "abc" << "" << 0 << 1 << 0;
        QTest::newRow("from empty") << "" << "abc" << 1 << 0 << 0;
        QTest::newRow("twice the same id") << "ab" << "abab" << 0 << 0 << 0;
    }
    void changesAreRowChanges() {
        QFETCH(QString, from);
        QFETCH(QString, to);
        FilesModel model;
        QAbstractItemModelTester tester(&model, QAbstractItemModelTester::FailureReportingMode::QtTest);
        model.reset(list(from));
        QSignalSpy resets(&model, &QAbstractItemModel::modelReset), inserts(&model, &QAbstractItemModel::rowsInserted),
            removes(&model, &QAbstractItemModel::rowsRemoved), moves(&model, &QAbstractItemModel::rowsMoved),
            changes(&model, &QAbstractItemModel::dataChanged);
        model.update(list(to));
        QCOMPARE(shown(model), to == "abab" ? QString("ab") : to);
        QCOMPARE(resets.size(), 0);
        QTEST(int(inserts.size()), "inserts");
        QTEST(int(removes.size()), "removes");
        QTEST(int(moves.size()), "moves");
        QCOMPARE(changes.size(), 0);
    }
    void randomChanges() {
        QRandomGenerator random(7);
        FilesModel model;
        QAbstractItemModelTester tester(&model, QAbstractItemModelTester::FailureReportingMode::QtTest);
        QSignalSpy resets(&model, &QAbstractItemModel::modelReset);
        for (int round = 0; round < 400; ++round) {
            Entries next;
            const int span = round % 40 == 0 ? 300 : 30; // now and then more moves than maxMoves
            for (int i = 0; i < span; ++i)
                if (random.bounded(3)) next.push_back(entry("f" + QString::number(i), random.bounded(3)));
            if (round % 2) std::shuffle(next.begin(), next.end(), random);
            const auto wanted = next;
            model.update(std::move(next));
            QCOMPARE(model.entries().size(), wanted.size());
            for (size_t i = 0; i < wanted.size(); ++i) {
                QVERIFY(*model.entries()[i] == *wanted[i]);
                QCOMPARE(model.rowOf(wanted[i]->id), int(i));
            }
        }
        QCOMPARE(resets.size(), 0);
    }
    void changedContentsAreAnnounced() {
        FilesModel model;
        model.reset(list("abc"));
        QSignalSpy changes(&model, &QAbstractItemModel::dataChanged);
        model.update({entry("a"), entry("b", 2048), entry("c")});
        QCOMPARE(changes.size(), 1);
        QCOMPARE(changes[0][0].toModelIndex().row(), 1);
        QCOMPARE(model.data(model.index(1), FilesModel::SizeText).toString(), "2.0 kB");
    }
    void tenThousand() {
        Entries all;
        for (int i = 0; i < 10000; ++i) all.push_back(entry(QString::number(i)));
        FilesModel model;
        QElapsedTimer clock;
        const auto measure = [&](const char *what, Entries next) {
            clock.start();
            const auto wanted = next;
            model.update(std::move(next));
            const auto ms = clock.elapsed();
            qInfo("10 000 rows, %s: %lld ms", what, ms);
            QCOMPARE(model.entries().size(), wanted.size());
            QVERIFY(ms < 5000);
        };
        model.reset(all);
        measure("nothing changed", all);
        auto some = all;
        some.erase(some.begin() + 5000);
        some.push_back(entry("new"));
        measure("one gone, one new", some);
        auto shuffled = all;
        std::shuffle(shuffled.begin(), shuffled.end(), QRandomGenerator(3));
        measure("another order", shuffled);
        Entries half;
        for (size_t i = 0; i < all.size(); i += 2) half.push_back(all[i]);
        model.reset(all);
        measure("every other one gone", half);
    }
    void rolesAndTexts() {
        FilesModel model;
        Entry e;
        e.id = "/t/a%20b%23.jpg"; e.name = "a b#.jpg"; e.kind = "image"; e.size = 1234567; e.modified = 1500000000;
        Entry d;
        d.id = "/t/d"; d.name = "d"; d.kind = "folder"; d.isDir = true; d.items = 1;
        Entry t;
        t.id = "trash:1"; t.name = "t"; t.kind = "image"; t.origin = "Documents"; t.deleted = 1500000000;
        Entry b;
        b.id = "/t/b"; b.name = "b"; b.kind = "other"; b.broken = b.isLink = true;
        model.reset({std::make_shared<const Entry>(e), std::make_shared<const Entry>(d),
                     std::make_shared<const Entry>(t), std::make_shared<const Entry>(b)});
        const auto get = [&](int row, int role) { return model.data(model.index(row), role); };
        QCOMPARE(get(0, FilesModel::SizeText).toString(), "1.2 MB");
        QVERIFY(get(0, FilesModel::Detail).toString().contains("2017"));
        QCOMPARE(get(0, FilesModel::ThumbSource).toString(), "image://thumb//t/a%20b%23.jpg?v=1500000000-1234567");
        QCOMPARE(get(1, FilesModel::Detail).toString(), "1 item");
        model.setIconColors("#112233", "#445566");
        QCOMPARE(get(1, FilesModel::IconSource).toString(), "image://icon/folder?color=#112233");
        QVERIFY(get(2, FilesModel::Detail).toString().startsWith("From Documents"));
        QCOMPARE(get(2, FilesModel::ThumbSource).toString(), "");
        QCOMPARE(get(3, FilesModel::Detail).toString(), "Broken link");
        QCOMPARE(model.ids({1, 99, -1, 0}), QStringList({"/t/d", "/t/a%20b%23.jpg"}));
        // Every role QML is promised is there.
        for (const char *role : {"fileId", "name", "isDir", "isLink", "broken", "sizeText", "dateText", "detail", "kind",
                                 "iconSource", "thumbSource", "hidden", "where", "selected"})
            QVERIFY2(model.roleNames().values().contains(role), role);
    }
    void dates() {
        const QDateTime now(QDate(2026, 5, 4), QTime(12, 0));
        const auto text = [&](const QDateTime &t) { return Format::date(t.toSecsSinceEpoch(), now); };
        QCOMPARE(text(now.addSecs(-3600)), "11:00");
        QCOMPARE(text(now.addDays(-1)), "Yesterday");
        QCOMPARE(text(QDateTime(QDate(2026, 1, 3), QTime(8, 0))), "3 Jan");
        QCOMPARE(text(QDateTime(QDate(2025, 12, 31), QTime(8, 0))), "31 Dec 2025");
        QCOMPARE(Format::date(0), "");
    }
    void idsAndPaths() {
        QByteArray all;
        for (int c = 1; c < 256; ++c) all.append(char(c));
        const QString id = PathId::fromPath("/x" + all);
        QCOMPARE(PathId::toPath(id), "/x" + all);
        for (const QChar c : id) QVERIFY(c.isLetterOrNumber() || QString("/._~-%").contains(c));
    }
    void selection() {
        FilesModel model;
        Selection selection(&model);
        QSignalSpy changed(&selection, &Selection::changed);
        model.reset(list("abcd"));
        selection.toggle("/t/c");
        selection.set("/t/a", true);
        selection.set("/t/nowhere", true);
        QCOMPARE(selection.ids(), QStringList({"/t/a", "/t/c"})); // list order
        QCOMPARE(changed.size(), 2);
        QVERIFY(selection.active());
        QCOMPARE(model.data(model.index(2), FilesModel::Selected).toBool(), true);
        model.update(list("cbx"));
        selection.prune();
        QCOMPARE(selection.ids(), QStringList({"/t/c"}));
        selection.selectAll();
        QCOMPARE(selection.count(), 3);
        selection.clear();
        QVERIFY(!selection.active());
        QCOMPARE(model.data(model.index(0), FilesModel::Selected).toBool(), false);
    }
    void listViewStaysWhereItWas() {
        FilesModel model;
        Entries all;
        for (int i = 0; i < 500; ++i) all.push_back(entry(QString::number(1000 + i)));
        model.reset(all);
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("files", &model);
        QQmlComponent component(&engine);
        component.setData("import QtQuick\nListView { width: 300; height: 640; model: files; reuseItems: true;"
                          "delegate: Item { required property string name; width: 300; height: 64 } }", QUrl());
        std::unique_ptr<QQuickItem> view(qobject_cast<QQuickItem *>(component.create()));
        QVERIFY2(view, qPrintable(component.errorString()));
        QQuickWindow window;
        window.resize(300, 640);
        view->setParentItem(window.contentItem());
        window.show();
        view->setProperty("contentY", 100 * 64 + 10);
        const auto top = [&] {
            const qreal y = view->property("contentY").toReal() + 1;
            QQuickItem *item = nullptr;
            QMetaObject::invokeMethod(view.get(), "itemAt", Q_RETURN_ARG(QQuickItem *, item), Q_ARG(qreal, 1), Q_ARG(qreal, y));
            return item ? item->property("name").toString() : QString();
        };
        QTRY_COMPARE(top(), "1100");
        auto next = all;
        next.erase(next.begin() + 300, next.begin() + 310);
        next.erase(next.begin() + 20);
        next.insert(next.begin() + 5, {entry("new1"), entry("new2")});
        next[200] = entry(next[200]->name, 99);
        model.update(next);
        QTest::qWait(50);
        QCOMPARE(top(), "1100");
        QCOMPARE(view->property("count").toInt(), int(next.size()));
    }
};
int runModelTests(int c, char **v) { TestModel t; return QTest::qExec(&t, c, v); }
#include "test_model.moc"
