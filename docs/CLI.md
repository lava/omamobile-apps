<!-- SPDX-License-Identifier: MIT -->
# omalarm

Sets and answers the alarms and timers of this phone, for people and for agents. It asks the service
`omalarmd`, which rings whether or not anything else runs.

```console
$ omalarm add 07:30 --label Gym --days mon-fri
a1    07:30  mon-fri  Gym
      rings Tue 29 Dec 2026 07:30 (in 9 h 20 min)
Next: alarm a1 rings Tue 29 Dec 2026 07:30 (in 9 h 20 min)
```

## For agents

* Add `--json` to any command. One line of JSON comes on standard output, for errors too. Read the
  exit code first, then `error.code`.
* Every answer to a change has `next`, the next moment **anything** rings, or `null` for nothing. The
  alarm in the same answer has its own `next`. Read these back to the user rather than working the
  time out: they already account for the date, the time zone and daylight saving.
* `add` without `--days` and `--date` rings **once**, the next time it is that late: at 08:00,
  `add 07:30` means tomorrow. For a certain day use `--date`.
* Ids (`a1`, `t3`) stay the same for the life of an alarm and are never used again. Labels are not unique.
* `add` twice makes two alarms. Use `list` first if you might be repeating yourself.
* `dismiss` and `snooze` without an id act on everything that rings. Pass the id if you mean one.
* An empty list is not an error, and `next` says `null` with exit code 0.
* `status` has `problems` (sentences for people; empty when all is well), `missed` and `wakes_phone`.
  If `wakes_phone.permitted` is false, alarms ring only while the phone is awake: tell the user.

## Commands

| Command | What it does |
| --- | --- |
| `add TIME` | A new alarm. `07:30`, `7:30pm`. Options: `--days`, `--date`, `--label`, `--sound`, `--vibrate on\|off`, `--snooze MINUTES`, `--disabled` |
| `list` (`ls`) | Alarms, timers and what is ringing |
| `edit ID` | The options of `add`, and `--time`. A new time, days or date also switches the alarm on and forgets a skip; the rest leaves both alone |
| `remove ID` (`rm`) | Deletes an alarm or a timer, ringing or not |
| `enable ID`, `disable ID` | `disable` also silences it if it rings |
| `skip-next [ID]` | Leaves out the next time of a repeating alarm; without an id, of the one that is next. `--undo` rings after all |
| `snooze [ID]` | Silence, and again in a while. `--minutes N` for this once |
| `dismiss [ID]` | Ends what rings; if nothing rings, what is snoozed |
| `timer LENGTH` | `10m`, `1h30m`, `90s`. Options: `--label`, `--sound`, `--vibrate` |
| `pause ID`, `resume ID`, `restart ID`, `extend ID LENGTH` | For timers |
| `next` | What rings next, and when |
| `status` | Everything, with what is wrong |
| `missed` | Alarms nobody heard. `--clear` forgets them |
| `settings [NAME VALUE]` | `volume` 10-100 (%), `ramp_seconds` 0-300, `ring_minutes` 1-60, `snooze_minutes` 1-60 (for new alarms), `sound` (for new alarms) |
| `sounds` | The names for `--sound`. A 16-bit PCM WAV file by its absolute path works too |
| `watch` | The whole state as one line of JSON, now and after each change, until stopped. `--card` is for the shell's ringing screen |

`--days` takes `mon-fri`, `mon,wed,sat`, `fri-mon`, `daily`, `weekdays`, `weekend` or `once`.
`--date` takes `2027-01-31`, `today` or `tomorrow`.

## Exit codes

| Code | `error.code` | Meaning |
| --- | --- | --- |
| 0 | | Done |
| 1 | `internal` | A fault of the program |
| 2 | `usage` | No such command or option |
| 3 | `unreachable` | No session bus, or the service does not answer. **The alarm was not set** |
| 4 | `not_found` | No such alarm or timer, or nothing is ringing |
| 5 | `invalid` | A value makes no sense, such as 25:00 or a day in the past |
| 6 | `not_saved` | The disk refused it. The change was undone |

```console
$ omalarm add 25:00 --json; echo $?
{"error":{"code":"invalid","message":"\"25:00\" is not a time of day. Write it as 07:30, or 7:30pm."}}
5
```

`dismiss`, `snooze` and `disable` silence the alarm even if the disk refuses the change. They then
succeed, and the answer has a `warning`.

## JSON

A moment is always all of `at` (RFC 3339 with the offset), `unix_ms`, `text` (for people) and
`in_seconds`. Fields may be added; none will change its meaning.

```json
{"alarm": {"id": "a1", "time": "07:30", "days": ["mon", "tue", "wed", "thu", "fri"], "date": null,
           "label": "Gym", "sound": "dawn", "vibrate": true, "snooze_minutes": 9, "enabled": true,
           "state": "waiting", "skipped": null, "note": null,
           "next": {"at": "2026-12-29T07:30:00+01:00", "unix_ms": 1798525800000,
                    "text": "Tue 29 Dec 2026 07:30", "in_seconds": 33600}},
 "next": {"id": "a1", "kind": "alarm", "at": "2026-12-29T07:30:00+01:00", "unix_ms": 1798525800000,
          "text": "Tue 29 Dec 2026 07:30", "in_seconds": 33600}}
```

| Field | Values |
| --- | --- |
| alarm `state` | `waiting`, `ringing`, `snoozed` |
| alarm `skipped` | The moment `skip-next` left out, or `null` |
| alarm `note` | A sentence if the next time is odd, as when the clocks change, or `null` |
| timer `state` | `running`, `paused`; with `length_ms`, `remaining_ms` and `next` |
| `ringing[]` | `id`, `kind` (`alarm`, `timer`), `label`, `due`, `state` (`ringing`, `snoozed`), `until` (when a snooze ends, or when the ringing gives up) |
| `missed[]` | `id`, `kind`, `label`, `due`, `times`, `reason`: `not_answered` (it rang) or `too_late` (the phone was off or asleep, or its clock was changed) |

`status --json` and each line of `watch` hold all of it: `version`, `now`, `zone`, `alarms`, `timers`,
`ringing`, `missed`, `next`, `settings`, `problems`, `wakes_phone` and `playing_with`.
