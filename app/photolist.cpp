// SPDX-License-Identifier: MIT
#include "photolist.h"
#include "format.h"
#include <QDate>
#include <QSet>
#include <algorithm>
#include <utility>

namespace {
constexpr qint64 daySeconds = 86400;
qint64 dayOf(const Shot &shot) {
    return shot.taken >= 0 ? shot.taken / daySeconds : -((-shot.taken + daySeconds - 1) / daySeconds);
}
QDate dateOf(qint64 day) { return QDate(1970, 1, 1).addDays(day); }
qint64 monthOf(qint64 day) {
    const auto date = dateOf(day);
    return QDate(1970, 1, 1).daysTo(QDate(date.year(), date.month(), 1));
}
// Beyond this many runs of changed rows the views start over instead.
constexpr int maxRuns = 200;
}

// ---- The photos ------------------------------------------------------------

PhotoList::PhotoList(QObject *parent) : QAbstractListModel(parent), m_rows(this) {}

QHash<int, QByteArray> PhotoList::roleNames() const {
    return {{Id, "fileId"}, {Name, "name"}, {Video, "video"}, {Version, "version"}};
}

QVariant PhotoList::data(const QModelIndex &index, int role) const {
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid)) return {};
    const Shot &shot = *m_shots[index.row()];
    switch (role) {
    case Id: return shot.id;
    case Qt::DisplayRole:
    case Name: return shot.name;
    case Video: return shot.video;
    case Version: return shot.version();
    }
    return {};
}

int PhotoList::indexOf(const QString &id) const {
    if (!m_indexed) {
        m_index.clear();
        m_index.reserve(m_shots.size());
        for (int i = 0; i < count(); ++i) m_index.insert(m_shots[i]->id, i);
        m_indexed = true;
    }
    return m_index.value(id, -1);
}

QVariantMap PhotoList::at(int index) const {
    if (index < 0 || index >= count()) return {};
    const Shot &shot = *m_shots[index];
    return {{"id", shot.id}, {"name", shot.name}, {"version", shot.version()}, {"video", shot.video}};
}

void PhotoList::set(const Shots &next) {
    // Runs of rows to take out and to put in. A photo that changed counts as
    // another one: then what is left is in the right order already.
    QHash<QString, const Shot *> wanted;
    wanted.reserve(next.size());
    for (const auto &shot : next) wanted.insert(shot->id, shot.get());
    const auto stays = [&](const ShotPtr &shot) {
        const auto *other = wanted.value(shot->id);
        return other && *other == *shot;
    };
    QSet<QString> kept;
    Shots left;
    int runs = 0;
    bool out = false;
    for (const auto &shot : std::as_const(m_shots)) {
        const bool stay = stays(shot);
        if (stay) { kept.insert(shot->id); left.append(shot); }
        else if (!out) ++runs;
        out = !stay;
    }
    bool in = false, ordered = true;
    qsizetype at = 0;
    for (const auto &shot : next) {
        const bool known = kept.contains(shot->id);
        if (known) ordered = ordered && left[at++]->id == shot->id;
        else if (!in) ++runs;
        in = !known;
    }
    if (runs == 0 && ordered) return;
    const auto touched = [this] { m_indexed = false; };
    if (!ordered || runs > maxRuns || m_shots.isEmpty()) {
        beginResetModel();
        m_shots = next;
        touched();
        endResetModel();
    } else {
        for (int last = count() - 1; last >= 0; --last) {
            if (kept.contains(m_shots[last]->id)) continue;
            int first = last;
            while (first > 0 && !kept.contains(m_shots[first - 1]->id)) --first;
            beginRemoveRows({}, first, last);
            m_shots.remove(first, last - first + 1);
            touched();
            endRemoveRows();
            last = first;
        }
        for (int i = 0; i < int(next.size()); ++i) {
            if (kept.contains(next[i]->id)) continue;
            int end = i + 1;
            while (end < int(next.size()) && !kept.contains(next[end]->id)) ++end;
            beginInsertRows({}, i, end - 1);
            m_shots.insert(i, end - i, ShotPtr());
            std::copy(next.begin() + i, next.begin() + end, m_shots.begin() + i);
            touched();
            endInsertRows();
            i = end - 1;
        }
    }
    ++m_revision;
    m_rows.refresh();
    emit changed();
}

// ---- The rows --------------------------------------------------------------

Timeline::Timeline(PhotoList *photos) : m_photos(photos) {}

QHash<int, QByteArray> Timeline::roleNames() const {
    return {{Heading, "heading"}, {First, "first"}, {Size, "size"}};
}

QVariant Timeline::data(const QModelIndex &index, int role) const {
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid)) return {};
    const Row &row = m_rows[index.row()];
    switch (role) {
    case Heading: return row.count ? QString() : heading(row.day);
    case First: return row.first;
    case Size: return row.count;
    }
    return {};
}

QString Timeline::heading(qint64 day) const {
    const auto date = dateOf(day), today = QDate::currentDate();
    const bool thisYear = date.year() == today.year();
    if (m_months) return Format::locale().toString(date, thisYear ? "MMMM" : "MMMM yyyy");
    if (date == today) return QStringLiteral("Today");
    if (date == today.addDays(-1)) return QStringLiteral("Yesterday");
    return Format::locale().toString(date, thisYear ? "ddd, d MMMM" : "ddd, d MMMM yyyy");
}

QList<Timeline::Row> Timeline::build() const {
    QList<Row> out;
    int headings = 0;
    qint64 day = 0;
    for (int i = 0; i < int(m_shots.size()); ++i) {
        const qint64 its = m_months ? monthOf(dayOf(*m_shots[i])) : dayOf(*m_shots[i]);
        if (i == 0 || its != day) {
            out.append({i, 0, headings++, its});
            day = its;
        }
        if (out.last().count == 0 || out.last().count == m_columns) out.append({i, 0, headings, day});
        ++out.last().count;
    }
    return out;
}

void Timeline::refresh() {
    const auto before = m_shots;
    m_shots = m_photos->shots();
    const auto next = build();
    // Rows with the same photos stay. In between, everything is new.
    const auto same = [&](const Row &a, const Row &b) {
        if (a.count != b.count || a.day != b.day) return false;
        for (int i = 0; i < a.count; ++i) {
            const auto &x = before[a.first + i], &y = m_shots[b.first + i];
            if (x != y && !(*x == *y)) return false;
        }
        return true;
    };
    const int was = int(m_rows.size()), is = int(next.size()), least = std::min(was, is);
    int head = 0, tail = 0;
    while (head < least && same(m_rows[head], next[head])) ++head;
    while (tail < least - head && same(m_rows[was - 1 - tail], next[is - 1 - tail])) ++tail;
    if (head == was && head == is) {
        m_rows = next;
        return;
    }
    const auto after = std::exchange(m_shots, before);
    emit aboutToChange();
    m_shots = after;
    if (was - tail > head) {
        beginRemoveRows({}, head, was - tail - 1);
        m_rows.remove(head, was - tail - head);
        endRemoveRows();
    }
    const int added = is - tail - head;
    if (added > 0) {
        beginInsertRows({}, head, is - tail - 1);
        m_rows = next;
        endInsertRows();
    }
    m_rows = next;
    if (tail > 0) emit dataChanged(index(is - tail), index(is - 1), {First});
    emit changed();
}

void Timeline::setShape(int columns, qreal tile, qreal heading) {
    columns = std::max(1, columns);
    if (columns == m_columns && tile == m_tile && heading == m_heading) return;
    const bool other = columns != m_columns;
    m_columns = columns;
    m_tile = tile;
    m_heading = heading;
    emit shapeChanged();
    if (other) refresh();
}

void Timeline::setMonths(bool on) {
    if (on == m_months) return;
    m_months = on;
    emit shapeChanged();
    // The same day number can head a day and a month, under different names.
    emit aboutToChange();
    beginResetModel();
    m_rows = build();
    endResetModel();
    emit changed();
}

void Timeline::newDay() {
    if (!m_rows.isEmpty()) emit dataChanged(index(0), index(int(m_rows.size()) - 1), {Heading});
}

int Timeline::rowOf(int photo) const {
    if (photo < 0 || photo >= m_shots.size()) return -1;
    // The last row that begins at or before it; a heading begins with its first photo.
    const auto it = std::upper_bound(m_rows.begin(), m_rows.end(), photo, [](int p, const Row &row) { return p < row.first; });
    return int(it - m_rows.begin()) - 1;
}

QString Timeline::idOf(int row) const {
    return row >= 0 && row < m_rows.size() ? m_shots[m_rows[row].first]->id : QString();
}

qreal Timeline::yOf(int row) const {
    if (m_rows.isEmpty() || row <= 0) return 0;
    const bool end = row >= m_rows.size();
    const Row &at = end ? m_rows.last() : m_rows[row];
    const int headings = at.headings, tiles = int(end ? m_rows.size() : row) - headings;
    return headings * m_heading + tiles * m_tile;
}

int Timeline::rowAt(qreal y) const {
    int low = 0, high = int(m_rows.size()) - 1;
    while (low < high) {
        const int middle = (low + high + 1) / 2;
        if (yOf(middle) <= y) low = middle;
        else high = middle - 1;
    }
    return m_rows.isEmpty() ? -1 : low;
}

QString Timeline::monthAt(int row) const {
    if (row < 0 || row >= m_rows.size()) return {};
    return Format::locale().toString(dateOf(m_rows[row].day), "MMMM yyyy");
}

// ---- The selection ---------------------------------------------------------

QStringList Selection::ids() const {
    QStringList out;
    if (!m_list || m_ids.isEmpty()) return out;
    out.reserve(m_ids.size());
    for (const auto &shot : m_list->shots())
        if (m_ids.contains(shot->id)) out.append(shot->id);
    return out;
}

void Selection::set(QSet<QString> ids) {
    if (ids == m_ids) return;
    m_ids = std::move(ids);
    ++m_revision;
    emit changed();
}

void Selection::toggle(const QString &id) {
    auto next = m_ids;
    if (!next.remove(id)) {
        if (!m_list || m_list->indexOf(id) < 0) return;
        next.insert(id);
    }
    set(std::move(next));
}

void Selection::beginDrag(int from) {
    m_before = m_ids;
    m_from = m_list ? m_list->idAt(from) : QString();
    dragTo(from);
}

void Selection::dragTo(int to) {
    // By id: the list may have changed under the finger.
    const int from = m_list ? m_list->indexOf(m_from) : -1;
    if (from < 0 || to < 0 || to >= m_list->count()) return;
    auto next = m_before;
    for (int i = std::min(from, to); i <= std::max(from, to); ++i) next.insert(m_list->idAt(i));
    set(std::move(next));
}

void Selection::clear() { set({}); }

void Selection::selectAll() {
    if (!m_list) return;
    QSet<QString> all;
    all.reserve(m_list->count());
    for (const auto &shot : m_list->shots()) all.insert(shot->id);
    set(std::move(all));
}

void Selection::prune() {
    auto next = m_ids;
    next.removeIf([this](const QString &id) { return m_list->indexOf(id) < 0; });
    set(std::move(next));
}

void Selection::setList(PhotoList *list) {
    if (list == m_list) return;
    if (m_list) m_list->disconnect(this);
    m_list = list;
    clear();
    if (list) connect(list, &PhotoList::changed, this, &Selection::prune);
}
