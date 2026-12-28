// SPDX-License-Identifier: MIT
#pragma once
#include <QQuickAsyncImageProvider>
#include <QThreadPool>
#include <atomic>

// image://thumb/<id>[?v=anything]   a small version of an image file
// image://picture/<id>[?v=anything] the same, large enough for a whole screen
// image://page/<id>?n=3             a page of a PDF
// Two threads at most; a request nobody waits for any more is not decoded.
class ThumbProvider : public QQuickAsyncImageProvider {
public:
    enum What { Thumb, Picture, Page };
    explicit ThumbProvider(What what = Thumb);
    ~ThumbProvider() override;
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requested) override;

    static QByteArray pathOf(const QString &id);
    // Null when the file is not an ordinary image of a sane size.
    static QImage load(const QByteArray &path, const QSize &requested, const std::atomic_bool &cancelled, int maxSide = 640);
    static int decoded(); // how many files were opened, for the tests
private:
    What m_what;
    QThreadPool m_pool;
    std::atomic_int m_newest = 0;
};
