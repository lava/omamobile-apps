// SPDX-License-Identifier: MIT
#include "selection.h"
#include "filesmodel.h"

Selection::Selection(FilesModel *model, QObject *parent) : QObject(parent), m_model(model) {
    model->setSelection(this);
}
QStringList Selection::ids() const {
    QStringList out;
    if (m_ids.isEmpty()) return out;
    out.reserve(m_ids.size());
    for (const auto &entry : m_model->entries())
        if (m_ids.contains(entry->id)) out.append(entry->id);
    return out;
}
void Selection::set(const QString &id, bool on) {
    if (on == contains(id) || (on && !m_model->find(id))) return;
    if (on) m_ids.insert(id);
    else m_ids.remove(id);
    m_model->selectionChanged(id);
    emit changed();
}
void Selection::clear() {
    if (m_ids.isEmpty()) return;
    m_ids.clear();
    m_model->selectionChanged();
    emit changed();
}
void Selection::selectAll() {
    const auto before = m_ids.size();
    for (const auto &entry : m_model->entries()) m_ids.insert(entry->id);
    if (m_ids.size() == before) return;
    m_model->selectionChanged();
    emit changed();
}
void Selection::prune() {
    if (m_ids.removeIf([this](const QString &id) { return !m_model->find(id); })) emit changed();
}
