// SPDX-License-Identifier: MIT
// The real core, the Qt layer and the real interface, in a home folder made
// for it. Every claim is checked on the disk.
#include "appcontroller.h"
#include "format.h"
#include "setup.h"
#include "shotprovider.h"
#include "theme.h"
#include <QDirIterator>
#include <QElapsedTimer>
#include <QGuiApplication>
#include <QImage>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSignalSpy>
#include <QtTest>
#include <sys/stat.h>
#include <sys/time.h>

namespace {
const std::atomic_bool never = false;

// A JPEG with a date and an orientation, red on the left and blue on the right.
QByteArray jpeg(QSize size, const QByteArray &date, int orientation = 1) {
    QImage image(size, QImage::Format_RGB32);
    for (int y = 0; y < size.height(); ++y)
        for (int x = 0; x < size.width(); ++x) image.setPixel(x, y, x < size.width() / 2 ? qRgb(220, 30, 30) : qRgb(30, 30, 220));
    QByteArray out;
    QBuffer buffer(&out);
    buffer.open(QIODevice::WriteOnly);
    if (!image.save(&buffer, "JPG", 90)) qFatal("no JPEG");
    const auto entry = [](quint16 tag, quint16 type, quint32 n, quint32 value) {
        QByteArray e;
        QDataStream s(&e, QIODevice::WriteOnly);
        s.setByteOrder(QDataStream::LittleEndian);
        s << tag << type << n << value;
        return e;
    };
    QByteArray exif("Exif\0\0II\x2a\0\x08\0\0\0\x02\0", 16);
    exif += entry(0x0112, 3, 1, quint32(orientation)) + entry(0x8769, 4, 1, 38) + QByteArray(4, '\0');
    exif += QByteArray("\x01\0", 2) + entry(0x9003, 2, 20, 56) + QByteArray(4, '\0') + date + '\0';
    const auto n = exif.size() + 2;
    return out.left(2) + QByteArray("\xff\xe1", 2) + char(n >> 8) + char(n & 255) + exif + out.mid(2);
}
void write(const QString &path, const QByteArray &data, qint64 modified = 0) {
    QVERIFY(QDir().mkpath(QFileInfo(path).path()));
    QFile file(path);
    QVERIFY(file.open(QIODevice::WriteOnly));
    QCOMPARE(file.write(data), data.size());
    if (modified) QVERIFY(file.flush() && file.setFileTime(QDateTime::fromSecsSinceEpoch(modified), QFileDevice::FileModificationTime));
}
QString id(const QString &path) { return PathId::fromPath(path.toUtf8()); }
QStringList names(PhotoList *list) {
    QStringList out;
    for (const auto &shot : list->shots()) out += shot->name;
    return out;
}
QStringList g_warnings;
}

class AppTests : public QObject {
    Q_OBJECT
    const QString m_home = QDir::homePath(), m_pictures = m_home + "/Pictures";
private slots:
    void initTestCase() {
        QVERIFY(m_home.startsWith("/tmp/omagallery.")); // never a real home
        qputenv("OMAFILES_SANDBOX", QFile::encodeName(m_home));
    }

    // --- The lists
    void listChanges() {
        const auto shot = [](int i, qint64 taken) {
            auto s = std::make_shared<Shot>();
            s->id = QStringLiteral("/p/%1").arg(i);
            s->taken = taken;
            return s;
        };
        PhotoList list;
        list.rows()->setShape(4, 100, 50);
        QAbstractItemModelTester one(&list), two(list.rows());
        QSignalSpy resets(&list, &QAbstractItemModel::modelReset), rowResets(list.rows(), &QAbstractItemModel::modelReset);
        QRandomGenerator dice(5);
        QList<int> in;
        for (int round = 0; round < 300; ++round) {
            for (int n = int(dice.bounded(6)); n >= 0; --n) {
                const int i = int(dice.bounded(120));
                if (!in.removeOne(i)) in.append(i);
            }
            Shots next;
            std::sort(in.begin(), in.end());
            for (int i : std::as_const(in)) next.append(shot(i, 1'000'000'000 - i * 9000));
            list.set(next);
            QCOMPARE(list.count(), next.size());
            // The rows say the same as the photos, whichever way they came about.
            auto *rows = list.rows();
            int photo = 0;
            qreal y = 0;
            for (int r = 0; r < rows->rowCount(); ++r) {
                const auto at = rows->index(r);
                const int size = at.data(Timeline::Size).toInt();
                QCOMPARE(at.data(Timeline::First).toInt(), photo);
                QCOMPARE(at.data(Timeline::Heading).toString().isEmpty(), size > 0);
                QCOMPARE(rows->yOf(r), y);
                QCOMPARE(rows->rowAt(y + 1), r);
                for (int i = 0; i < size; ++i) QCOMPARE(rows->rowOf(photo + i), r);
                QVERIFY(size <= 4);
                photo += size;
                y += size ? 100 : 50;
            }
            QCOMPARE(photo, list.count());
            QCOMPARE(rows->height(), y);
            for (int i = 0; i < list.count(); ++i) QCOMPARE(list.indexOf(list.idAt(i)), i);
        }
        QVERIFY(resets.size() < 20);
        QCOMPARE(rowResets.size(), 0);
    }
    void days() {
        PhotoList list;
        Shots all;
        // 1 January 2020, 31 December 2019 in its last second, and before 1970.
        for (const qint64 t : {1577836800ll, 1577836799ll, -1ll, -86400ll, -86401ll}) {
            auto s = std::make_shared<Shot>();
            s->id = QString::number(t);
            s->taken = t;
            all.append(s);
        }
        list.set(all);
        QStringList heads;
        for (int i = 0; i < list.rows()->rowCount(); ++i)
            if (const auto h = list.rows()->index(i).data(Timeline::Heading).toString(); !h.isEmpty()) heads += h;
        QCOMPARE(heads, QStringList({"Wed, 1 January 2020", "Tue, 31 December 2019", "Wed, 31 December 1969", "Tue, 30 December 1969"}));
        list.rows()->setMonths(true);
        QCOMPARE(list.rows()->index(0).data(Timeline::Heading).toString(), "January 2020");
        QCOMPARE(list.rows()->monthAt(2), "December 2019");
    }
    void tenThousand() {
        QJsonArray items;
        for (int i = 0; i < 10000; ++i) items.append(QJsonArray{i % 40, QStringLiteral("IMG_%1.jpg").arg(i), 1'700'000'000 - i * 5000, 1, 2'000'000, 0, 1});
        QJsonArray folders;
        for (int i = 0; i < 40; ++i) folders.append(QJsonObject{{"id", QStringLiteral("/p/%1").arg(i)}, {"label", "x"}, {"where", "y"}});
        const auto text = QJsonDocument(QJsonObject{{"type", "items"}, {"folders", folders}, {"items", items}}).toJson(QJsonDocument::Compact);
        QElapsedTimer clock;
        clock.start();
        const auto library = Library::fromJson(QJsonDocument::fromJson(text).object());
        qInfo("10,000 photos: reading the event %lld ms (worker thread)", clock.restart());
        QCOMPARE(library.shots.size(), 10000);
        PhotoList list;
        list.set(library.shots);
        qInfo("10,000 photos: filling the lists %lld ms (interface thread)", clock.restart());
        auto less = library.shots;
        less.removeAt(5000);
        clock.restart();
        list.set(less);
        qInfo("10,000 photos: one less %lld ms (interface thread)", clock.elapsed());
        QCOMPARE(list.count(), 9999);
    }

    // --- Thumbnails
    void thumbnails() {
        const QString cache = m_home + "/thumb-test";
        const QString path = m_home + "/x y%.jpg";
        write(path, jpeg({1600, 1200}, "2020:01:01 10:00:00", 6)); // to be turned right
        const auto shot = id(path) + "?v=1-2";
        auto image = ShotProvider::thumbnail(cache, shot, never);
        QCOMPARE(image.size(), QSize(320, 320));
        QVERIFY2(qRed(image.pixel(160, 20)) > 150 && qBlue(image.pixel(160, 300)) > 150, "red is on top now");
        const auto kept = ShotProvider::fileFor(cache, shot);
        QVERIFY(QFile::exists(kept) && QFileInfo(kept).size() < 40000);
        // From now on the picture itself is not needed.
        QVERIFY(QFile::remove(path));
        QCOMPARE(ShotProvider::thumbnail(cache, shot, never).size(), QSize(320, 320));
        QVERIFY(ShotProvider::thumbnail(cache, id(path) + "?v=2-2", never).isNull());
        // A damaged one is made again.
        write(path, jpeg({400, 300}, "2020:01:01 10:00:00"));
        write(kept, "rubbish");
        QCOMPARE(ShotProvider::thumbnail(cache, shot, never).size(), QSize(300, 300));
        // Not a picture: nothing, and nothing kept.
        for (const QByteArray &bad : {QByteArray("no picture"), QByteArray("<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'/>"), QByteArray()}) {
            write(m_home + "/bad.png", bad);
            QVERIFY(ShotProvider::thumbnail(cache, id(m_home + "/bad.png") + "?v=1", never).isNull());
        }
        QCOMPARE(::mkfifo(qPrintable(m_home + "/pipe.jpg"), 0600), 0);
        QVERIFY(ShotProvider::thumbnail(cache, id(m_home + "/pipe.jpg") + "?v=1", never).isNull());
    }
    void cameraSize() {
        // Noise on it, or it would be far smaller than a photo.
        QImage image(4032, 3024, QImage::Format_RGB32);
        QRandomGenerator dice(3);
        for (int y = 0; y < image.height(); ++y)
            for (int x = 0; x < image.width(); ++x) image.setPixel(x, y, qRgb(x / 16 + int(dice.bounded(24)), y / 12, 128));
        const auto path = m_home + "/big.jpg";
        QVERIFY(image.save(path, "JPG", 90));
        const auto shot = id(path) + "?v=1";
        QElapsedTimer clock;
        clock.start();
        QCOMPARE(ShotProvider::thumbnail(m_home + "/big-test", shot, never).size(), QSize(320, 320));
        const auto made = clock.restart();
        QCOMPARE(ShotProvider::thumbnail(m_home + "/big-test", shot, never).size(), QSize(320, 320));
        qInfo("12 megapixels, %.1f MB: thumbnail made in %lld ms, from the cache %lld ms", double(QFileInfo(path).size()) / 1e6, made, clock.elapsed());
    }
    void trimming() {
        const QString cache = m_home + "/trim-test";
        QStringList files;
        for (int i = 0; i < 10; ++i) {
            files += ShotProvider::fileFor(cache, QString::number(i));
            write(files.last(), QByteArray(1000, 'x'), 1000 + i);
        }
        write(cache + "/not-ours.jpg", QByteArray(9000, 'x'), 1);
        ShotProvider::trim(cache, 10000);
        for (const auto &file : files) QVERIFY(QFile::exists(file));
        ShotProvider::trim(cache, 8000);
        for (int i = 0; i < 10; ++i) QCOMPARE(QFile::exists(files[i]), i >= 4);
        QVERIFY(QFile::exists(cache + "/not-ours.jpg"));
    }

    // --- All of it
    void wholeApp() {
        const auto camera = m_pictures + "/camera/";
        write(camera + "a.jpg", jpeg({1200, 900}, "2026:03:01 10:00:00"));
        write(camera + "b.jpg", jpeg({1200, 900}, "2026:03:01 11:00:00", 6));
        write(camera + "c.jpg", jpeg({640, 480}, "2025:12:24 20:00:00"));
        write(m_pictures + "/Screenshots/s.png", [] { QByteArray out; QBuffer b(&out); b.open(QIODevice::WriteOnly); QImage i(300, 600, QImage::Format_ARGB32); i.fill(Qt::green); i.save(&b, "PNG"); return out; }(), 1'600'000'000);
        write(m_home + "/Videos/v.mp4", "x", 1'500'000'000);
        const auto snapshot = [this] {
            QStringList out;
            QDirIterator it(m_home, {"*.jpg", "*.png", "*.mp4"}, QDir::Files | QDir::Hidden, QDirIterator::Subdirectories);
            while (it.hasNext()) {
                const auto info = it.nextFileInfo();
                if (info.filePath().contains("/Pictures/") || info.filePath().contains("/Videos/"))
                    out += info.filePath() + ' ' + QString::number(info.size()) + ' ' + info.lastModified().toString(Qt::ISODateWithMs);
            }
            out.sort();
            return out;
        };
        const auto before = snapshot();

        qInstallMessageHandler([](QtMsgType type, const QMessageLogContext &, const QString &text) {
            // Qt 6.12 says this about its own type.
            if (type != QtInfoMsg && type != QtDebugMsg && !text.contains("QQuickPinchArea overrides")) g_warnings += text;
            fprintf(stderr, "%s\n", qPrintable(text));
        });
        Core core;
        Theme theme;
        AppController app(&core);
        Selection selection;
        QSignalSpy toasts(&app, &AppController::toast), details(&app, &AppController::detailsReady);
        QQmlApplicationEngine engine;
        Omakit::equip(engine, theme);
        engine.addImageProvider("shot", new ShotProvider);
        engine.rootContext()->setContextProperty("app", &app);
        engine.rootContext()->setContextProperty("selection", &selection);
        engine.load(QUrl("qrc:/qml/Main.qml"));
        QCOMPARE(engine.rootObjects().size(), 1);
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        QTRY_VERIFY(app.complete());
        QCOMPARE(names(app.photos()), QStringList({"b.jpg", "a.jpg", "c.jpg", "s.png", "v.mp4"}));
        QStringList albums;
        for (const auto &a : app.albums()) albums += a.toMap()["label"].toString() + a.toMap()["count"].toString();
        QCOMPARE(albums, QStringList({"camera3", "Screenshots1", "Videos1"}));
        // Thumbnails arrive and are kept.
        const auto kept = [this] { int n = 0; for (QDirIterator it(m_home + "/.cache/omagallery/thumbs", QDir::Files, QDirIterator::Subdirectories); it.hasNext(); it.next()) ++n; return n; };
        QTRY_COMPARE_WITH_TIMEOUT(kept(), 4, 20000);

        app.details(id(camera + "b.jpg"));
        QTRY_COMPARE(details.size(), 1);
        const auto info = details[0][0].toMap();
        QCOMPARE(info["width"].toInt(), 900); // as it is seen, not as it is stored
        QCOMPARE(info["height"].toInt(), 1200);
        QCOMPARE(info["taken"].toString(), "Sunday, 1 March 2026, 11:00");
        QCOMPARE(info["where"].toString(), "~/Pictures/camera");
        QCOMPARE(info["format"].toString(), "JPEG");

        app.openAlbum(id(m_pictures + "/camera"));
        QCOMPARE(names(app.album()), QStringList({"b.jpg", "a.jpg", "c.jpg"}));
        QCOMPARE(app.albumLabel(), "camera");
        app.closeAlbum();

        // The viewer shows the picture the right way up.
        QMetaObject::invokeMethod(&app, "shown", Q_ARG(QString, "")); // the interface survives nonsense
        app.show(id(camera + "b.jpg"));
        QTest::qWait(1500);
        const auto screen = window->grabWindow();
        QVERIFY(!screen.isNull());
        const auto w = screen.width(), h = screen.height();
        QVERIFY2(qRed(screen.pixel(w / 2, h * 2 / 5)) > 150 && qBlue(screen.pixel(w / 2, h * 3 / 5)) > 150, "red above blue");
        QTest::keyClick(window, Qt::Key_Escape);

        // Trash and undo, on the disk.
        QCOMPARE(snapshot(), before);
        app.trash({id(camera + "a.jpg"), id(camera + "c.jpg")});
        QTRY_COMPARE(toasts.size(), 1);
        QCOMPARE(toasts[0][0].toString(), "2 items moved to the trash.");
        QVERIFY(toasts[0][1].toBool());
        QTRY_COMPARE(names(app.photos()), QStringList({"b.jpg", "s.png", "v.mp4"}));
        QVERIFY(!QFile::exists(camera + "a.jpg"));
        QVERIFY(QFile::exists(m_home + "/.local/share/Trash/files/a.jpg"));
        QVERIFY(!app.undoLabel().isEmpty());
        QSignalSpy restored(&app, &AppController::restored);
        app.undo();
        QTRY_COMPARE(restored.size(), 1);
        QTRY_COMPARE(app.photos()->count(), 5);
        QCOMPARE(snapshot(), before);
        QVERIFY(app.undoLabel().isEmpty());

        // Somebody takes a photo.
        write(camera + "new.jpg", jpeg({640, 480}, "2026:12:28 10:00:00"));
        QTRY_COMPARE(names(app.photos()).first(), "new.jpg");

        app.setMonths(true);
        app.show(id(m_home + "/no such.jpg"));
        QCOMPARE(toasts.last()[0].toString(), "This file cannot be opened. It may be gone.");
        QVERIFY(core.shutdown(10000));
        QCOMPARE(core.running(), 0);
        qInstallMessageHandler(nullptr);
        QCOMPARE(g_warnings, QStringList());
    }
};

int main(int argc, char **argv) {
    QGuiApplication application(argc, argv);
    Omakit::prepare(application, "omagallery", "Gallery", "test", "org.omamobile.Gallery");
    AppTests tests;
    return QTest::qExec(&tests, argc, argv);
}
#include "app_tests.moc"
