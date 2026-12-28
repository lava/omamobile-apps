// SPDX-License-Identifier: MIT
#pragma once
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <memory>

// One photo or video as the core described it. Immutable once made, so it can
// be built on a worker thread and shared.
struct Shot {
    QString id, folder, name;
    qint64 taken = 0;    // wall clock seconds (docs/CONTRACT.md)
    qint64 modified = 0; // unix seconds
    qint64 size = 0;
    bool video = false;
    bool dated = false;  // `taken` is from the picture itself
    bool operator==(const Shot &) const = default;
    // The time and size make a changed file a new picture for every cache.
    QString version() const { return QString::number(modified) + '-' + QString::number(size); }
};
using ShotPtr = std::shared_ptr<const Shot>;
using Shots = QList<ShotPtr>;

struct Folder {
    QString id, label, where;
    bool operator==(const Folder &) const = default;
};

struct Library {
    Shots shots; // newest first
    QList<Folder> folders;
    int roots = 0;
    int waiting = 0;       // files whose date is not read yet
    bool complete = false; // the folders have been looked at to the end

    static Library fromJson(const QJsonObject &event);
};
