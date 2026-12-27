// SPDX-License-Identifier: MIT
#pragma once
// The C ABI of the Rust core (docs/CONTRACT.md, section 1). The core's own
// header wins; the declarations below only let the Qt layer and its tests
// build when core/ is not there.
#if __has_include("omafiles_core.h")
#include "omafiles_core.h"
#else
#include <stdbool.h>
#include <stdint.h>
extern "C" {
typedef void (*omf_event_cb)(uint64_t job, const char *json, void *user);
char *omf_call(const char *json);
uint64_t omf_start(const char *json, omf_event_cb callback, void *user);
bool omf_answer(uint64_t job, const char *json);
void omf_cancel(uint64_t job);
void omf_free(char *text);
}
#endif
