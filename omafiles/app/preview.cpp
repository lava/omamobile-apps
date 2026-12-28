// SPDX-License-Identifier: MIT
#include "preview.h"
#include <QElapsedTimer>
#include <QProcess>
#include <QStringDecoder>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

namespace {
struct Descriptor {
    int fd = -1;
    ~Descriptor() { if (fd >= 0) ::close(fd); }
};
// Only ordinary files: a pipe with a document's name must not hang us.
bool openFile(const QByteArray &path, Descriptor &file) {
    if (!path.startsWith('/') || path.contains('\0')) return false;
    file.fd = ::open(path.constData(), O_RDONLY | O_CLOEXEC | O_NONBLOCK | O_NOCTTY);
    struct stat info;
    return file.fd >= 0 && ::fstat(file.fd, &info) == 0 && S_ISREG(info.st_mode);
}

// Runs a poppler program on the open file, which it gets as its standard
// input: so any file name will do.
bool run(const QString &program, const QStringList &arguments, int fd, int limit, const std::atomic_bool &cancelled, QByteArray &out) {
    QProcess process;
    process.setProcessChannelMode(QProcess::SeparateChannels);
    process.setStandardErrorFile(QProcess::nullDevice());
    process.setChildProcessModifier([fd] { ::dup2(fd, STDIN_FILENO); });
    process.start(program, arguments, QIODevice::ReadOnly);
    QElapsedTimer clock;
    clock.start();
    bool ended = !process.waitForStarted(3000);
    if (ended) return false;
    while (!(ended = process.waitForFinished(50)) && process.state() != QProcess::NotRunning)
        if (cancelled || clock.elapsed() > limit) {
            process.kill();
            process.waitForFinished(1000);
            return false;
        }
    out = process.readAllStandardOutput();
    return process.exitStatus() == QProcess::NormalExit && process.exitCode() == 0;
}
const QString input = QStringLiteral("/dev/stdin");

QVariantMap failed(const char *why) { return {{"error", QString::fromUtf8(why)}}; }

QVariantMap readText(int fd) {
    QByteArray raw(Preview::textLimit + 1, Qt::Uninitialized);
    qint64 got = 0;
    while (got < raw.size()) {
        const auto n = ::read(fd, raw.data() + got, size_t(raw.size() - got));
        if (n < 0) return failed("This file cannot be read.");
        if (n == 0) break;
        got += n;
    }
    bool cut = got > Preview::textLimit;
    raw.truncate(qMin(got, Preview::textLimit));
    const auto marked = QStringConverter::encodingForData(raw);
    if (!marked && raw.contains('\0')) return failed("This is not a text file.");
    if (cut && !marked) // not in the middle of a character
        while (!raw.isEmpty() && (uchar(raw.back()) & 0xC0) == 0x80) raw.chop(1);
    if (cut && !marked && !raw.isEmpty() && uchar(raw.back()) >= 0xC0) raw.chop(1);
    // Stateless: a character left unfinished at the end is an error as well.
    QStringDecoder decode(marked.value_or(QStringConverter::Utf8), QStringConverter::Flag::Stateless);
    QString text = decode(raw);
    if (decode.hasError() && !marked) text = QString::fromLatin1(raw);
    text.replace(QLatin1String("\r\n"), QLatin1String("\n"));
    if (text.endsWith('\n')) text.chop(1);
    // One very long line would be laid out whole for every screenful.
    constexpr int longest = 2000;
    QStringList lines;
    for (const auto line : QStringView(text).split('\n')) {
        qsizetype at = 0;
        do {
            auto end = qMin(at + longest, line.size());
            if (end < line.size() && line[end - 1].isHighSurrogate()) --end;
            lines.append(line.mid(at, end - at).toString());
            at = end;
        } while (at < line.size());
    }
    return {{"lines", lines}, {"cut", cut}};
}

QVariantMap readPdf(int fd) {
    static const std::atomic_bool never = false;
    QByteArray out;
    if (!run(QStringLiteral("pdfinfo"), {input}, fd, 8000, never, out))
        return failed("This PDF cannot be shown here. It may be damaged or need a password.");
    int pages = 0;
    double w = 0, h = 0;
    int turned = 0;
    for (const auto &line : out.split('\n')) {
        const auto value = line.mid(line.indexOf(':') + 1).simplified();
        if (line.startsWith("Pages:")) pages = value.toInt();
        else if (line.startsWith("Page size:")) { const auto parts = value.split(' '); w = parts.value(0).toDouble(); h = parts.value(2).toDouble(); }
        else if (line.startsWith("Page rot:")) turned = value.toInt();
    }
    if (pages <= 0) return failed("This PDF has no pages.");
    if (turned % 180) std::swap(w, h);
    return {{"pages", pages}, {"ratio", w > 0 && h > 0 ? qBound(.1, h / w, 10.) : 1.414}};
}
}

QVariantMap Preview::read(const QByteArray &path, const QString &form) {
    Descriptor file;
    if (!openFile(path, file)) return failed("This file cannot be read.");
    return form == QLatin1String("pdf") ? readPdf(file.fd) : readText(file.fd);
}

QImage Preview::page(const QByteArray &path, int number, int width, const std::atomic_bool &cancelled) {
    Descriptor file;
    if (number < 1 || !openFile(path, file)) return {};
    const auto n = QString::number(number);
    QByteArray out;
    if (!run(QStringLiteral("pdftoppm"), {"-f", n, "-l", n, "-singlefile", "-scale-to-x", QString::number(qBound(64, width, 2400)),
                                          "-scale-to-y", "-1", input}, file.fd, 20000, cancelled, out)) return {};
    return QImage::fromData(out, "PPM");
}
