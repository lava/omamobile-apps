// SPDX-License-Identifier: MIT
#pragma once
#include <QImage>
#include <QVariantMap>
#include <atomic>

// What the preview screen shows of a text file or a PDF. All of it blocks and
// belongs on a worker thread. PDFs are read by poppler's own programs, so a
// damaged or hostile file takes one of those down and not the app.
namespace Preview {
constexpr qint64 textLimit = 256 * 1024;

// {lines, cut} for "text", {pages, ratio} for "pdf" (height by width of the
// first page), or {error}.
QVariantMap read(const QByteArray &path, const QString &form);
// One page, `width` pixels wide. Null when it cannot be drawn.
QImage page(const QByteArray &path, int number, int width, const std::atomic_bool &cancelled);
}
