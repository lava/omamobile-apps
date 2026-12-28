#!/bin/bash
# SPDX-License-Identifier: MIT
# Run by bin/test on a session bus of its own: the example, started twice.
set -u
hello=$1
fail() { echo "FAIL: $*"; kill "${first:-}" 2>/dev/null; exit 1; }
owned() { dbus-send --session --print-reply --dest=org.freedesktop.DBus / org.freedesktop.DBus.NameHasOwner string:org.omamobile.Hello 2>/dev/null | grep -q true; }
"$hello" > "$HOME/log" 2>&1 &
first=$!
for _ in $(seq 100); do owned && break; sleep .1; done
owned || fail "no name on the bus: $(cat "$HOME/log")"
sleep 1
timeout 20 "$hello" || fail "the second start did not hand over"
dbus-send --session --print-reply --dest=org.omamobile.Hello /Hello org.omamobile.Hello.Open string: string: >/dev/null || fail "no Open"
kill -0 $first || fail "the first one is gone"
kill $first
wait $first 2>/dev/null
[ -s "$HOME/log" ] && { echo "The program said:"; cat "$HOME/log"; exit 1; }
echo "PASS: start, second start"
