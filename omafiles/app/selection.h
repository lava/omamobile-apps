// SPDX-License-Identifier: MIT
#pragma once
#include <QObject>
#include <QSet>
#include <QStringList>

class FilesModel;

// Which entries of the shown list are selected. Only ids the list holds can be
// selected, so an action never touches something that is not on the screen's list.
class Selection : public QObject {
    Q_OBJECT
    Q_PROPERTY(int count READ count NOTIFY changed)
    Q_PROPERTY(bool active READ active NOTIFY changed)
    Q_PROPERTY(QStringList ids READ ids NOTIFY changed)
public:
    explicit Selection(FilesModel *model, QObject *parent = nullptr);
    int count() const { return int(m_ids.size()); }
    bool active() const { return !m_ids.isEmpty(); }
    QStringList ids() const; // in list order
    bool contains(const QString &id) const { return m_ids.contains(id); }
    Q_INVOKABLE void toggle(const QString &id) { set(id, !contains(id)); }
    Q_INVOKABLE void set(const QString &id, bool on);
    Q_INVOKABLE void clear();
    Q_INVOKABLE void selectAll();
    void prune(); // forget ids the list no longer holds
signals:
    void changed();
private:
    FilesModel *m_model;
    QSet<QString> m_ids;
};
