// SPDX-License-Identifier: MIT
#pragma once
#include "entry.h"
#include <QAbstractListModel>
#include <QColor>
#include <QHash>
#include <QStringList>
#include <functional>

class Selection;

class FilesModel : public QAbstractListModel {
    Q_OBJECT
    Q_PROPERTY(int count READ count NOTIFY countChanged)
public:
    enum Role {
        FileId = Qt::UserRole + 1, Name, IsDir, IsLink, Broken, SizeText, DateText,
        Detail, Kind, IconSource, ThumbSource, Hidden, Where, Selected
    };
    explicit FilesModel(QObject *parent = nullptr) : QAbstractListModel(parent) {}

    int rowCount(const QModelIndex &parent = {}) const override { return parent.isValid() ? 0 : count(); }
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    int count() const { return int(m_rows.size()); }
    Q_INVOKABLE QStringList ids(const QVariantList &rows) const;

    const Entries &entries() const { return m_rows; }
    int rowOf(const QString &id) const; // -1 when absent
    const Entry *find(const QString &id) const;

    void reset(Entries rows);         // another folder
    void append(const Entries &rows); // another batch of the same listing
    void update(Entries rows);        // the same folder again: only row changes

    void setSelection(const Selection *selection) { m_selection = selection; }
    void selectionChanged(const QString &id = {}); // empty: any row
    void setIconColors(const QColor &folder, const QColor &file);
signals:
    void countChanged();
private:
    void removeWhere(const std::function<bool(const EntryPtr &)> &gone);
    void touched() { m_indexed = false; }
    Entries m_rows;
    mutable QHash<QString, int> m_index; // id -> row, rebuilt when asked for
    mutable bool m_indexed = false;
    const Selection *m_selection = nullptr;
    QString m_folderColor = QStringLiteral("#7aa2f7"), m_fileColor = QStringLiteral("#a9b1d6");
};
