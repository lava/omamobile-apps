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
kit=${OMAKIT:-$root/../omakit}

if [ -n "${OMAFILES_TEST_HOST:-}" ]; then
    ssh_="ssh -o BatchMode=yes -o ConnectTimeout=6 ${OMAFILES_SSH_OPTIONS:-}"
    away=$($ssh_ "$OMAFILES_TEST_HOST" 'mktemp -d /tmp/omafiles-qml.XXXXXX')
    case $away in /tmp/omafiles-qml.??????) ;; *) echo "odd folder: $away" >&2; exit 1 ;; esac
    trap '$ssh_ "$OMAFILES_TEST_HOST" "rm -rf $away"' EXIT INT TERM
    $ssh_ "$OMAFILES_TEST_HOST" "mkdir $away/shots $away/omafiles $away/omakit"
    tar -C "$root" -cf - app/qml tests/qml | $ssh_ "$OMAFILES_TEST_HOST" "tar -C $away/omafiles -xf -"
    tar -C "$kit" -cf - bin qml | $ssh_ "$OMAFILES_TEST_HOST" "tar -C $away/omakit -xf -"
    args=
    for a in "$@"; do args="$args '$a'"; done
    code=0
    $ssh_ "$OMAFILES_TEST_HOST" "OMAFILES_SHOTS=${OMAFILES_SHOTS:+$away/shots} nice -n 15 sh $away/omafiles/tests/qml/run.sh $args" || code=$?
    if [ -n "${OMAFILES_SHOTS:-}" ]; then
        mkdir -p "$OMAFILES_SHOTS"
        $ssh_ "$OMAFILES_TEST_HOST" "tar -C $away/shots -cf - ." | tar -C "$OMAFILES_SHOTS" -xf -
    fi
    exit $code
fi

OMAKIT_SHOTS=${OMAFILES_SHOTS:-} exec sh "$kit/bin/qml-tests" "$here" "$@"
