// SPDX-License-Identifier: MIT
#include "format.h"
#include "iconprovider.h"
#include "tests.h"
#include "thumbprovider.h"
#include <QElapsedTimer>
#include <QImage>
#include <QBuffer>
#include <QImageReader>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTemporaryDir>
#include <QtEndian>
#include <QtTest>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

class TestImages : public QObject {
    Q_OBJECT
    QTemporaryDir m_dir;
    const std::atomic_bool m_no = false;
    QByteArray at(const QByteArray &name) const { return QFile::encodeName(m_dir.path()) + '/' + name; }
    void put(const QByteArray &name, const QByteArray &bytes) const {
        const int fd = ::open(at(name).constData(), O_CREAT | O_WRONLY | O_TRUNC, 0600);
        QVERIFY(fd >= 0);
        QCOMPARE(::write(fd, bytes.constData(), size_t(bytes.size())), bytes.size());
        ::close(fd);
    }
    static QByteArray encoded(const QImage &image, const char *format) {
        QByteArray out;
        QBuffer buffer(&out);
        buffer.open(QIODevice::WriteOnly);
        image.save(&buffer, format);
        return out;
    }
    // Left half red, right half blue.
    static QImage halves(int w, int h) {
        QImage image(w, h, QImage::Format_RGB32);
        for (int y = 0; y < h; ++y)
            for (int x = 0; x < w; ++x) image.setPixelColor(x, y, x < w / 2 ? Qt::red : Qt::blue);
        return image;
    }
private slots:
    void ordinary() {
        put("a.jpg", encoded(halves(800, 400), "jpg"));
        const auto image = ThumbProvider::load(at("a.jpg"), {100, 100}, m_no);
        QCOMPARE(image.size(), QSize(200, 100)); // fills a square when cropped
        put("small.png", encoded(halves(10, 10), "png"));
        QCOMPARE(ThumbProvider::load(at("small.png"), {100, 100}, m_no).size(), QSize(10, 10));
        put("strip.png", encoded(halves(6000, 10), "png"));
        QVERIFY(ThumbProvider::load(at("strip.png"), {100, 100}, m_no).width() <= 300);
        QCOMPARE(ThumbProvider::load(at("a.jpg"), {}, m_no).height(), 256);
    }
    void exifOrientation() {
        auto jpeg = encoded(halves(400, 200), "jpg");
        // APP1 with one IFD entry: Orientation = 6 (turn right by 90 degrees).
        QByteArray exif = QByteArray::fromHex("ffe10022") + QByteArray("Exif\0\0", 6)
            + QByteArray::fromHex("4d4d002a00000008" "0001" "0112000300000001" "00060000" "00000000");
        jpeg.insert(2, exif);
        put("turned.jpg", jpeg);
        const auto image = ThumbProvider::load(at("turned.jpg"), {100, 100}, m_no);
        QCOMPARE(image.size(), QSize(100, 200));
        QVERIFY(image.pixelColor(50, 20).red() > 200); // what was left is now on top
        QVERIFY(image.pixelColor(50, 180).blue() > 200);
    }
    void hostile() {
        // A PNG header that promises 60000 x 60000 pixels.
        auto png = encoded(halves(10, 10), "png");
        qToBigEndian<quint32>(60000, png.data() + 16);
        qToBigEndian<quint32>(60000, png.data() + 20);
        quint32 crc = ~0u; // of the header chunk, or the decoder stops at that
        for (int i = 12; i < 29; ++i) {
            crc ^= quint8(png[i]);
            for (int bit = 0; bit < 8; ++bit) crc = (crc >> 1) ^ (crc & 1 ? 0xedb88320u : 0);
        }
        qToBigEndian<quint32>(~crc, png.data() + 29);
        put("bomb.png", png);
        QBuffer check(&png);
        QCOMPARE(QImageReader(&check).size(), QSize(60000, 60000));
        put("empty.jpg", "");
        put("text.jpg", "not a picture");
        put("vector.jpg", "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\"/>");
        put("cut.jpg", encoded(halves(800, 400), "jpg").left(200));
        QCOMPARE(::mkfifo(at("pipe.jpg").constData(), 0600), 0);
        QElapsedTimer clock;
        clock.start();
        for (const char *name : {"bomb.png", "empty.jpg", "text.jpg", "vector.jpg", "pipe.jpg", "absent.jpg", ""})
            QVERIFY2(ThumbProvider::load(at(name), {100, 100}, m_no).isNull(), name);
        ThumbProvider::load(at("cut.jpg"), {100, 100}, m_no); // anything but a crash
        QVERIFY(ThumbProvider::load("/dev/zero", {100, 100}, m_no).isNull());
        QVERIFY(ThumbProvider::load("relative.jpg", {100, 100}, m_no).isNull());
        QVERIFY(clock.elapsed() < 2000);
    }
    void throughQmlWithAnyName() {
        QByteArray name = "%41 ?v=1 #\xff\xc3\xa4\n&\"\\%.png"; // not UTF-8, and full of URL syntax
        put(name, encoded(halves(64, 64), "png"));
        QQmlEngine engine;
        engine.addImageProvider("thumb", new ThumbProvider);
        QQmlComponent component(&engine);
        component.setData("import QtQuick\nImage { asynchronous: true; sourceSize: Qt.size(32, 32) }", QUrl());
        std::unique_ptr<QObject> image(component.create());
        QVERIFY(image);
        const QString id = PathId::fromPath(at(name));
        for (const QString &suffix : {QString(), QString("?v=5-6")}) {
            image->setProperty("source", QUrl());
            image->setProperty("source", "image://thumb/" + id + suffix);
            QTRY_COMPARE(image->property("status").toInt(), 1); // Ready
        }
    }
    void cancelledRequestsAreNotDecoded() {
        put("big.jpg", encoded(halves(3000, 2000), "jpg"));
        ThumbProvider provider;
        QList<QQuickImageResponse *> responses;
        int finished = 0;
        const int before = ThumbProvider::decoded();
        for (int i = 0; i < 100; ++i) {
            auto *r = provider.requestImageResponse(PathId::fromPath(at("big.jpg")), {100, 100});
            connect(r, &QQuickImageResponse::finished, this, [&] { ++finished; });
            responses.append(r);
        }
        for (auto *r : responses) r->cancel();
        QTRY_COMPARE_WITH_TIMEOUT(finished, 100, 10000); // each ends exactly once all the same
        QVERIFY2(ThumbProvider::decoded() - before <= 4, qPrintable(QString::number(ThumbProvider::decoded() - before)));
        qDeleteAll(responses);
    }
    void providerGoesAwayWhileBusy() {
        auto *provider = new ThumbProvider;
        QList<QQuickImageResponse *> responses;
        for (int i = 0; i < 20; ++i) responses.append(provider->requestImageResponse(PathId::fromPath(at("big.jpg")), {100, 100}));
        qDeleteAll(responses.first(10));
        delete provider;
        QCoreApplication::processEvents();
        qDeleteAll(responses.sliced(10));
    }
    void photoSpeed() {
        put("photo.jpg", encoded(halves(4000, 3000), "jpg"));
        QElapsedTimer clock;
        clock.start();
        QVERIFY(!ThumbProvider::load(at("photo.jpg"), {144, 144}, m_no).isNull());
        qInfo("12 megapixel JPEG to a thumbnail: %lld ms", clock.elapsed());
    }
    void icons() {
        IconProvider provider;
        QSize size;
        for (const char *id : {"folder?color=#ff0000", "folder?color=%23ff0000"}) {
            const auto image = provider.requestImage(id, &size, {48, 48});
            QCOMPARE(size, QSize(48, 48));
            int coloured = 0;
            for (int y = 0; y < 48; ++y)
                for (int x = 0; x < 48; ++x)
                    if (const auto c = image.pixelColor(x, y); c.alpha() > 200) { QVERIFY(c.red() > 200 && c.green() < 60); ++coloured; }
            QVERIFY(coloured > 20);
        }
        for (const char *id : {"../../etc/passwd", "no-such-icon", ""}) // still something to see
            QVERIFY(!provider.requestImage(id, &size, {}).isNull());
        // Each kind the core may report has a picture of its own.
        for (const char *kind : {"folder", "image", "video", "audio", "text", "code", "pdf", "document", "archive", "app", "other"})
            QVERIFY2(QFile::exists(QString(":/qml/icons/%1.svg").arg(kind)), kind);
    }
};
int runImageTests(int c, char **v) { TestImages t; return QTest::qExec(&t, c, v); }
#include "test_images.moc"
