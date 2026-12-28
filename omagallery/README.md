# Omagallery

The photos on a phone running Omamobile, by date and by album. One tap opens,
a long press selects, a swipe only ever scrolls. It follows the Omarchy theme.

    app/qml/      the interface (QML, on ../omakit)
    app/          a thin Qt layer: lists, thumbnails
    core/         finds, dates and watches the photos (Rust, no Qt)
    tests/        qml/ for the interface, app/ for all of it with real files
    packaging/    PKGBUILD, desktop entry, icon, version

[docs/CONTRACT.md](docs/CONTRACT.md) says how the parts fit and what each may do.

The checkouts of `omakit` and `omafiles` have to be next to this one: the
interface is built on the first, and trash, undo and "open with" are the
second's core.

## Build and test

With Qt 6, cargo and g++ at hand:

    bin/build                      # gives build/omagallery
    cd packaging && makepkg        # gives a package

For a phone, in an ARM container (see `omakit/bin/container.sh`):

    bin/build-container [--test | --shots]

Every test but the core's, on this machine, with Qt's test module (`QMAKE` says
which Qt; also `interface`, `whole`, `shots` or `program` alone):

    bin/test

The core by itself:

    (cd core && cargo test)
    (cd core && cargo test --release -- --ignored --nocapture)   # 10,000 files, timed

## How it behaves

- It shows pictures and videos from the Pictures and Videos folders, wherever
  `user-dirs.dirs` says they are. Links inside them are not followed, and
  folders with a `.nomedia` file are left out.
- Videos have an icon and open in the default player. No frame is shown: that
  would mean running a video decoder on every file that arrives.
- Pictures are shown up to 64 MB: JPEG up to 220 megapixels, others up to 24.
  WebP and TIFF need `qt6-imageformats`; HEIC, AVIF and JPEG XL need `kimageformats`.
- Animated pictures stand still.
- Sharing needs LocalSend, as a package or a Flatpak. Without it the button is
  not there.
- Thumbnails of photos stay in `~/.cache/omagallery` until they are the oldest
  of too many, also when the photo is gone.
- It is not made the default for pictures. To do that yourself:
  `xdg-mime default org.omamobile.Gallery.desktop image/jpeg image/png`.

MIT. See LICENSE. The core uses `kamadak-exif` (BSD-2-Clause).
