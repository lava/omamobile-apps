// SPDX-License-Identifier: MIT
#pragma once
#include "imagejobs.h"

// image://shot/<id>?v=<version> : a square thumbnail. It is kept as a small
// file in the cache folder, so that each photo is decoded once only.
class ShotProvider : public ImageJobs {
public:
    static constexpr int side = 320;
    explicit ShotProvider(const QString &folder = defaultFolder()) : m_folder(folder) {}
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requested) override;

    static QString defaultFolder();
    static QString fileFor(const QString &folder, const QString &id); // with its version
    // From the cache, or made and put there. Null for what is not a picture.
    static QImage thumbnail(const QString &folder, const QString &id, const std::atomic_bool &cancelled);
    // Takes away the oldest thumbnails beyond that many bytes.
    static void trim(const QString &folder, qint64 most);
private:
    QString m_folder;
};
