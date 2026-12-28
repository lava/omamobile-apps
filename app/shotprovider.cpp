// SPDX-License-Identifier: MIT
#include "shotprovider.h"
#include "thumbprovider.h"
#include <QCryptographicHash>
#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QFileInfo>
#include <QRegularExpression>
#include <QSaveFile>
#include <QStandardPaths>
#include <algorithm>
#include <vector>

QString ShotProvider::defaultFolder() {
    return QStandardPaths::writableLocation(QStandardPaths::GenericCacheLocation) + QStringLiteral("/omagallery/thumbs");
}

QString ShotProvider::fileFor(const QString &folder, const QString &id) {
    const auto key = QString::fromLatin1(QCryptographicHash::hash(id.toUtf8(), QCryptographicHash::Sha1).toHex());
    return folder + '/' + key.left(2) + '/' + key;
}

QImage ShotProvider::thumbnail(const QString &folder, const QString &id, const std::atomic_bool &cancelled) {
    const auto file = fileFor(folder, id);
    if (auto kept = ThumbProvider::load(QFile::encodeName(file), {side, side}, cancelled); !kept.isNull()) return kept;
    if (cancelled) return {};
    auto image = ThumbProvider::load(ThumbProvider::pathOf(id), {side, side}, cancelled);
    if (image.isNull()) return {};
    const int least = std::min(image.width(), image.height());
    image = image.copy((image.width() - least) / 2, (image.height() - least) / 2, least, least);
    if (least > side) image = image.scaled(side, side, Qt::IgnoreAspectRatio, Qt::SmoothTransformation);
    // Without a cache it only takes longer the next time.
    if (QDir().mkpath(QFileInfo(file).path())) {
        QSaveFile out(file);
        if (out.open(QIODevice::WriteOnly) && image.save(&out, image.hasAlphaChannel() ? "PNG" : "JPG", image.hasAlphaChannel() ? -1 : 80))
            out.commit();
    }
    return image;
}

QQuickImageResponse *ShotProvider::requestImageResponse(const QString &id, const QSize &) {
    return start([folder = m_folder, id](const auto &cancelled) { return thumbnail(folder, id, cancelled); });
}

void ShotProvider::trim(const QString &folder, qint64 most) {
    static const QRegularExpression ours(QStringLiteral("^[0-9a-f]{40}$"));
    struct Kept { qint64 when, size; QString path; };
    std::vector<Kept> all;
    qint64 total = 0;
    QDirIterator it(folder, QDir::Files | QDir::NoSymLinks, QDirIterator::Subdirectories);
    while (it.hasNext()) {
        const auto info = it.nextFileInfo();
        if (!ours.match(info.fileName()).hasMatch()) continue;
        all.push_back({info.lastModified().toSecsSinceEpoch(), info.size(), info.filePath()});
        total += info.size();
    }
    if (total <= most) return;
    std::sort(all.begin(), all.end(), [](const Kept &a, const Kept &b) { return a.when < b.when; });
    for (const auto &file : all) {
        if (total <= most * 3 / 4) return; // not again at the very next start
        if (QFile::remove(file.path)) total -= file.size;
    }
}
