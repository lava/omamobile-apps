// SPDX-License-Identifier: MIT
#pragma once
#include "imagejobs.h"

// image://thumb/<id>[?v=anything]   a small version of an image file
// image://picture/<id>[?v=anything] the same, large enough for a whole screen
// An id is a path as PathId (format.h) writes it.
class ThumbProvider : public ImageJobs {
public:
    enum What { Thumb, Picture };
    explicit ThumbProvider(What what = Thumb) : m_what(what) {}
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requested) override;

    static QByteArray pathOf(const QString &id);
    // Null when the file is not an ordinary image of a sane size.
    static QImage load(const QByteArray &path, const QSize &requested, const std::atomic_bool &cancelled, int maxSide = 640);
    static int decoded(); // how many files were opened, for the tests
private:
    What m_what;
};
