<!-- SPDX-License-Identifier: MIT -->
# Omalarm

An alarm clock for a phone with [Omamobile](https://github.com/omamobile/omamobile): alarms, timers and a
stopwatch. A service rings with no app open, `omalarm` sets alarms from a terminal or an agent, and the app
"Clock" does it under a thumb.

```sh
omalarm add 07:30 --label Gym --days mon-fri
omalarm timer 10m
omalarm next
```

* [docs/CLI.md](docs/CLI.md): the command line, for people and agents
* [docs/CONTRACT.md](docs/CONTRACT.md): how it works, and what it may do
* [docs/shell/](docs/shell/0001-omamobile.alarm.patch): the ringing screen over the lock, a patch for the shell

Needs [Omakit](../omakit) next to this directory. `bin/build` builds here, `bin/build-container` for a phone in an
ARM container, and `packaging/` has the Arch package.

MIT. The sounds are computed by `service/src/tones.rs`; there are no recordings.
