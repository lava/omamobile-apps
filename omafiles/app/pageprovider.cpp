// SPDX-License-Identifier: MIT
#include "pageprovider.h"
#include "preview.h"
#include "thumbprovider.h"
#include <QUrlQuery>

QQuickImageResponse *PageProvider::requestImageResponse(const QString &id, const QSize &requested) {
    const int number = QUrlQuery(id.mid(id.indexOf('?') + 1)).queryItemValue(QStringLiteral("n")).toInt();
    return start([path = ThumbProvider::pathOf(id), number, width = requested.width()](const auto &cancelled) {
        return Preview::page(path, number, width, cancelled);
    });
}
