// SPDX-License-Identifier: MIT
#include "iconprovider.h"
#include "preview.h"
#include "tests.h"
#include <QBuffer>
#include <QPageSize>
#include <QPainter>
#include <QPdfWriter>
#include <QTemporaryDir>
#include <QtTest>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

class TestPreview : public QObject {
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
private slots:
    void previewText() {
        put("t", "one\r\n\nthr\xc3\xa4\n");
        QCOMPARE(Preview::read(at("t"), "text")["lines"].toStringList(), QStringList({"one", "", QString::fromUtf8("thr\xc3\xa4")}));
        QCOMPARE(Preview::read(at("t"), "text")["cut"].toBool(), false);
        put("empty", "");
        QCOMPARE(Preview::read(at("empty"), "text")["lines"].toStringList(), QStringList({""}));
        put("latin", "caf\xe9");
        QCOMPARE(Preview::read(at("latin"), "text")["lines"].toStringList(), QStringList({QString::fromLatin1("caf\xe9")}));
        put("binary", QByteArray("\x7f" "ELF\0\0", 6));
        QVERIFY(Preview::read(at("binary"), "text").contains("error"));
        // Cut in the middle of a character, and one line without an end.
        put("long", "x" + QByteArray("\xc3\xa4").repeated(200000));
        const auto info = Preview::read(at("long"), "text");
        QVERIFY(info["cut"].toBool());
        const auto lines = info["lines"].toStringList();
        QVERIFY(!lines.join("").contains(QChar::ReplacementCharacter) && !lines.join("").contains(QChar(0xC3)));
        for (const auto &line : lines) QVERIFY(line.size() <= 2000);
        QVERIFY(Preview::read(at("missing"), "text").contains("error"));
        QCOMPARE(::mkfifo(at("pipe").constData(), 0600), 0);
        QVERIFY(Preview::read(at("pipe"), "text").contains("error"));
    }
    void previewPdf() {
        const QByteArray name = "a $(b) \xff \xc3\xa4.pdf"; // any bytes will do
        QByteArray raw;
        QBuffer buffer(&raw);
        buffer.open(QIODevice::WriteOnly);
        {
            QPdfWriter writer(&buffer);
            writer.setPageSize(QPageSize(QSizeF(100, 200), QPageSize::Point));
            writer.setPageMargins({});
            QPainter painter(&writer);
            painter.fillRect(painter.window(), Qt::red);
            writer.newPage();
            painter.fillRect(painter.window(), Qt::blue);
        }
        put(name, raw);
        const auto info = Preview::read(at(name), "pdf");
        QVERIFY2(!info.contains("error"), qPrintable(info["error"].toString()));
        QCOMPARE(info["pages"].toInt(), 2);
        QCOMPARE(qRound(info["ratio"].toDouble() * 10), 20);
        const auto second = Preview::page(at(name), 2, 300, m_no);
        QCOMPARE(second.size(), QSize(300, 600));
        QCOMPARE(second.pixelColor(150, 300), QColor(Qt::blue));
        QVERIFY(Preview::page(at(name), 3, 300, m_no).isNull());
        put("bad.pdf", "%PDF-1.7 rubbish");
        QVERIFY(Preview::read(at("bad.pdf"), "pdf").contains("error"));
        QVERIFY(Preview::page(at("bad.pdf"), 1, 300, m_no).isNull());
        const std::atomic_bool yes = true;
        QVERIFY(Preview::page(at(name), 1, 2400, yes).isNull()); // given up at once
    }
    void kindsHaveIcons() {
        // Each kind the core may report has a picture of its own.
        for (const char *kind : {"folder", "image", "video", "audio", "text", "code", "pdf", "document", "archive", "app", "other"})
            QVERIFY2(!IconProvider::fileOf(kind).isEmpty(), kind);
    }
};
int runPreviewTests(int c, char **v) { TestPreview t; return QTest::qExec(&t, c, v); }
#include "test_preview.moc"
