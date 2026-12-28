// SPDX-License-Identifier: MIT
#include "shot.h"
#include <QByteArray>

Library Library::fromJson(const QJsonObject &event) {
    Library out;
    out.complete = event["complete"].toBool();
    out.waiting = event["waiting"].toInt();
    out.roots = event["roots"].toInt();
    const auto folders = event["folders"].toArray();
    for (const auto &value : folders) {
        const auto folder = value.toObject();
        out.folders.append({folder["id"].toString(), folder["label"].toString(), folder["where"].toString()});
    }
    const auto items = event["items"].toArray();
    out.shots.reserve(items.size());
    for (const auto &value : items) {
        const auto item = value.toArray();
        const auto folder = item[0].toInteger(-1);
        const auto name = item[1].toString();
        if (folder < 0 || folder >= out.folders.size() || name.isEmpty()) continue;
        auto shot = std::make_shared<Shot>();
        shot->folder = out.folders[folder].id;
        shot->id = shot->folder + (shot->folder.endsWith('/') ? "" : "/") + name;
        shot->name = QString::fromUtf8(QByteArray::fromPercentEncoding(name.toLatin1())); // to show, never a path
        shot->taken = item[2].toInteger();
        shot->modified = item[3].toInteger();
        shot->size = item[4].toInteger();
        shot->video = item[5].toInt() != 0;
        shot->dated = item[6].toInt() != 0;
        out.shots.append(std::move(shot));
    }
    return out;
}
