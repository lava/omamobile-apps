// SPDX-License-Identifier: MIT
#include "filesmodel.h"
#include "format.h"
#include "selection.h"
#include <QSet>
#include <algorithm>

namespace {
QString joined(const QString &a, const QString &b) {
    return a.isEmpty() ? b : b.isEmpty() ? a : a + QStringLiteral(" \u00b7 ") + b;
}
QString sizeText(const Entry &e) {
    if (e.isDir) return e.items < 0 ? QString() : e.items == 0 ? QStringLiteral("Empty") : Format::items(e.items);
    return e.broken ? QString() : Format::size(e.size);
}
QString detail(const Entry &e) {
    if (e.broken) return QStringLiteral("Broken link");
    if (e.deleted > 0 || !e.origin.isEmpty())
        return joined(e.origin.isEmpty() ? QString() : QStringLiteral("From ") + e.origin,
                      e.deleted > 0 ? QStringLiteral("deleted ") + Format::date(e.deleted) : QString());
    return joined(sizeText(e), Format::date(e.modified));
}
// Positions of a longest increasing subsequence: the rows that can stay put.
std::vector<bool> longestIncreasing(const std::vector<int> &values) {
    std::vector<int> tails, previous(values.size(), -1);
    for (int i = 0; i < int(values.size()); ++i) {
        const auto at = std::lower_bound(tails.begin(), tails.end(), values[i],
                                         [&](int row, int value) { return values[row] < value; });
        if (at != tails.begin()) previous[i] = *(at - 1);
        if (at == tails.end()) tails.push_back(i);
        else *at = i;
    }
    std::vector<bool> stays(values.size());
    for (int i = tails.empty() ? -1 : tails.back(); i >= 0; i = previous[i]) stays[i] = true;
    return stays;
}
// Beyond this many single moves (a changed sort order), rows are taken out
// and put back in runs instead.
constexpr size_t maxMoves = 64;
}

QHash<int, QByteArray> FilesModel::roleNames() const {
    return {{FileId, "fileId"}, {Name, "name"}, {IsDir, "isDir"}, {IsLink, "isLink"}, {Broken, "broken"},
            {SizeText, "sizeText"}, {DateText, "dateText"}, {Detail, "detail"}, {Kind, "kind"},
            {IconSource, "iconSource"}, {ThumbSource, "thumbSource"}, {Hidden, "hidden"}, {Where, "where"},
            {Selected, "selected"}};
}

QVariant FilesModel::data(const QModelIndex &index, int role) const {
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid)) return {};
    const Entry &e = *m_rows[size_t(index.row())];
    switch (role) {
    case FileId: return e.id;
    case Qt::DisplayRole:
    case Name: return e.name;
    case IsDir: return e.isDir;
    case IsLink: return e.isLink;
    case Broken: return e.broken;
    case SizeText: return sizeText(e);
    case DateText: return Format::date(e.modified);
    case Detail: return detail(e);
    case Kind: return e.kind;
    case IconSource:
        return QStringLiteral("image://icon/%1?color=%2").arg(e.kind.isEmpty() ? QStringLiteral("other") : e.kind,
                                                              e.isDir ? m_folderColor : m_fileColor);
    case ThumbSource:
        // The time and size make a changed file a new picture for QML's cache.
        if (e.kind != QLatin1String("image") || e.broken || !e.id.startsWith('/')) return QString();
        return QStringLiteral("image://thumb/%1?v=%2-%3").arg(e.id).arg(e.modified).arg(e.size);
    case Hidden: return e.hidden;
    case Where: return e.where;
    case Selected: return m_selection && m_selection->contains(e.id);
    }
    return {};
}

QStringList FilesModel::ids(const QVariantList &rows) const {
    QStringList out;
    for (const auto &value : rows) {
        bool ok = false;
        const int row = value.toInt(&ok);
        if (ok && row >= 0 && row < count()) out.append(m_rows[size_t(row)]->id);
    }
    return out;
}

int FilesModel::rowOf(const QString &id) const {
    if (!m_indexed) {
        m_index.clear();
        m_index.reserve(count());
        for (int i = 0; i < count(); ++i) m_index.insert(m_rows[size_t(i)]->id, i);
        m_indexed = true;
    }
    return m_index.value(id, -1);
}
const Entry *FilesModel::find(const QString &id) const {
    const int row = rowOf(id);
    return row < 0 ? nullptr : m_rows[size_t(row)].get();
}

void FilesModel::reset(Entries rows) {
    const bool changed = rows.size() != m_rows.size();
    beginResetModel();
    m_rows = std::move(rows);
    touched();
    endResetModel();
    if (changed) emit countChanged();
}

void FilesModel::append(const Entries &rows) {
    if (rows.empty()) return;
    beginInsertRows({}, count(), count() + int(rows.size()) - 1);
    m_rows.insert(m_rows.end(), rows.begin(), rows.end());
    touched();
    endInsertRows();
    emit countChanged();
}

void FilesModel::removeWhere(const std::function<bool(const EntryPtr &)> &gone) {
    for (int last = count() - 1; last >= 0; --last) {
        if (!gone(m_rows[size_t(last)])) continue;
        int first = last;
        while (first > 0 && gone(m_rows[size_t(first - 1)])) --first;
        beginRemoveRows({}, first, last);
        m_rows.erase(m_rows.begin() + first, m_rows.begin() + last + 1);
        touched();
        endRemoveRows();
        last = first;
    }
}

void FilesModel::update(Entries next) {
    const int before = count();
    QHash<QString, int> target;
    target.reserve(qsizetype(next.size()));
    {
        Entries unique; // an id names one row
        unique.reserve(next.size());
        for (auto &entry : next) {
            if (target.contains(entry->id)) continue;
            target.insert(entry->id, int(unique.size()));
            unique.push_back(std::move(entry));
        }
        next = std::move(unique);
    }

    removeWhere([&](const EntryPtr &e) { return !target.contains(e->id); });

    // Rows that are in the wrong order among themselves.
    std::vector<int> order;
    order.reserve(m_rows.size());
    for (const auto &e : m_rows) order.push_back(target.value(e->id));
    const auto stays = longestIncreasing(order);
    std::vector<std::pair<int, EntryPtr>> movers; // by where they go
    for (size_t i = 0; i < m_rows.size(); ++i)
        if (!stays[i]) movers.emplace_back(order[i], m_rows[i]);
    if (movers.size() > maxMoves) {
        QSet<const Entry *> out;
        for (const auto &[to, entry] : movers) out.insert(entry.get());
        removeWhere([&](const EntryPtr &e) { return out.contains(e.get()); });
    } else {
        std::sort(movers.begin(), movers.end(), [](const auto &a, const auto &b) { return a.first < b.first; });
        QSet<const Entry *> waiting;
        for (const auto &[to, entry] : movers) waiting.insert(entry.get());
        for (const auto &[to, entry] : movers) {
            const int from = int(std::find(m_rows.begin(), m_rows.end(), entry) - m_rows.begin());
            // Behind the last settled row that belongs in front of it.
            int dest = 0;
            for (int i = 0; i < count(); ++i) {
                const auto &row = m_rows[size_t(i)];
                if (!waiting.contains(row.get()) && target.value(row->id) < to) dest = i + 1;
            }
            waiting.remove(entry.get());
            if (dest == from || dest == from + 1) continue;
            beginMoveRows({}, from, from, {}, dest);
            const auto at = m_rows.begin();
            if (dest > from) std::rotate(at + from, at + from + 1, at + dest);
            else std::rotate(at + dest, at + from, at + from + 1);
            touched();
            endMoveRows();
        }
    }

    // What is missing now goes in, in runs.
    QSet<QString> present;
    present.reserve(count());
    for (const auto &e : m_rows) present.insert(e->id);
    for (int i = 0; i < int(next.size()); ++i) {
        if (present.contains(next[size_t(i)]->id)) continue;
        int end = i + 1;
        while (end < int(next.size()) && !present.contains(next[size_t(end)]->id)) ++end;
        beginInsertRows({}, i, end - 1);
        m_rows.insert(m_rows.begin() + i, next.begin() + i, next.begin() + end);
        touched();
        endInsertRows();
        i = end - 1;
    }

    // Same rows in the same order; take over what changed in them.
    Q_ASSERT(m_rows.size() == next.size());
    for (int i = 0; i < count(); ++i) {
        if (*m_rows[size_t(i)] == *next[size_t(i)]) continue;
        int end = i;
        while (end < count() && !(*m_rows[size_t(end)] == *next[size_t(end)])) {
            m_rows[size_t(end)] = next[size_t(end)];
            ++end;
        }
        emit dataChanged(index(i), index(end - 1));
        i = end - 1;
    }
    if (count() != before) emit countChanged();
}

void FilesModel::selectionChanged(const QString &id) {
    if (m_rows.empty()) return;
    const int row = id.isEmpty() ? -1 : rowOf(id);
    if (row < 0 && !id.isEmpty()) return;
    emit dataChanged(index(row < 0 ? 0 : row), index(row < 0 ? count() - 1 : row), {Selected});
}

void FilesModel::setIconColors(const QColor &folder, const QColor &file) {
    if (folder.name() == m_folderColor && file.name() == m_fileColor) return;
    m_folderColor = folder.name();
    m_fileColor = file.name();
    if (!m_rows.empty()) emit dataChanged(index(0), index(count() - 1), {IconSource});
}
