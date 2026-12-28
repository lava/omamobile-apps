# Omafiles

A file manager for phones running Omamobile: one tap opens, long press
selects, a swipe only ever scrolls. It follows the Omarchy theme.

    app/qml/      the interface (QML)
    app/          a thin Qt layer: list model, clipboard, previews
    core/         all file work (Rust, no Qt)
    tests/        app/ for the Qt layer and end to end, qml/ for the interface
    packaging/    PKGBUILD, desktop entry, icon, version

[docs/CONTRACT.md](docs/CONTRACT.md) says how the parts fit and what each may do.
[docs/PORTAL.md](docs/PORTAL.md) is about other programs: "show in folder", and the open and save dialogs of all apps.

The look, the basic controls, the icons, the theme and the image loading are
Omakit's, a toolkit shared with other apps. Its checkout belongs next to this
one (`../omakit`), or say where it is with `OMAKIT=/path`.

## Build

On a machine with Qt 6, cargo and g++ (the phone, or a package build):

    bin/build                      # gives build/omafiles
    cd packaging && makepkg        # gives a package

From a laptop without Qt, with a phone at hand (`OMAFILES_PHONE=user@host`,
default `benno@172.16.42.1`):

    rustup target add aarch64-unknown-linux-gnu
    bin/build-phone                # Rust here, Qt on the phone, binary comes back
    bin/install-phone              # into /usr/local there, asks for sudo
    bin/uninstall-phone

It is not made the default for folders. To do that yourself:
`xdg-mime default org.omamobile.Files.desktop inode/directory`.

## Test

    (cd core && cargo test)
    tests/app/run-phone [--sanitize]                  # Qt layer, with a pretend core
    tests/app/e2e.sh [--sanitize] [--pictures DIR]    # everything, with the real core

    tests/app/guard.sh                                # the heat guard, on this machine

A phone has no fan, and compiling can overheat it until it switches itself
off. So everything these scripts run on it goes through `bin/phone-guard`: one job,
little cores only, no start above 50 C, stopped at 75 C.

The phone scripts work in one temporary directory on the phone, with a home
of its own, show nothing on its screen, and remove it afterwards.

## How it behaves

- One file operation runs at a time. A second is refused with a message, and
  nothing is changed or forgotten (cut files stay cut).
- What is cut leaves the clipboard when the move begins; if the move could
  not begin at all, it is put back. What is copied can be pasted again.
- Closing the app stops a running operation. It waits up to 10 seconds for the
  core to tidy up; originals are whole in any case.
- Starting it again brings the running one to the front, with the new folder.
- Sharing needs LocalSend, as a package or a Flatpak. Without it there is
  none (`app.canShare` is false).
- Thumbnails are for ordinary pictures up to 64 MB: JPEG up to 220 megapixels,
  others up to 24. Two at a time; none are stored.

MIT. See LICENSE, and docs/LICENSE.loaf for the code the core began from.
