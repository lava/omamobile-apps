#!/bin/bash
# SPDX-License-Identifier: MIT
# Run by e2e.sh on a session bus of its own: the finished program.
set -u
omafiles=$1
[ -e "$HOME/.omafiles-test-home" ] || exit 2
fail() { echo "FAIL: $*"; kill "${first:-}" 2>/dev/null; exit 1; }
owned() { dbus-send --session --print-reply --dest=org.freedesktop.DBus / org.freedesktop.DBus.NameHasOwner string:org.omamobile.Files 2>/dev/null | grep -q true; }
"$omafiles" --version | grep -q '^omafiles [0-9]' || fail version
"$omafiles" a b 2>/dev/null && fail "two folders accepted"
mkdir -p "$HOME/some folder"
"$omafiles" "file://$HOME/some%20folder" > "$HOME/log" 2>&1 &
first=$!
for _ in $(seq 50); do owned && break; sleep .1; done
owned || fail "no name on the bus: $(cat "$HOME/log")"
sleep 1
kill -0 $first || fail "it ended: $(cat "$HOME/log")"
timeout 5 "$omafiles" "$HOME" || fail "the second start did not hand over"
kill -0 $first || fail "the first one is gone"
kill $first
wait $first 2>/dev/null
[ -s "$HOME/log" ] && { echo "The program said:"; cat "$HOME/log"; }
echo "PASS: start, second start, version, usage"
