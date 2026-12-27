// SPDX-License-Identifier: MIT
#pragma once
#include <QQuickAsyncImageProvider>
#include <QThreadPool>
#include <atomic>

// image://thumb/<id>[?v=anything] : a small version of an image file. Two
// threads at most; a request nobody waits for any more is not decoded.
class ThumbProvider : public QQuickAsyncImageProvider {
public:
    ThumbProvider();
    ~ThumbProvider() override;
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requested) override;

    static QByteArray pathOf(const QString &id);
    // Null when the file is not an ordinary image of a sane size.
    static QImage load(const QByteArray &path, const QSize &requested, const std::atomic_bool &cancelled);
    static int decoded(); // how many files were opened, for the tests
private:
    QThreadPool m_pool;
    std::atomic_int m_newest = 0;
};
