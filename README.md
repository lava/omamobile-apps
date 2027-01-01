# Omamobile apps

Phone apps for [Omamobile](https://github.com/omamobile/omamobile), and the
toolkit they share.

| Folder | App | License |
| --- | --- | --- |
| `omafiles` | Files: file manager, previews, and the open and save dialogs of other apps | MIT |
| `omagallery` | Gallery: photos by date, albums, a viewer | MIT |
| `omalarm` | Clock: alarms, timers, a stopwatch, and the service that rings | MIT |
| `omacam` | Camera, changed from [omamobile/omacam](https://github.com/omamobile/omacam) | GPL-3.0-or-later |
| `omachat` | Assistant: an experiment with language models that run on the phone, for timers, calendar and notes | MIT |
| `omakit` | The look and touch controls shared by Files, Gallery, Clock and Assistant | MIT |

Each folder has its own README, license and build script. They find each
other as neighbors (`../omakit`), so keep the folders side by side.

- Files, Gallery, Clock, Assistant: `bin/build-container` in the app's folder builds for
  the phone, in an Arch Linux ARM container.
- Camera: `bin/cross` in `omacam`.

No code goes from `omacam` into the other folders: it's under the GPL and
they are under the MIT license.

## Changes from the original Camera app

`omacam` keeps its history, so changes of the original can be merged:

```sh
git subtree pull --prefix=omacam https://github.com/omamobile/omacam main
```
