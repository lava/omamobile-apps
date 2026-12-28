// SPDX-License-Identifier: MIT
#pragma once
#include <QImage>
#include <QQuickAsyncImageProvider>
#include <QThreadPool>
#include <atomic>
#include <functional>

// The base of image providers that work in the background. Two threads at
// most; a request nobody waits for any more is not begun.
class ImageJobs : public QQuickAsyncImageProvider {
public:
    ImageJobs();
    ~ImageJobs() override;
protected:
    // Runs on a worker thread and may look at the flag to give up early.
    using Work = std::function<QImage(const std::atomic_bool &cancelled)>;
    // For requestImageResponse to return. A null image is an error.
    QQuickImageResponse *start(Work work);
private:
    QThreadPool m_pool;
    std::atomic_int m_newest = 0;
};
