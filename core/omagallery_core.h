/* SPDX-License-Identifier: MIT */
/* Omagallery core: finding photos and all other file work, no Qt.
 * See docs/CONTRACT.md section 1. */
#ifndef OMAGALLERY_CORE_H
#define OMAGALLERY_CORE_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Runs on a worker thread, never on the thread inside omg_start. `json` is
 * valid only during the call. It must not throw. */
typedef void (*omg_event_cb)(uint64_t job, const char *json, void *user);

/* Quick request. The reply is never NULL and is released with omg_free. */
char *omg_call(const char *json);

/* Starts a job and returns its id. Returns 0, and never calls back, only when
 * cb is NULL or no thread could be started. Each job ends with exactly one
 * "done" event, and `user` must stay valid until that has returned. An event
 * may come before the caller has stored the id. */
uint64_t omg_start(const char *json, omg_event_cb cb, void *user);

/* Asks a "library" job to look at the folders again. Safe with any id. */
void omg_poke(uint64_t job);

/* Safe at any time and with any id. The job still ends with "done". */
void omg_cancel(uint64_t job);

void omg_free(char *s);

#ifdef __cplusplus
}
#endif

#endif
