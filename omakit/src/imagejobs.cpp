// SPDX-License-Identifier: MIT
#include "imagejobs.h"
#include <QRunnable>
#include <memory>

namespace {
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

ImageJobs::ImageJobs() {
    m_pool.setMaxThreadCount(2);
    m_pool.setThreadPriority(QThread::LowPriority);
}
ImageJobs::~ImageJobs() {
    m_pool.clear();
    m_pool.waitForDone();
}

QQuickImageResponse *ImageJobs::start(Work work) {
    auto *response = new Response;
    auto *task = new Task(std::move(work), response->cancelled);
    QObject::connect(task, &Task::done, response, [response](const QImage &image) {
        response->image = image;
        emit response->finished();
    }, Qt::QueuedConnection);
    // The newest request is the one on screen: it goes first.
    m_pool.start(task, ++m_newest);
    return response;
}
#include "imagejobs.moc"
