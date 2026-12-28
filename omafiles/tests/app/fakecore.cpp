// SPDX-License-Identifier: MIT
#include "fakecore.h"
#include "coreabi.h"
#include <QJsonArray>
#include <QJsonDocument>
#include <QMap>
#include <chrono>
#include <condition_variable>
#include <cstdlib>
#include <cstring>
#include <map>
#include <mutex>
#include <thread>
#include <vector>

namespace {
using Clock = std::chrono::steady_clock;
struct State {
    omf_event_cb callback = nullptr;
    void *user = nullptr;
    QJsonObject request;
    bool cancelled = false, done = false, asking = false;
    QList<QJsonObject> answers;
};
struct World {
    std::mutex mutex;
    std::condition_variable wake, idle;
    std::multimap<Clock::time_point, std::pair<fake::Job, QByteArray>> queue;
    bool busy = false, refuse = false;
    int cancelMs = 0;
    fake::Job next = 1;
    QMap<fake::Job, State> jobs;
    QMap<QString, std::function<QJsonObject(const QJsonObject &)>> replies;
    QMap<QString, std::function<void(fake::Job, const QJsonObject &)>> reactions;
    QList<QJsonObject> calls;

    World() { std::thread([this] { run(); }).detach(); }
    void run() {
        std::unique_lock lock(mutex);
        for (;;) {
            if (queue.empty()) {
                idle.notify_all();
                wake.wait(lock);
                continue;
            }
            const auto first = queue.begin();
            if (first->first > Clock::now()) {
                wake.wait_until(lock, first->first);
                continue;
            }
            const auto [job, json] = first->second;
            queue.erase(first);
            auto &state = jobs[job];
            if (state.done || !state.callback) continue; // "no event follows it"
            state.done = QJsonDocument::fromJson(json).object()["type"] == "done";
            state.asking = QJsonDocument::fromJson(json).object()["type"] == "ask";
            const auto callback = state.callback;
            void *const user = state.user;
            busy = true;
            lock.unlock();
            {
                // A buffer of its own, wiped after: keeping the pointer shows.
                std::vector<char> text(json.begin(), json.end());
                text.push_back('\0');
                callback(job, text.data(), user);
                std::memset(text.data(), '!', text.size());
            }
            lock.lock();
            busy = false;
        }
    }
};
World &world() { static World *const w = new World; return *w; }
QJsonObject parse(const char *json) { return QJsonDocument::fromJson(json).object(); }
}

namespace fake {
void reset() {
    drain();
    auto &w = world();
    std::lock_guard lock(w.mutex);
    w.jobs.clear(); w.replies.clear(); w.reactions.clear(); w.calls.clear();
    w.cancelMs = 0;
    w.refuse = false;
}
void onCall(const QString &op, std::function<QJsonObject(const QJsonObject &)> reply) {
    std::lock_guard lock(world().mutex);
    world().replies[op] = std::move(reply);
}
QList<QJsonObject> calls(const QString &op) {
    std::lock_guard lock(world().mutex);
    QList<QJsonObject> out;
    for (const auto &call : world().calls) if (call["op"] == op) out.append(call);
    return out;
}
void onStart(const QString &op, std::function<void(Job, const QJsonObject &)> react) {
    std::lock_guard lock(world().mutex);
    world().reactions[op] = std::move(react);
}
QList<Job> jobs(const QString &op) {
    std::lock_guard lock(world().mutex);
    QList<Job> out;
    for (auto it = world().jobs.cbegin(); it != world().jobs.cend(); ++it)
        if (it->request["op"] == op) out.append(it.key());
    return out;
}
Job last(const QString &op) { const auto all = jobs(op); return all.isEmpty() ? 0 : all.last(); }
QJsonObject request(Job job) { std::lock_guard lock(world().mutex); return world().jobs.value(job).request; }
bool cancelled(Job job) { std::lock_guard lock(world().mutex); return world().jobs.value(job).cancelled; }
QList<QJsonObject> answers(Job job) { std::lock_guard lock(world().mutex); return world().jobs.value(job).answers; }
void refuse(bool on) { std::lock_guard lock(world().mutex); world().refuse = on; }
void cancelTakes(int ms) { std::lock_guard lock(world().mutex); world().cancelMs = ms; }
int unfinished() {
    std::lock_guard lock(world().mutex);
    int n = 0;
    for (const auto &job : std::as_const(world().jobs)) n += !job.done;
    return n;
}
void send(Job job, const QJsonObject &event, int afterMs) {
    auto &w = world();
    std::lock_guard lock(w.mutex);
    w.queue.emplace(Clock::now() + std::chrono::milliseconds(afterMs),
                    std::pair{job, QJsonDocument(event).toJson(QJsonDocument::Compact)});
    w.wake.notify_all();
}
void done(Job job, QJsonObject result, int afterMs) {
    result["type"] = "done";
    send(job, result, afterMs);
}
void drain() {
    auto &w = world();
    std::unique_lock lock(w.mutex);
    w.idle.wait(lock, [&] { return w.queue.empty() && !w.busy; });
}
}

extern "C" {
char *omf_call(const char *json) {
    const auto request = parse(json);
    std::function<QJsonObject(const QJsonObject &)> reply;
    {
        std::lock_guard lock(world().mutex);
        world().calls.append(request);
        reply = world().replies.value(request["op"].toString());
    }
    return ::strdup(QJsonDocument(reply ? reply(request) : QJsonObject()).toJson(QJsonDocument::Compact).constData());
}
uint64_t omf_start(const char *json, omf_event_cb callback, void *user) {
    const auto request = parse(json);
    fake::Job job;
    std::function<void(fake::Job, const QJsonObject &)> react;
    {
        std::lock_guard lock(world().mutex);
        if (world().refuse) return 0;
        job = world().next++;
        auto &state = world().jobs[job];
        state.callback = callback;
        state.user = user;
        state.request = request;
        react = world().reactions.value(request["op"].toString());
    }
    if (react) react(job, request); // only queues events; they come from the thread
    return job;
}
bool omf_answer(uint64_t job, const char *json) {
    std::lock_guard lock(world().mutex);
    if (!world().jobs.contains(job) || !world().jobs[job].asking) return false;
    world().jobs[job].asking = false;
    world().jobs[job].answers.append(parse(json));
    return true;
}
void omf_cancel(uint64_t job) {
    int ms;
    {
        std::lock_guard lock(world().mutex);
        if (!world().jobs.contains(job) || world().jobs[job].cancelled || world().jobs[job].done) return;
        world().jobs[job].cancelled = true;
        ms = world().cancelMs;
    }
    if (ms >= 0) fake::done(job, {{"ok", 0}, {"skipped", 0}, {"failed", QJsonArray()}, {"cancelled", true}, {"undoable", false}}, ms);
}
void omf_free(char *text) { ::free(text); }
}
