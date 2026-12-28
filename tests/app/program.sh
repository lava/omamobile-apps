#!/bin/bash
# SPDX-License-Identifier: MIT
# On a session bus and in a home of its own: the finished program.
set -u
gallery=$1
case "$HOME" in /tmp/omagallery.*) ;; *) exit 2 ;; esac
fail() { echo "FAIL: $*"; kill "${first:-}" 2>/dev/null; exit 1; }
owned() { dbus-send --session --print-reply --dest=org.freedesktop.DBus / org.freedesktop.DBus.NameHasOwner string:org.omamobile.Gallery 2>/dev/null | grep -q true; }
"$gallery" --version | grep -q '^omagallery [0-9]' || fail version
"$gallery" a b 2>/dev/null && fail "two files accepted"
mkdir -p "$HOME/Pictures"
: > "$HOME/Pictures/some picture.jpg"
"$gallery" > "$HOME/log" 2>&1 &
first=$!
for _ in $(seq 100); do owned && break; sleep .1; done
owned || fail "no name on the bus: $(cat "$HOME/log")"
sleep 1
kill -0 $first || fail "it ended: $(cat "$HOME/log")"
timeout 20 "$gallery" "file://$HOME/Pictures/some%20picture.jpg" || fail "the second start did not hand over"
kill -0 $first || fail "the first one is gone"
kill $first
wait $first 2>/dev/null
[ -s "$HOME/log" ] && { echo "The program said:"; cat "$HOME/log"; }
echo "PASS: start, second start, version, usage"
