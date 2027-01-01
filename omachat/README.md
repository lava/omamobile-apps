<!-- SPDX-License-Identifier: MIT -->
# Omachat

An experiment: an assistant for [Omamobile](https://github.com/omamobile/omamobile) whose language model runs on the
phone. It answers questions, sets timers and alarms, and reads and changes the calendar and notes. The model can be
switched, to compare small ones. The app is called "Assistant".

| Part | Where | Job |
| --- | --- | --- |
| `omachat` | `app/`, on Omakit | The app. Shows what happens, and asks before something is deleted or replaced |
| backend | `backend/omachat/`, Python | Runs `llama-server` (llama.cpp), holds the conversation, runs the tools |

The app starts the backend and they exchange JSON lines (`backend/omachat/__main__.py`). Closing the app frees the memory.

## Models

In `/usr/local/share/omachat/models`, listed in `backend/omachat/models.py`. The scores are from `tests/evaluate.py`, on a laptop:
16 requests on which the instructions were improved, and 8 (`NEW=1`) that were never used for that. One run each, so a
difference of one or two means little.

| Model | File | Known | New | On a Pixel 6a |
| --- | --- | --- | --- | --- |
| LFM3 1.7B | 1.1 GB | 16/16 | 7/8 | writes 6.7 tokens/s; 3 to 15 s for a request |
| Qwen3.5 2B | 1.3 GB | 16/16 | 6/8 | writes 6.1 tokens/s |
| LFM2.5 2.6B | 1.7 GB | 16/16 | 7/8 | writes 4.3 tokens/s, and always thinks first: up to a minute |
| Gemma 4 E2B | 2.6 GB | 13/16 | 7/8 | writes 6 to 7 tokens/s; 5 s for a request. Needs 2.2 GB of free memory |

Calls came later (`CALLS=1`, 8 requests with made-up contacts and nobody called): Gemma 4 passes 8/8 and LFM3 7/8, the
other two were not scored on them. No real call has been placed by a test.

Contacts came after that (`CONTACTS=1`, 6 requests): LFM3 passes 6/6, and the other sets came out as before. The other
models were not scored on them.

Reading the instructions and tools takes 45 to 90 s on the phone. That is done once for each model and kept in
`~/.cache/omachat`; from then on a model is ready in 5 to 7 s.

## What the model can do

Only the tools in `backend/omachat/tools.py`. There is no shell and no network, and no other file.

* **Timers and alarms** go through `omalarm`, and ring with the app closed.
* **Calendar**: khal's local store, `~/.local/share/khal/calendars/personal`, which the Calendar widget shows as well.
  `~/.config/khal/config` is written if there is none. Repeating events can be read but not changed.
* **Notes**: Markdown files in `~/Notes`.
* **Contacts**: looked up in `~/.local/share/contacts`, where the Phone app keeps them: numbers, email, address, birthday,
  company and notes. They are only read, never changed, and stay on the phone.
* **Calls**: the history and contacts of Omamobile's Phone app are read from `~/.local/share`, and `omatel-agent` dials.
  It dials without asking, so that it works hands-free, and once at most for each message. A number is only accepted from the contacts, the history, the
  notes, the calendar or the user's own words, never when the model made it up. Service codes (`*`, `#`) are refused, and
  so are emergency numbers, which do not work on Omamobile yet.
* What is replaced or deleted is kept in `~/.local/state/omachat/replaced`.

The model never does arithmetic with dates: it passes on "tomorrow" or "friday", and `when.py` works it out. Names are
matched there too, so "my dentist appointment" finds "Dentist".
The cards in the conversation show what a tool really did, whatever the model says about it.

## Heat

Two big cores of a Pixel 6a at full speed pass 115 °C in about three seconds, and the kernel then shuts the phone down
(seen on 2026-12-31). So the model runs on the two mid cores, and `heat.py` halts it above 90 °C until it is below 78 °C.
To benchmark, go through that: `python -m omachat.heat COMMAND...`

## Build and test

* `bin/build-container`: the app for the phone, in an ARM container. `--interface`: its tests, and pictures.
* `cd backend; uv run pytest; uv run mypy omachat`
* `bin/deploy`: to the phone. It needs `khal`, `omalarm` and `python` there, and llama.cpp built for ARM
  (`-march=armv8.2-a+dotprod+fp16`, as in Omamobile's `omamobile-llama`).
* In a terminal: `PYTHONPATH=/usr/local/share/omachat/backend python -m omachat ask lfm3-1.7b "Set a timer for 5 minutes"`

MIT. See LICENSE.
