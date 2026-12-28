# SPDX-License-Identifier: MIT
# Sourced by an app's bin/build-container: builds and tests for a phone in an
# Arch Linux ARM container under emulation. The phone does nothing.
#   root=...                      the app's checkout; seen as /src, read only
#   . "$root/../omakit/bin/container.sh"
#   make_in app hello.pro         qmake and make in build/arm64/app, seen as /w/app
#   run_in NAME 'COMMAND'         in an empty home that goes away; output in build/arm64/NAME.log
#                                 (home_name=hello before sourcing: it is /tmp/hello.XXXXXXXX)
#   box COMMAND...                anything else
# The kit is /omakit, next to /src as it is next to the app here.
# OMAKIT_IMAGE is an arm64 Arch image with gcc, make and qt6-base, -declarative,
# -svg and -wayland, no newer than the phone's.
kit=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
image=${OMAKIT_IMAGE:-omafiles-build:latest} jobs=${OMAKIT_JOBS:-5}
mkdir -p "$root/build/arm64"
box() {
    nice -n 10 docker run --rm --init --network none --platform linux/arm64 --cpus "$jobs" -u "$(id -u):$(id -g)" \
        -v "$root:/src:ro" -v "$kit:/omakit:ro" -v "$root/build/arm64:/w" -w /w "$image" "$@"
}
make_in() { # DIR PROJECT [QMAKE ARGUMENTS]
    local dir=$1 project=$2
    shift 2
    box sh -ec 'mkdir -p "/w/$1"; cd "/w/$1"; project=$2 jobs=$3; shift 3; qmake6 "$@" "/src/$project" >/dev/null; make -s -j"$jobs"' \
        make_in "$dir" "$project" "$jobs" "$@"
}
clean='h=$(mktemp -d /tmp/@.XXXXXXXX); mkdir -p -m 700 $h/run $h/tmp $h/.config $h/.local/share $h/.local/state $h/.cache; cd $h
export HOME=$h TMPDIR=$h/tmp XDG_RUNTIME_DIR=$h/run XDG_CONFIG_HOME=$h/.config XDG_DATA_HOME=$h/.local/share XDG_STATE_HOME=$h/.local/state XDG_CACHE_HOME=$h/.cache XDG_DATA_DIRS=/usr/share LANG=C.UTF-8 QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software'
clean=${clean/@/${home_name:-omakit}}
run_in() { # NAME COMMAND
    if box bash -c "$clean; $2" > "$root/build/arm64/$1.log" 2>&1; then echo "PASS $1"; else echo "FAIL $1: build/arm64/$1.log"; return 1; fi
}
