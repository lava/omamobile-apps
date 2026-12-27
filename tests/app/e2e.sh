#!/bin/bash
# SPDX-License-Identifier: MIT
# The whole app with the real core, offscreen, in a temporary home on the
# phone: list, create, copy with a conflict, move, rename, trash, undo,
# restore, delete, search, 10 000 files, quit in mid-copy. Then the program itself: start, second start, exit.
#   tests/app/e2e.sh [--sanitize] [--pictures DIR]     OMAFILES_PHONE=user@host
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
. "$root/bin/phone.sh"
flags= pictures=
while [ $# -gt 0 ]; do
    case "$1" in
        --sanitize) flags=SANITIZE=1 ;;
        --pictures) pictures=$2; shift ;;
        *) sed -n '3,6p' "$0" >&2; exit 2 ;;
    esac
    shift
done
build_core
phone_open
sync_sources
sync_core
phone_guarded "mkdir -p '$work/e2e' '$work/app' '$work/pictures' '$work/run/tmp' '$work/run/runtime' && chmod 700 '$work/run/runtime' &&
       cd '$work/e2e' && qmake6 'OMAFILES_CORE=$work/libomafiles_core.a' $flags '$work/src/tests/app/e2e/e2e.pro' >/dev/null && make -s -j1"
phone_guarded "cd '$work/app' && qmake6 'OMAFILES_CORE=$work/libomafiles_core.a' '$work/src/omafiles.pro' >/dev/null && make -s -j1"
# A clean environment: nothing of the real session leaks in.
cat <<'EOF' | phone "cat > '$work/clean'"
#!/bin/bash
# clean HOME-NAME COMMAND...
set -eu
work=$(dirname "$(realpath "$0")")
home=$work/$1; shift
mkdir -p "$home"/.config "$home"/.local/share "$home"/.local/state "$home"/.cache
touch "$home/.omafiles-test-home"
cd "$home"
exec env -i PATH=/usr/bin LANG=C.UTF-8 HOME="$home" TMPDIR="$work/run/tmp" XDG_RUNTIME_DIR="$work/run/runtime" \
    XDG_CONFIG_HOME="$home/.config" XDG_DATA_HOME="$home/.local/share" XDG_STATE_HOME="$home/.local/state" \
    XDG_CACHE_HOME="$home/.cache" XDG_DATA_DIRS=/usr/share QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software \
    E2E_PICTURES="$work/pictures" LSAN_OPTIONS=suppressions="$work/src/tests/app/lsan.supp" "$@"
EOF
status=0
phone_guarded "chmod +x '$work/clean' && '$work/clean' home timeout 300 '$work/e2e/e2e'" || status=1
if [ -n "$pictures" ]; then
    mkdir -p "$pictures"
    phone "tar -C '$work/pictures' -cf - ." | tar -C "$pictures" -xf -
fi
phone_guarded "'$work/clean' home2 timeout 120 dbus-run-session -- bash '$work/src/tests/app/e2e/program.sh' '$work/app/omafiles'" || status=1
[ $status = 0 ] && echo "e2e: PASS" || echo "e2e: FAIL"
exit $status
