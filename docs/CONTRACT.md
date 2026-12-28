<!-- SPDX-License-Identifier: MIT -->
# How Omalarm works

| Part | Where | Job |
| --- | --- | --- |
| `omalarmd` | `service/` | Owns alarms and timers and rings. A systemd user service, with no window |
| `omalarm` | `service/src/bin/omalarm.rs` | Command line: docs/CLI.md |
| `omaclock` | `app/`, on Omakit | The app "Clock", `org.omamobile.Clock` |
| `omamobile.alarm` | `docs/shell/` | Proposed: the ringing screen over the lock, in the phone's shell |

Only the service decides anything. The others show its state and send it requests.

## Interface

D-Bus, session bus. Name and interface `org.omamobile.Alarm1`, object `/org/omamobile/Alarm1`:

* `Request(s) -> s`: one JSON object `{"op": ...}`, answered by one, or by `{"error": {"code", "message"}}`.
* `Changed(s)`: a signal with the whole state after each change.

The session bus rather than a socket of our own: only the same user can connect to it, which the bus
checks by the peer's uid; it starts the service on demand; the shell already speaks it; and the
service needs it anyway for notifications and vibration. JSON inside, so that a new field breaks
nobody and the command line passes on what it gets. Any program of the user may set and end alarms,
as it may edit the user's files. Without a bus the service still rings; only talking to it fails.

Operations: `state`, `sounds`, `add`, `edit`, `enable`, `disable`, `remove`, `skip_next`, `timer`,
`pause`, `resume`, `restart`, `extend`, `snooze`, `dismiss`, `clear_missed`, `settings`, `sample`.
Their fields are the options of the command line (`service/src/request.rs`).

## When an alarm rings

Each alarm has a **floor**: everything up to that moment is settled. Its next time is the first local
date and time on one of its days that lies after the floor, worked out anew at each look. Nothing is
kept as "in so many seconds", so zones and daylight saving need no special case:

* **A skipped local time** (02:30 when 02:00 becomes 03:00) rings at 03:30, once. The alarm's `note` says so.
* **A doubled local time** rings the first time, once.
* **Another time zone**: 07:30 is 07:30 wherever the phone is. A change of `/etc/localtime` wakes the service.
* **The clock is set forward** over an alarm: up to 10 minutes late it rings, else it is reported as missed.
* **The clock is set back** by more than 5 minutes: times passed by mistake ring again. By less: no
  second ringing.
* **Late** for any reason (crash, restart, sleep): the same 10 minutes. Missed times of one alarm are
  told as one, with a count. It looks back 40 days at most.
* **A clock before 2010** is one that was lost. Alarms wait until it is right, and `problems` says so.
* **Two at once** both ring, with one sound, and are listed and ended by id.

Timers, snoozes and the time limit count on the boot clock, which no clock change moves. Over a
restart of the phone they go by the wall clock.

The service sleeps in `poll` on a `timerfd` with `CLOCK_REALTIME`, absolute and cancelled when the
clock is set, on one with the boot clock, and on inotify for the time zone.

## What is kept

`$XDG_STATE_HOME/omalarm/alarms.jsonl`: one JSON object a line, the first with the ids and the number of
lines that belong to the file. It is written to a new file, synced and renamed, then the directory
synced; the version before stays as `.bak`. No answer is given before that.

A damaged file is kept as `alarms.jsonl.damaged-N`. Good lines are used, missing alarms are taken from
`.bak`, and `problems` names what could not be saved. A write that fails undoes the change and says so.

## Ringing

1. The state is saved, so that a crash in the middle rings on.
2. Sleep is held off (logind inhibitor) and the screen is lit, again every 20 seconds.
3. Sound, vibration, a notification with Snooze and Dismiss, and the ringing screen, each on its own:
   none waits for another.
4. After `ring_minutes` (10) it stops and is reported as missed, by a notification that stays, in the
   app and in `omalarm missed`.

**Sound** goes to the phone's own speaker, never to a headset: one that lies in a drawer still counts
as connected. The speaker is unmuted and raised to the alarm's volume (80 %), whatever the phone is set
to. What it was is saved first, and restored afterwards unless someone changed it meanwhile. Within that
the sound grows from very soft over `ramp_seconds` (30). A setting for silence or do not disturb is not
asked. Music that plays at that time gets louder too, as the speaker has one volume.

The samples are made in memory, so no file can be missing; a WAV file that cannot be read becomes "dawn",
and is a problem to report. They go to `pw-cat` on the speaker, then `pw-cat` on any output, then `pacat`
likewise. A player that ends or takes no sound for 4 seconds is replaced by the next, round and round
while it rings. If none works: feedbackd's own alarm sound, vibration even where it is switched off, and
the notification says that there is no sound.

**Vibration** is feedbackd's `alarm-clock-elapsed`, marked important. feedbackd honours that mark in quiet
mode only for the apps in its setting `allow-important`; the package adds ours
(`packaging/50_omalarm.gschema.override`).

**The ringing screen** takes a full slide of a handle for Snooze or Dismiss; taps, long presses and short
slides do nothing. Back hides it and the alarm rings on.

* With the shell plugin it is drawn by the shell, over the lock too. `omalarm watch --card` owns
  `org.omamobile.AlarmCard` for as long, which tells the service not to open the app.
* Without it the service opens the app, which a locked phone does not show. There the volume or power
  key does nothing for the alarm; unlock, or use the command line.

The lock itself: Hyprland shows only layer surfaces with the rule `above_lock` over it, not app windows,
and the lock's own notifications have no buttons. So the full screen needs the plugin:
`git apply docs/shell/0001-omamobile.alarm.patch` in the shell's repository. It snoozes and dismisses,
and never touches the lock.

## Waking the phone

If it may, the service sets the same moment on a `timerfd` with `CLOCK_REALTIME_ALARM`. The kernel then
programs the hardware clock before it suspends, and wakes. That needs `CAP_WAKE_ALARM` and nothing else.

Least privilege: since systemd 254 the user's service manager holds this one capability by default
(`pam_systemd`, `default-capability-ambient-set=` in pam_systemd(8)), and `AmbientCapabilities=CAP_WAKE_ALARM` in
`omalarmd.service` hands it on. No root, no file capability, no helper, no polkit rule. The service drops
it from the set its children inherit. If the manager does not hold it, systemd refuses to start the unit
(218/CAPABILITIES) and starts `omalarmd-nowake.service` instead, the same without the right. `status` and the
app's settings say which it is.

The unit has no `ProtectSystem=` or the like: in a user unit they need a user namespace, in which the
capability does not count.

This has not been seen to work on a phone. Sleep does not work on the Pixel 6a yet, so there it is a
design. It cannot switch on a phone that is off, nor ring before the user's first login after a restart.

## The app

`app` in QML is `app/alarms.h` (state, `request`, `save`), `stopwatch` is `app/stopwatch.h`, `theme` is Omakit's.
The rules are those of Omafiles: a swipe only scrolls, one tap acts, 48 px at least, Back leaves one level.
The stopwatch is the app's own, and goes on while it is closed.

`omaclock --activated` is how D-Bus starts it; `Open("ringing", "")` follows, or `Open("alarms", "")` from a
notification. Opened for something that rings, it closes when that is over.

## Tests

| | |
| --- | --- |
| `cargo test` in `service/` | Time rules, the state file, and the programs on a private bus with stand-ins for the player, notifications, feedbackd, logind and the shell. Makes no sound |
| `bin/build-container --interface` | Touch, flows and layout of the app in an ARM container; pictures in `build/shots/` |
| `bin/build-container --test` | Also the built ARM programs together |

`OMALARM_CLOCK`, `OMALARM_LOCALTIME` and `OMALARM_PLAYER` replace the clock, the time zone and the player for them.
