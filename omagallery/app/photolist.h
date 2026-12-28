// SPDX-License-Identifier: MIT
#pragma once
#include "shot.h"
#include <QAbstractListModel>
#include <QHash>

class PhotoList;

// The same photos as rows of a page: headings, and rows of up to `columns`
// tiles. All heights are known, so any place in it can be found at once.
class Timeline : public QAbstractListModel {
    Q_OBJECT
    Q_PROPERTY(int columns READ columns NOTIFY shapeChanged)
    Q_PROPERTY(bool months READ months NOTIFY shapeChanged)
public:
    enum Role { Heading = Qt::UserRole + 1, First, Size };
    explicit Timeline(PhotoList *photos);
    int rowCount(const QModelIndex &parent = {}) const override { return parent.isValid() ? 0 : int(m_rows.size()); }
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;
    int columns() const { return m_columns; }
    bool months() const { return m_months; }

    Q_INVOKABLE void setShape(int columns, qreal tile, qreal heading);
    Q_INVOKABLE void setMonths(bool on);
    Q_INVOKABLE int rowOf(int photo) const;     // the row a photo is in, or -1
    Q_INVOKABLE QString idOf(int row) const;    // its first photo
    Q_INVOKABLE qreal yOf(int row) const;       // where a row begins
    Q_INVOKABLE int rowAt(qreal y) const;       // the row at that height
    Q_INVOKABLE qreal height() const { return yOf(int(m_rows.size())); }
    Q_INVOKABLE QString monthAt(int row) const; // for the fast scroll handle
    void refresh();
    void newDay(); // "Today" is another one now
signals:
    void shapeChanged();
    void aboutToChange(); // to remember what is on the screen: idOf() is still the old one,
    void changed();       // and to put it back there

private:
    struct Row { int first = 0, count = 0, headings = 0; qint64 day = 0; }; // count 0: a heading
    QList<Row> build() const;
    QString heading(qint64 day) const;
    PhotoList *m_photos;
    QList<Row> m_rows;
    Shots m_shots; // what m_rows was built from
    int m_columns = 3;
    qreal m_tile = 120, m_heading = 56;
    bool m_months = false;
};

// Photos, newest first: all of them, an album, or a file that was opened.
class PhotoList : public QAbstractListModel {
    Q_OBJECT
    Q_PROPERTY(int count READ count NOTIFY changed)
    Q_PROPERTY(int revision READ revision NOTIFY changed)
    Q_PROPERTY(Timeline *rows READ rows CONSTANT)
public:
    enum Role { Id = Qt::UserRole + 1, Name, Video, Version };
    explicit PhotoList(QObject *parent = nullptr);
    int rowCount(const QModelIndex &parent = {}) const override { return parent.isValid() ? 0 : count(); }
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;
    int count() const { return int(m_shots.size()); }
    int revision() const { return m_revision; } // for bindings on at()
    Timeline *rows() { return &m_rows; }
    const Timeline &rowsConst() const { return m_rows; }
    const Shots &shots() const { return m_shots; }
    const Shot *find(const QString &id) const { const int i = indexOf(id); return i < 0 ? nullptr : m_shots[i].get(); }

    Q_INVOKABLE int indexOf(const QString &id) const;
    Q_INVOKABLE QString idAt(int index) const { return index >= 0 && index < count() ? m_shots[index]->id : QString(); }
    // {id, name, version, video}, or empty
    Q_INVOKABLE QVariantMap at(int index) const;
    // Takes over the new state with as few row changes as possible.
    void set(const Shots &next);
signals:
    void changed();

private:
    Shots m_shots;
    mutable QHash<QString, int> m_index;
    mutable bool m_indexed = false;
    int m_revision = 0;
    Timeline m_rows;
};

// The chosen photos of the list on screen.
class Selection : public QObject {
    Q_OBJECT
    Q_PROPERTY(int count READ count NOTIFY changed)
    Q_PROPERTY(bool active READ active NOTIFY changed)
    Q_PROPERTY(int revision READ revision NOTIFY changed)
    Q_PROPERTY(QStringList ids READ ids NOTIFY changed)
public:
    using QObject::QObject;
    int count() const { return int(m_ids.size()); }
    bool active() const { return !m_ids.isEmpty(); }
    int revision() const { return m_revision; }
    QStringList ids() const; // in the order of the list
    Q_INVOKABLE bool has(const QString &id) const { return m_ids.contains(id); }
    Q_INVOKABLE void toggle(const QString &id);
    // A finger that stays down after a long press on photo `from` and now is
    // on `to`: what was chosen before, and everything between the two.
    Q_INVOKABLE void beginDrag(int from);
    Q_INVOKABLE void dragTo(int to);
    Q_INVOKABLE void clear();
    Q_INVOKABLE void selectAll();
    Q_INVOKABLE void setList(PhotoList *list); // begins anew
signals:
    void changed();

private:
    void set(QSet<QString> ids);
    void prune();
    PhotoList *m_list = nullptr;
    QSet<QString> m_ids, m_before;
    QString m_from;
    int m_revision = 0;
};
