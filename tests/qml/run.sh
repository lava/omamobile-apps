#!/bin/sh
# SPDX-License-Identifier: MIT
# Runs the interface tests, offscreen. With Qt here:   tests/qml/run.sh
# On a machine that has it, over ssh:                  OMAFILES_TEST_HOST=user@host tests/qml/run.sh
# Screenshots as well (PNG files into that folder):    OMAFILES_SHOTS=/some/dir tests/qml/run.sh
# Arguments go to qmltestrunner, for example a test:   tests/qml/run.sh Touch::test_tap_opens_once
# Nothing outside a temporary folder is written, here or there, and it is removed afterwards.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)

if [ -n "${OMAFILES_TEST_HOST:-}" ]; then
    ssh_="ssh -o BatchMode=yes -o ConnectTimeout=6 ${OMAFILES_SSH_OPTIONS:-}"
    away=$($ssh_ "$OMAFILES_TEST_HOST" 'mktemp -d /tmp/omafiles-qml.XXXXXX')
    case $away in /tmp/omafiles-qml.??????) ;; *) echo "odd folder: $away" >&2; exit 1 ;; esac
    trap '$ssh_ "$OMAFILES_TEST_HOST" "rm -rf $away"' EXIT INT TERM
    tar -C "$root" -cf - app/qml tests/qml | $ssh_ "$OMAFILES_TEST_HOST" "tar -C $away -xf - && mkdir $away/shots"
    args=
    for a in "$@"; do args="$args '$a'"; done
    code=0
    $ssh_ "$OMAFILES_TEST_HOST" "OMAFILES_SHOTS=${OMAFILES_SHOTS:+$away/shots} nice -n 15 sh $away/tests/qml/run.sh $args" || code=$?
    if [ -n "${OMAFILES_SHOTS:-}" ]; then
        mkdir -p "$OMAFILES_SHOTS"
        $ssh_ "$OMAFILES_TEST_HOST" "tar -C $away/shots -cf - ." | tar -C "$OMAFILES_SHOTS" -xf -
    fi
    exit $code
fi

runner=${QMLTESTRUNNER:-}
for c in /usr/lib/qt6/bin/qmltestrunner qmltestrunner6 qmltestrunner; do
    [ -n "$runner" ] || runner=$(command -v "$c" || true)
done
[ -n "$runner" ] || { echo "qmltestrunner not found (qt6-declarative)" >&2; exit 1; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM
mkdir -m 700 "$tmp/run"
cd "$tmp"
export HOME="$tmp" XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data" XDG_STATE_HOME="$tmp/state" XDG_CACHE_HOME="$tmp/cache" XDG_RUNTIME_DIR="$tmp/run"
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QML_XHR_ALLOW_FILE_READ=1 QT_IM_MODULE=none
unset WAYLAND_DISPLAY DISPLAY HYPRLAND_INSTANCE_SIGNATURE QT_IM_MODULES || true
code=0
if [ $# -gt 0 ]; then "$runner" -input "$here" "$@" || code=$?
else
    # At the same time, each to its own file. The limit is for a hang, not for a slow machine.
    pids=
    for f in "$here"/tst_*.qml; do
        timeout 600 "$runner" -input "$f" > "$tmp/$(basename "$f").log" 2>&1 & pids="$pids $!"
    done
    for p in $pids; do wait "$p" || code=$?; done
    cat "$tmp"/tst_*.log
fi
if [ -n "${OMAFILES_SHOTS:-}" ]; then
    mkdir -p "$OMAFILES_SHOTS"
    sed "s|@OUT@|$OMAFILES_SHOTS|" "$here/shots.qml" > "$here/tst_zz_shots.qml"
    timeout 120 "$runner" -input "$here/tst_zz_shots.qml" || code=$?
    rm -f "$here/tst_zz_shots.qml"
fi
exit $code
