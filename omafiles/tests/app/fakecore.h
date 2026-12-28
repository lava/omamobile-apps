// SPDX-License-Identifier: MIT
#pragma once
#include <QJsonObject>
#include <QList>
#include <functional>

// A core without files, behind the same C ABI. Tests decide what it answers
// and when; every event is sent from its own thread, as the real one does.
namespace fake {
using Job = quint64;
void reset(); // forget everything; waits for the thread to be idle

// omf_call
void onCall(const QString &op, std::function<QJsonObject(const QJsonObject &)> reply);
QList<QJsonObject> calls(const QString &op);

// omf_start
void onStart(const QString &op, std::function<void(Job, const QJsonObject &)> react);
QList<Job> jobs(const QString &op);
Job last(const QString &op); // 0 when there was none
QJsonObject request(Job job);
bool cancelled(Job job);
QList<QJsonObject> answers(Job job);
void refuse(bool on); // omf_start gives 0

void send(Job job, const QJsonObject &event, int afterMs = 0);
void done(Job job, QJsonObject result = {}, int afterMs = 0);
void drain(); // until everything sent so far has been delivered to the callback

// How long after omf_cancel the done event comes; negative: never.
void cancelTakes(int ms);
int unfinished();
}
