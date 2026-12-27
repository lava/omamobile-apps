/* Omafiles core: all file work, no Qt. See docs/CONTRACT.md section 1. */
#ifndef OMAFILES_CORE_H
#define OMAFILES_CORE_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Runs on a worker thread, never on the thread inside omf_start. `json` is
 * valid only during the call. It must not throw. It may call omf_answer,
 * omf_cancel, omf_start and omf_call. */
typedef void (*omf_event_cb)(uint64_t job, const char *json, void *user);

/* Quick request. The reply is never NULL and is released with omf_free. */
char *omf_call(const char *json);

/* Starts a job and returns its id. Returns 0, and never calls back, only when
 * cb is NULL or no thread could be started.
 *
 * Events are held back until omf_start is returning. To be sure the id is
 * stored before the first event is handled, hold a mutex around omf_start and
 * the storing, and take it in the callback too: omf_start never waits for a
 * callback, so this cannot deadlock. Queueing events to the thread that called
 * omf_start gives the same guarantee.
 *
 * `user` must stay valid until the "done" event has returned. */
uint64_t omf_start(const char *json, omf_event_cb cb, void *user);

/* Answers the "ask" the job is waiting on. False when it is not waiting, or
 * the answer does not fit (the job then keeps waiting). */
bool omf_answer(uint64_t job, const char *json);

/* Safe at any time and with any id. The job still ends with "done". */
void omf_cancel(uint64_t job);

void omf_free(char *s);

#ifdef __cplusplus
}
#endif

#endif
