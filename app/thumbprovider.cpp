// SPDX-License-Identifier: MIT
#include "thumbprovider.h"
#include "format.h"
#include "preview.h"
#include <QFile>
#include <QImageReader>
#include <QRunnable>
#include <QUrlQuery>
#include <functional>
#include <fcntl.h>
#include <memory>
#include <sys/stat.h>
#include <unistd.h>

namespace {
constexpr qint64 maxFileBytes = 64ll << 20;
constexpr qint64 maxPixels = 24'000'000;        // decoded whole
constexpr qint64 maxScalablePixels = 220'000'000; // formats that decode at reduced size
constexpr int defaultSide = 256, pictureSide = 2400;
std::atomic_int g_decoded = 0;

class Response : public QQuickImageResponse {
public:
    std::shared_ptr<std::atomic_bool> cancelled = std::make_shared<std::atomic_bool>(false);
    QImage image;
    ~Response() override { *cancelled = true; }
    void cancel() override { *cancelled = true; }
    QQuickTextureFactory *textureFactory() const override {
        return QQuickTextureFactory::textureFactoryForImage(image);
    }
    QString errorString() const override {
        return image.isNull() ? QStringLiteral("No thumbnail") : QString();
    }
};

// Reports through a queued signal, so the response may be gone by then.
class Task : public QObject, public QRunnable {
    Q_OBJECT
public:
    using Work = std::function<QImage(const std::atomic_bool &)>;
    Task(Work work, std::shared_ptr<std::atomic_bool> cancelled) : m_work(std::move(work)), m_cancelled(std::move(cancelled)) {}
    void run() override { emit done(*m_cancelled ? QImage() : m_work(*m_cancelled)); }
signals:
    void done(const QImage &image);
private:
    Work m_work;
    std::shared_ptr<std::atomic_bool> m_cancelled;
};
}

ThumbProvider::ThumbProvider(What what) : m_what(what) {
    m_pool.setMaxThreadCount(2);
    m_pool.setThreadPriority(QThread::LowPriority);
}
ThumbProvider::~ThumbProvider() {
    m_pool.clear();
    m_pool.waitForDone();
}

int ThumbProvider::decoded() { return g_decoded; }

QByteArray ThumbProvider::pathOf(const QString &id) {
    // QML hands us the URL half decoded; a literal '%' or '?' is still encoded.
    const auto query = id.indexOf('?');
    return PathId::toPath(query < 0 ? id : id.left(query));
}

QQuickImageResponse *ThumbProvider::requestImageResponse(const QString &id, const QSize &requested) {
    auto *response = new Response;
    Task::Work work;
    if (m_what == Page) {
        const int number = QUrlQuery(id.mid(id.indexOf('?') + 1)).queryItemValue(QStringLiteral("n")).toInt();
        work = [path = pathOf(id), number, width = requested.width()](const auto &cancelled) { return Preview::page(path, number, width, cancelled); };
    } else {
        work = [path = pathOf(id), requested, side = m_what == Thumb ? 640 : pictureSide](const auto &cancelled) { return load(path, requested, cancelled, side); };
    }
    auto *task = new Task(std::move(work), response->cancelled);
    QObject::connect(task, &Task::done, response, [response](const QImage &image) {
        response->image = image;
        emit response->finished();
    }, Qt::QueuedConnection);
    // The newest request is the one on screen: it goes first.
    m_pool.start(task, ++m_newest);
    return response;
}

QImage ThumbProvider::load(const QByteArray &path, const QSize &requested, const std::atomic_bool &cancelled, int maxSide) {
    if (!path.startsWith('/') || path.contains('\0')) return {};
    // O_NONBLOCK: a pipe or device with a picture's name must not hang us.
    const int fd = ::open(path.constData(), O_RDONLY | O_CLOEXEC | O_NONBLOCK | O_NOCTTY);
    if (fd < 0) return {};
    QFile file;
    struct stat info;
    if (::fstat(fd, &info) != 0 || !S_ISREG(info.st_mode) || info.st_size <= 0 || info.st_size > maxFileBytes
        || !file.open(fd, QIODevice::ReadOnly, QFileDevice::AutoCloseHandle)) {
        ::close(fd);
        return {};
    }
    ++g_decoded;
    QImageReader reader(&file);
    reader.setDecideFormatFromContent(true);
    reader.setAutoTransform(true); // EXIF orientation
    // Not everything Qt has a plugin for: an SVG or PDF is a program, not a picture.
    static const QList<QByteArray> pictures{"jpeg", "jpg", "png", "webp", "gif", "bmp", "tiff",
                                            "avif", "heif", "heic", "jxl"};
    const auto format = reader.format();
    const QSize full = reader.size();
    if (!pictures.contains(format) || full.isEmpty()) return {};
    const qint64 pixels = qint64(full.width()) * full.height();
    if (pixels > (format == "jpeg" || format == "jpg" ? maxScalablePixels : maxPixels)) return {};

    // Big enough to fill the box when cropped, without a long strip running away.
    int w = qMin(requested.width(), maxSide), h = qMin(requested.height(), maxSide);
    if (w <= 0 && h <= 0) w = h = defaultSide;
    if (w <= 0) w = h;
    if (h <= 0) h = w;
    const int box = qMax(w, h);
    QSize scaled = full.scaled(box, box, Qt::KeepAspectRatioByExpanding);
    if (qMax(scaled.width(), scaled.height()) > 3 * box) scaled = full.scaled(3 * box, 3 * box, Qt::KeepAspectRatio);
    if (scaled.width() < full.width() || scaled.height() < full.height())
        reader.setScaledSize(scaled.expandedTo(QSize(1, 1)));
    if (cancelled) return {};
    return reader.read();
}
#include "thumbprovider.moc"
