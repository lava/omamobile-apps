# Omafiles for other programs

Two things other programs ask of a file manager, both over D-Bus. The program
is one file with several faces, each a process of its own:

| start | what | lives |
| --- | --- | --- |
| `omafiles [FOLDER]` | the app | while its window is open |
| `omafiles --show items\|folders\|properties URI...` | the app, with something to show; a running one takes it over | the same |
| `omafiles --file-manager1` | `org.freedesktop.FileManager1`, "show in folder" | started by D-Bus, 20 s after its last call |
| `omafiles --portal` | `org.freedesktop.impl.portal.FileChooser`, for xdg-desktop-portal | started by D-Bus, stays; no window |
| `omafiles --pick` | one file dialog; only for `--portal` | until it is answered |

## Show in folder

The helper passes a call to the running Omafiles (`Show` of
`org.omamobile.Files.Show` at `/Show`), and `omamobile-launch app` brings its
window to the front. If none is running, `omamobile-launch cmd` starts one: on
an empty screen, and in a systemd scope of its own. Did D-Bus start the app
itself, its window would open on top of the calling app, and all that is opened
from it would be stopped with it.

The items are marked until one goes on. A missing one is named and its folder
shown, or the nearest folder that is left. One folder is shown: items elsewhere
are only counted. Other addresses than `file:` ones of this machine are passed over.

**Which file manager answers.** D-Bus takes the first service file for a name:
from `$XDG_DATA_HOME/dbus-1/services`, then from each of `$XDG_DATA_DIRS` in
turn, `/usr/local/share` before `/usr/share` by default. (dbus-daemon does so in
`tests/app/portal/run.sh`; dbus-broker by its source, `launcher.c`: "Ignoring
duplicate name".) So ours in `/usr/local/share` wins over Nautilus' in
`/usr/share`, which stays as it is. While Nautilus runs it owns the name and
answers itself; the helper never takes the name from it.

## File dialogs

`--portal` starts a `--pick` process for each request, writes the request to
its standard input and reads one line back. So the user's own Omafiles is never
touched, and a dialog that crashes takes nobody else's with it:

- a crash, a dialog that does not appear within 30 s, `Close`: response 2
- Cancel, Back at the first folder, the window closed: response 1
- the portal gone: its dialogs go. An app gone: the portal closes its dialogs
- the service gone: each dialog sees its input end and goes; the portal makes a failure of it
- `Close` counts only from whoever made the request; at most 8 dialogs at a time

There is no parent window, and `modal` is not used: Hyprland would let a dialog
with a parent float at a desktop's size. Without one it fills the screen of the
app that asks, by the rule for all windows (`hypr/phone.lua`). Its app id is
`org.omamobile.Files.Picker`, so Omafiles' icon never leads into a dialog.

Glob filters respect case, as the portal's documentation says. MIME filters go by
the name's ending, and by content where there is none. With `multiple` and
`directory` both set, one folder is returned.

## Install

`bin/install-phone` puts these below `/usr/local`:

    bin/omafiles
    share/applications/org.omamobile.Files.desktop
    share/applications/org.omamobile.Files.Picker.desktop
    share/icons/hicolor/scalable/apps/org.omamobile.Files.svg
    share/dbus-1/services/org.freedesktop.FileManager1.service
    share/dbus-1/services/org.freedesktop.impl.portal.desktop.omafiles.service
    share/xdg-desktop-portal/portals/omafiles.portal
    lib/systemd/user/omafiles-portal.service

The package puts them below `/usr`, but `org.freedesktop.FileManager1.service`
into `/usr/share/omafiles`: Nautilus has its own in `/usr/share`. Link it into
`~/.local/share/dbus-1/services` to use it.

Then the choice in `/etc/xdg/xdg-desktop-portal/hyprland-portals.conf`
(`docs/omamobile-portals.patch`, for omamobile-shell):

    org.freedesktop.impl.portal.FileChooser=omafiles;gnome;gtk

If `~/.config/xdg-desktop-portal/hyprland-portals.conf` exists, it is the one that
counts, and `omamobile-setup-user` never changes a line that is in it: make the
same change there. Then log in again, or:

    systemctl --user daemon-reload
    busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig
    systemctl --user restart xdg-desktop-portal.service

**Back to the GNOME/Nautilus dialog**: that one line again
`org.freedesktop.impl.portal.FileChooser=gnome;gtk`, and restart
`xdg-desktop-portal.service`. **Show in folder by Nautilus**: remove
`/usr/local/share/dbus-1/services/org.freedesktop.FileManager1.service` and reload D-Bus as above.
