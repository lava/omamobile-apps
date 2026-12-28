#!/bin/bash
# SPDX-License-Identifier: MIT
# Show in folder and the file dialogs, in a pretend home and on private buses only.
#   run.sh PORTAL_TESTS
set -u
tests=$1 here=$(cd "$(dirname "$0")" && pwd) status=0
packaging=$here/../../../packaging
[ -e "$HOME/.omafiles-test-home" ] || { echo "Not in a pretend home." >&2; exit 2; }
dbus-run-session -- "$tests" || status=1

# Which FileManager1 D-Bus starts: the user's own, then /usr/local, then /usr, whoever installed what when.
mkdir -p "$HOME/dirs"
for place in user local usr; do
    mkdir -p "$HOME/dirs/$place/dbus-1/services"
    printf '#!/bin/sh\necho %s >> "%s/started"\n' "$place" "$HOME" > "$HOME/dirs/$place/start"
    chmod +x "$HOME/dirs/$place/start"
    printf '[D-BUS Service]\nName=org.freedesktop.FileManager1\nExec=%s/dirs/%s/start\n' "$HOME" "$place" \
        > "$HOME/dirs/$place/dbus-1/services/$([ $place = usr ] && echo org.gnome.Nautilus.FileManager1 || echo org.freedesktop.FileManager1).service"
done
first() { # EXPECTED
    : > "$HOME/started"
    XDG_DATA_HOME=$HOME/dirs/user XDG_DATA_DIRS=$HOME/dirs/local:$HOME/dirs/usr dbus-run-session -- dbus-send --session --print-reply \
        --dest=org.freedesktop.FileManager1 /org/freedesktop/FileManager1 org.freedesktop.FileManager1.ShowItems array:string: string: >/dev/null 2>&1
    if [ "$(cat "$HOME/started")" = "$1" ]; then echo "PASS   : precedence, $1"; else echo "FAIL!  : precedence, $1: $(cat "$HOME/started")"; status=1; fi
}
first user
rm -r "$HOME/dirs/user/dbus-1"; first local
rm -r "$HOME/dirs/local/dbus-1"; first usr

if [ ! -x /usr/lib/xdg-desktop-portal ]; then echo "SKIP   : xdg-desktop-portal is not here"; exit $status; fi
# Installed as on the phone, but below the pretend home.
share=$HOME/local/share
mkdir -p "$share/dbus-1/services" "$share/xdg-desktop-portal/portals" "$XDG_CONFIG_HOME/xdg-desktop-portal"
cp "$packaging/omafiles.portal" "$share/xdg-desktop-portal/portals/"
sed "s|/usr/local/bin/omafiles|$tests|" "$packaging/org.freedesktop.impl.portal.desktop.omafiles.service" \
    > "$share/dbus-1/services/org.freedesktop.impl.portal.desktop.omafiles.service"
printf '[preferred]\ndefault=none\norg.freedesktop.impl.portal.FileChooser=omafiles;gnome;gtk\n' > "$XDG_CONFIG_HOME/xdg-desktop-portal/hyprland-portals.conf"
XDG_CURRENT_DESKTOP=Hyprland XDG_DATA_DIRS=$share:/usr/share dbus-run-session -- "$tests" --frontend || status=1
exit $status
