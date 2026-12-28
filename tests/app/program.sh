# SPDX-License-Identifier: MIT
# The built programs together, offscreen on a bus of their own, with a player that writes to a file.
#   bash program.sh DIR           DIR holds omalarmd, omalarm, app/omaclock and tests/app_tests
set -u
dir=$1 failed=0
mkdir -p "$TMPDIR/bin"
printf '#!/bin/sh\nexec cat > "$HOME/heard.raw"\n' > "$TMPDIR/bin/player"; chmod +x "$TMPDIR/bin/player"
export OMALARM_PLAYER="$TMPDIR/bin/player"
eval "$(dbus-daemon --session --fork --print-address=1 --print-pid=1 | { read -r a; read -r p; echo "export DBUS_SESSION_BUS_ADDRESS='$a'; bus=$p"; })"
export DBUS_SYSTEM_BUS_ADDRESS=unix:path=/nonexistent
"$dir/omalarmd" & service=$!
trap 'kill $service $bus 2>/dev/null' EXIT
ok() { if eval "$2"; then echo "ok $1"; else echo "NOT OK $1"; failed=1; fi; }
soon() { for _ in $(seq 100); do eval "$1" && return 0; sleep .2; done; return 1; }
owned() { dbus-send --session --print-reply --dest=org.freedesktop.DBus / org.freedesktop.DBus.NameHasOwner "string:$1" | grep -q "boolean $2"; }
ok "the service answers" 'soon "\"$dir/omalarm\" --json next >/dev/null 2>&1"'
ok "the app's C++" '"$dir/tests/app_tests"'

"$dir/app/omaclock" 2> "$HOME/app.err" & app=$!
ok "the app starts" 'soon "owned org.omamobile.Clock true"'
# It takes the name first and then loads, which is slow under emulation; handing over waits only 3 s.
ok "the app answers" 'dbus-send --session --print-reply --reply-timeout=60000 --dest=org.omamobile.Clock /Clock org.omamobile.Clock.Open string:alarms string: >/dev/null'
ok "a second start hands over" 'timeout 30 "$dir/app/omaclock"'
ok "and the first stays" 'kill -0 $app'
kill $app; wait $app 2>/dev/null
ok "QML has no complaints" '! grep -E "qrc:|Error|Cannot|undefined" "$HOME/app.err"'
[ ! -s "$HOME/app.err" ] || cat "$HOME/app.err"

# Started for something that rings, it leaves when that is over.
"$dir/omalarm" timer 1s --label Egg
ok "it rings" 'soon "\"$dir/omalarm\" list | grep -q RINGING"'
"$dir/app/omaclock" --ringing & app=$!
ok "the app starts for it" 'soon "owned org.omamobile.Clock true"'
sleep 3
ok "and stays while it rings" 'kill -0 $app 2>/dev/null'
"$dir/omalarm" dismiss
ok "and leaves" 'soon "! kill -0 $app 2>/dev/null"'
ok "something was played" '[ -s "$HOME/heard.raw" ]'
exit $failed
