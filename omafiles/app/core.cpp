// SPDX-License-Identifier: MIT
#include "core.h"
#include "coreabi.h"
#include <QDeadlineTimer>
#include <QJsonArray>
#include <QJsonDocument>
#include <QMutex>
#include <QWaitCondition>
#include <algorithm>
#include <utility>

namespace {
// Shared with the core's threads. Never destroyed: a thread that outlives
// main() can still take the lock and find nobody to tell.
struct Hub {
    QMutex mutex;
    QWaitCondition ended;
    QHash<Core::Token, Core *> live; // jobs the core has not finished
    Core::Token last = 0;
};
Hub &hub() {
    static Hub *const instance = new Hub;
    return *instance;
}
QByteArray compact(const QJsonObject &o) { return QJsonDocument(o).toJson(QJsonDocument::Compact); }
QJsonObject failure(const QString &message) {
    return {{"error", QJsonObject{{"code", "io"}, {"message", message}}}};
}
}

Core::Core(QObject *parent) : QObject(parent) {}

Core::~Core() {
    if (!m_closed) shutdown(5000);
    QMutexLocker lock(&hub().mutex);
    hub().live.removeIf([this](auto it) { return it.value() == this; });
}

QJsonObject Core::call(const QJsonObject &request) {
    char *raw = omf_call(compact(request).constData());
    if (!raw) return failure(QStringLiteral("The file service did not answer."));
    const auto doc = QJsonDocument::fromJson(QByteArray(raw));
    omf_free(raw);
    return doc.isObject() ? doc.object() : failure(QStringLiteral("The file service gave an unreadable answer."));
}

Core::Token Core::start(const QJsonObject &request, Handler handler) {
    Token token;
    {
        QMutexLocker lock(&hub().mutex);
        token = ++hub().last;
        if (!m_closed) hub().live.insert(token, this);
    }
    m_jobs.insert(token, {0, std::move(handler)});
    const quint64 id = m_closed ? 0
        : omf_start(compact(request).constData(), &Core::onEvent, reinterpret_cast<void *>(quintptr(token)));
    if (id) {
        m_jobs[token].id = id;
        return token;
    }
    // Refused outright: end it the way every job ends, but not before we return.
    {
        QMutexLocker lock(&hub().mutex);
        hub().live.remove(token);
    }
    CoreEvent event{QStringLiteral("done"), failure(QStringLiteral("The file service could not start this.")), {}};
    QMetaObject::invokeMethod(this, [this, token, event] { deliver(token, event); }, Qt::QueuedConnection);
    return token;
}

void Core::onEvent(uint64_t, const char *json, void *user) {
    const auto token = Token(reinterpret_cast<quintptr>(user));
    CoreEvent event;
    event.data = QJsonDocument::fromJson(QByteArray(json ? json : "")).object();
    event.type = event.data["type"].toString();
    if (event.type.isEmpty()) return;
    if (event.type == QLatin1String("entries")) {
        const auto list = event.data.take("entries").toArray();
        event.entries.reserve(size_t(list.size()));
        for (const auto &item : list) event.entries.push_back(entryFromJson(item.toObject()));
    }
    auto &h = hub();
    // Held while posting, so the receiver cannot be destroyed in between.
    QMutexLocker lock(&h.mutex);
    Core *const core = h.live.value(token);
    if (!core) return;
    const bool done = event.isDone();
    QMetaObject::invokeMethod(core, [core, token, event = std::move(event)] { core->deliver(token, event); },
                              Qt::QueuedConnection);
    if (done) {
        h.live.remove(token);
        h.ended.wakeAll();
    }
}

void Core::deliver(Token token, const CoreEvent &event) {
    const auto it = m_jobs.constFind(token);
    if (it == m_jobs.cend()) return; // dropped
    const Handler handler = it->handler; // a copy: the handler may drop its own job
    if (event.isDone()) m_jobs.erase(it);
    if (handler) handler(event);
}

void Core::cancel(Token token) {
    if (const auto id = m_jobs.value(token).id) omf_cancel(id);
}

void Core::drop(Token &token) {
    if (!token) return;
    const auto id = m_jobs.take(token).id;
    if (id) omf_cancel(id);
    token = 0;
}

bool Core::answer(Token token, const QJsonObject &answer) {
    const auto id = m_jobs.value(token).id;
    return id && omf_answer(id, compact(answer).constData());
}

int Core::running() const {
    QMutexLocker lock(&hub().mutex);
    int n = 0;
    for (const auto *core : std::as_const(hub().live)) n += core == this;
    return n;
}

bool Core::shutdown(int timeoutMs) {
    m_closed = true;
    const auto jobs = std::exchange(m_jobs, {}); // nothing is delivered from here on
    for (const auto &job : jobs)
        if (job.id) omf_cancel(job.id);
    auto &h = hub();
    QDeadlineTimer deadline(timeoutMs);
    QMutexLocker lock(&h.mutex);
    const auto mine = [&] { return std::any_of(h.live.cbegin(), h.live.cend(), [this](auto *c) { return c == this; }); };
    while (mine())
        if (!h.ended.wait(&h.mutex, deadline)) return !mine();
    return true;
}
