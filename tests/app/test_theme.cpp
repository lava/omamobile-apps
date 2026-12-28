// SPDX-License-Identifier: MIT
#include "tests.h"
#include "theme.h"
#include <QDir>
#include <QSignalSpy>
#include <QtTest>

class TestTheme : public QObject {
    Q_OBJECT
    QString current() const { return QDir::homePath() + "/.local/state/omarchy/current"; }
    static void write(const QString &path, const QByteArray &text) {
        QDir().mkpath(QFileInfo(path).path());
        QFile file(path);
        QVERIFY(file.open(QIODevice::WriteOnly));
        file.write(text);
    }
    static QByteArray colors(const char *background) {
        return QByteArray("mode = \"dark\"\n\naccent = \"#7aa2f7\"\nbackground = \"") + background + "\" # note\nforeground = \"#a9b1d6\"\n";
    }
private slots:
    void cleanup() { QDir(QDir::homePath() + "/.local/state/omarchy").removeRecursively(); }

    void fallbacks() {
        Theme theme;
        QCOMPARE(theme.background(), QColor("#101315"));
        QCOMPARE(theme.fontFamily(), "monospace");
        QCOMPARE(theme.fontScale(), 1.0);
        QCOMPARE(theme.radius(), 0.0);
        QCOMPARE(Theme::colorsFrom("rubbish = \n[[[\nbackground = \"red\"").background, QColor("#101315"));
    }
    void onAccentIsReadable() {
        for (const char *accent : {"#7aa2f7", "#ffffff", "#000000", "#777777", "#1e66f5", "#ff0000", "#ffff00"}) {
            const auto c = Theme::colorsFrom(colors("#1a1b26").replace("#7aa2f7", accent));
            QVERIFY2(Theme::contrast(c.onAccent, c.accent) >= 4.5, accent);
        }
    }
    void purpleAndYellow() {
        const auto tokyo = colors("#1a1b26") + "yellow = \"#e0af68\"\nmagenta = \"#ad8ee6\"\n";
        QCOMPARE(Theme::colorsFrom(tokyo).accent, QColor("#ad8ee6"));
        QCOMPARE(Theme::colorsFrom(tokyo).folder, QColor("#e0af68"));
        // Older themes number their colours; some have none; some would be invisible.
        QCOMPARE(Theme::colorsFrom(colors("#1a1b26") + "color5 = \"#ad8ee6\"\n").accent, QColor("#ad8ee6"));
        QCOMPARE(Theme::colorsFrom(colors("#1a1b26")).accent, QColor("#7aa2f7"));
        QCOMPARE(Theme::colorsFrom(colors("#1a1b26") + "yellow = \"#201f2a\"\n").folder, QColor("#7aa2f7"));
    }
    void fontScale() {
        QCOMPARE(Theme::fontScaleFrom("[bar]\nbase-size = 40\n[font]\n# x\nbase-size = 15 # big\n"), 1.25);
        QCOMPARE(Theme::fontScaleFrom("[font]\nbase-size = 9999\n"), 1.0);
    }
    void followsEdits() {
        write(current() + "/theme/colors.toml", colors("#010101"));
        Theme theme;
        QCOMPARE(theme.background(), QColor("#010101"));
        write(current() + "/theme/colors.toml", colors("#020202"));
        QTRY_COMPARE(theme.background(), QColor("#020202"));
        write(current() + "/theme/shell.toml", "[font]\nbase-size = 18\n");
        QTRY_COMPARE(theme.fontScale(), 1.5);
    }
    void followsDirectorySwaps() {
        write(current() + "/theme/colors.toml", colors("#010101"));
        Theme theme;
        QSignalSpy changed(&theme, &Theme::changed);
        for (int i = 2; i < 6; ++i) { // the way omarchy-theme-set does it: remove, then rename into place
            const auto color = QByteArray("#0%0%0%").replace('%', QByteArray::number(i));
            write(current() + "/next-theme/colors.toml", colors(color));
            QVERIFY(QDir(current() + "/theme").removeRecursively());
            QTest::qWait(i % 2 ? 150 : 0); // for a while there is no theme at all
            QVERIFY(theme.background() != QColor("#101315"));
            QVERIFY(QDir().rename(current() + "/next-theme", current() + "/theme"));
            QTRY_COMPARE(theme.background(), QColor(QString::fromLatin1(color)));
        }
        QCOMPARE(changed.size(), 4);
    }
    void followsSymlinkSwaps() {
        const auto themes = QDir::homePath() + "/.local/state/omarchy/themes";
        write(themes + "/a/colors.toml", colors("#0a0a0a"));
        write(themes + "/b/colors.toml", colors("#0b0b0b"));
        QDir().mkpath(current());
        QVERIFY(QFile::link(themes + "/a", current() + "/theme"));
        Theme theme;
        QCOMPARE(theme.background(), QColor("#0a0a0a"));
        for (const char *to : {"b", "a", "b"}) {
            QVERIFY(QFile::link(themes + '/' + to, current() + "/new"));
            QCOMPARE(::rename(qPrintable(current() + "/new"), qPrintable(current() + "/theme")), 0);
            QTRY_COMPARE(theme.background(), *to == 'a' ? QColor("#0a0a0a") : QColor("#0b0b0b"));
        }
        write(themes + "/b/colors.toml", colors("#0c0c0c")); // edited behind the link
        QTRY_COMPARE(theme.background(), QColor("#0c0c0c"));
    }
    void themeAppearsLater() {
        Theme theme;
        write(current() + "/theme/colors.toml", colors("#030303"));
        QTRY_COMPARE(theme.background(), QColor("#030303"));
    }
};
int runThemeTests(int c, char **v) { TestTheme t; return QTest::qExec(&t, c, v); }
#include "test_theme.moc"
