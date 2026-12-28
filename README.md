# Omakit

What the phone apps of Omamobile share: the look, touch behaviour that a swipe
cannot trigger, sheets and dialogs, icons, the live Omarchy theme, one process
per app, safe image loading, and the tools to build and test for a phone.
Taken from Omafiles. It is source that gets compiled into an app: no library,
nothing to install.

    omakit.pri        include this in the app's .pro
    src/              C++
    qml/Omakit/       the QML module, icons/, and Test/ (for tests only)
    bin/              container.sh (build for a phone), qml-tests
    example/          the smallest whole app

## Use

Keep the app's checkout next to this one and write in its `.pro`:

    include(../omakit/omakit.pri)

In QML:

    import Omakit

That is all: the module is compiled in below `qrc:/qt/qml`, where Qt looks by
itself. Without compiling, `-import omakit/qml` does the same.

`example/` shows `main.cpp`, the window and an interface with a sheet, a dialog
and a toast. What the kit expects of an app:

| name | what | from |
| --- | --- | --- |
| `theme` | the `Theme` object, a context property | `Omakit::equip()` |
| `ui` | a `Ui {}` with this id in the outermost component | the app |
| `shell` | the outermost component's id; needs `closeOverlay()` | the app |

`shell` is used by `Sheet`, `ActionSheet`, `Dialog` and `ConfirmDialog` only, to
be closed. Components find `ui` and `shell` by id through the component that
makes them, so these must be created inside the one that has the ids. Do not
give an app's C++ headers the names of the kit's (`theme.h`, `format.h`, ...), nor
import `QtQuick.Controls` without `as`: it also has a `Dialog`.

## QML

| type | properties, functions, signals |
| --- | --- |
| `Ui` | `dpr target margin barHeight rowHeight detail iconUrl pictureUrl`; `px(size) radius(w, h) hex(color) items(n) bytes(n) date(value) mode(value)` |
| `Txt` | a `Text`, plain text always; `size` |
| `Icon` | `name color size` |
| `Press` | base of every button; `lit`; `tapped()` (use it, not `clicked`) |
| `IconButton` | a `Press`; `glyph tint`; `text` is read out |
| `PushButton` | a `Press`; `text primary danger quiet` |
| `Field` | a `TextField`; `bad bare` |
| `Line`, `Tick`, `Busy` | rule; `on round`; `fraction` (below 0: unknown) |
| `Pair` | a dialog's buttons; `cancelText acceptText acceptEnabled danger`; `cancelled() accepted()` |
| `Shade` | under any panel; `closable armed`; `dismissed()`, `rearm()` |
| `Sheet` | from the bottom; `title subtitle`, content |
| `SheetRow` | a `Press`; `text glyph detailText pictureSource danger current choice roundTick checked` |
| `ActionSheet` | a `Sheet`; `actions: [{key, label, glyph, danger?, on?, round?, line?}]`; `chosen(key)` |
| `Dialog` | in the middle; `title`, content |
| `ConfirmDialog` | a `Dialog`; `message acceptText danger action` |
| `Toast` | `show(text, canUndo) hide()`; `undoTapped()` |

Icons are listed in `qml/Omakit/icons/README.md`. An app's own go into its
resources as `:/qml/icons/<name>.svg` (24x24, `#000`) and come before the kit's.

## C++

- `setup.h`: `Omakit::prepare` (names, app id, style), `equip` (font, `theme`, image providers), `raise`.
- `theme.h`: `Theme`; colours, `fontFamily`, `fontScale`, `radius`; `changed()`.
- `instance.h`: `Instance(service)`; `handOver(argument)`, `openRequested(argument)`.
- `iconprovider.h`: `image://icon/<name>?color=<#rrggbb>`, `image://appicon/<name or path>`.
- `thumbprovider.h`: `image://thumb/<id>`, `image://picture/<id>`; an id is a path as `PathId` writes it.
- `imagejobs.h`: `ImageJobs`, the base for other image providers that work in the background.
- `format.h`: `PathId`, and `Format` for sizes, counts and dates.

## Build and test

An app's `bin/build-container`:

    #!/bin/bash
    set -euo pipefail
    root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
    . "$root/../omakit/bin/container.sh"
    make_in app hello.pro
    run_in interface 'sh /omakit/bin/qml-tests /src/tests/qml'

Interface tests import `Omakit.Test`: `TouchCase` (a `TestCase` with a simulated
finger: `tap press drag lift hold`, and `get all has` by `objectName`),
`FakeTheme`, and `Drawings` for icons, as a QML test has no image provider.
`tests/qml/` tests the example this way. The kit's own tests: `bin/test`.

MIT. See LICENSE.
