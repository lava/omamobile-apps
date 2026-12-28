// SPDX-License-Identifier: MIT
#pragma once
#include <QJsonObject>
#include <QString>
#include <memory>
#include <vector>

// One file or folder as the core described it. Immutable once made, so it can
// be built on a worker thread and shared.
struct Entry {
    QString id, name, kind, mime, where, origin;
    qint64 size = 0, modified = 0, deleted = 0;
    int items = -1; // visible children of a folder, -1 when unknown
    bool isDir = false, isLink = false, broken = false, hidden = false, writable = true;
    bool operator==(const Entry &) const = default;
};
using EntryPtr = std::shared_ptr<const Entry>;
using Entries = std::vector<EntryPtr>;

inline EntryPtr entryFromJson(const QJsonObject &o) {
    auto e = std::make_shared<Entry>();
    e->id = o["id"].toString();
    e->name = o["name"].toString();
    e->kind = o["kind"].toString();
    e->mime = o["mime"].toString();
    e->where = o["where"].toString();
    e->origin = o["origin"].toString();
    e->size = o["size"].toInteger();
    e->modified = o["modified"].toInteger();
    e->deleted = o["deleted"].toInteger();
    e->items = o["items"].toInt(-1);
    e->isDir = o["is_dir"].toBool();
    e->isLink = o["is_link"].toBool();
    e->broken = o["broken"].toBool();
    e->hidden = o["hidden"].toBool();
    e->writable = o["writable"].toBool(true);
    return e;
}
