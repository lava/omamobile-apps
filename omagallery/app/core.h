// SPDX-License-Identifier: MIT
#pragma once
#include "shot.h"
#include <QHash>
#include <QJsonObject>
#include <QObject>
#include <functional>

struct CoreEvent {
    QString type;     // items, progress, done
    QJsonObject data; // the whole event, without its items
    std::shared_ptr<Library> library; // with "items"
    bool isDone() const { return type == QLatin1String("done"); }
    // The core's error message, or empty.
    QString error() const { return data["error"].toObject()["message"].toString(); }
    QString errorCode() const { return data["error"].toObject()["code"].toString(); }
};

// The one place that talks to the C ABI. Events come in on the core's threads
// and are parsed there; handlers always run on the thread this object lives
// in, in order. Jobs are known by a token of ours, given out before the core
// has even seen the job, and nothing the core holds points into this object:
// a late event finds its token gone and is dropped.
class Core : public QObject {
    Q_OBJECT
public:
    using Token = quint64;
    using Handler = std::function<void(const CoreEvent &)>;

    explicit Core(QObject *parent = nullptr);
    ~Core() override;

    // Quick requests only (docs/CONTRACT.md, section 1).
    static QJsonObject call(const QJsonObject &request);

    // Always gives a token and always ends the handler with one "done" event,
    // unless the job is dropped or the program is shutting down.
    Token start(const QJsonObject &request, Handler handler);
    // Ask the job to stop; its handler still hears how it ended.
    void cancel(Token token);
    // Make the library look at its folders again.
    void poke(Token token);
    // Stop the job and hear nothing more of it.
    void drop(Token &token);

    // Cancel everything and wait for the core to report each job done.
    // False if some job had not ended in time; the caller should then leave
    // the process without running static destructors under it.
    bool shutdown(int timeoutMs);
    int running() const; // jobs the core has not finished, dropped ones too

private:
    static void onEvent(uint64_t job, const char *json, void *user);
    void deliver(Token token, const CoreEvent &event);
    struct Job { quint64 id = 0; Handler handler; };
    QHash<Token, Job> m_jobs;
    bool m_closed = false;
};
