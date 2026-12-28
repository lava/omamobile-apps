#!/bin/bash
# SPDX-License-Identifier: MIT
# bin/phone-guard against a pretend /sys, on this machine. No phone.
set -u
guard=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)/bin/phone-guard
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export PHONE_GUARD_SYS=$tmp/sys
passed=0 failed=0
fresh() {
    mkdir -p "$PHONE_GUARD_SYS"/class/thermal/thermal_zone{0,1,2} "$PHONE_GUARD_SYS/devices/system/cpu/cpufreq/policy0"
    echo "0 1 2 3" > "$PHONE_GUARD_SYS/devices/system/cpu/cpufreq/policy0/related_cpus"
    for z in 0 1 2; do heat $z 40000; done
    rm -f "$tmp/ran" "$tmp/child"
}
heat() { echo "$2" > "$PHONE_GUARD_SYS/class/thermal/thermal_zone$1/temp"; }
check() { if eval "$2"; then passed=$((passed + 1)); echo "ok   $1"; else failed=$((failed + 1)); echo "FAIL $1"; fi; }
run() { "$guard" "$@" 2> "$tmp/err"; }
# A command with a child of its own, as make has.
busy="sleep 60 & echo \$! > $tmp/child; wait"
gone() { sleep .2; ! kill -0 "$(cat "$tmp/child")" 2>/dev/null; }

fresh; run sh -c "exit 7"; check "gives the command's status" "[ $? = 7 ]"
fresh; run sh -c "taskset -pc \$\$ > $tmp/ran; nice >> $tmp/ran"
check "little cores, nice 15" "grep -q ': 0-3$' $tmp/ran && grep -qx 15 $tmp/ran"
fresh; heat 2 50001; run touch "$tmp/ran"; check "refuses a warm start" "[ $? = 75 ] && [ ! -e $tmp/ran ]"
fresh; rm "$PHONE_GUARD_SYS/class/thermal/thermal_zone1/temp"; run touch "$tmp/ran"
check "refuses without a sensor" "[ $? = 75 ] && [ ! -e $tmp/ran ]"
fresh; echo "0 1" > "$PHONE_GUARD_SYS/devices/system/cpu/cpufreq/policy0/related_cpus"; run touch "$tmp/ran"
check "refuses unknown cores" "[ $? = 75 ] && [ ! -e $tmp/ran ]"
for zone in 0 1 2; do
    fresh; (sleep 1; heat $zone 75000) & start=$(date +%s%N)
    run bash -c "$busy"; status=$?; took=$((($(date +%s%N) - start) / 1000000))
    check "stops at 75 C on zone $zone, children too (${took} ms, heat came at 1000)" "[ $status = 75 ] && [ $took -lt 2500 ] && gone"
done
fresh; (sleep 1; heat 0 90000) &
run timeout 60 bash -c "$busy"; check "stops what timeout runs, too" "[ $? = 75 ] && gone"
fresh; (sleep 1; echo rubbish > "$PHONE_GUARD_SYS/class/thermal/thermal_zone0/temp") &
run bash -c "$busy"; check "stops when a sensor fails" "[ $? = 75 ] && gone"
fresh; PHONE_GUARD_SECONDS=1 run bash -c "$busy"; check "stops when time is up" "[ $? = 75 ] && gone"
fresh; sleep 30 & other=$!
bash -c "'$guard' bash -c '$busy' 2>/dev/null; true" & connection=$!
sleep 1; kill -KILL $connection; wait $connection 2>/dev/null; sleep 1.5
check "stops when the connection dies" gone
check "touches nothing else" "kill -0 $other"
kill $other

# The scripts' way of sending a command, with this machine as the phone.
root=${guard%/bin/phone-guard}
. "$root/bin/phone.sh"
rm -rf -- "$control"
phone() { bash -c "$*"; }
fresh; work="$tmp/a dir"; mkdir "$work"
phone_guarded "cd '$work' &&
    export A='x y' && printf '%s|' \"\$A\" \"\$PWD\" > out" 2>/dev/null
check "a command arrives as written" "[ \"\$(cat '$work/out')\" = 'x y|$work|' ]"
phone_guarded "false; touch '$work/after'" 2>/dev/null
check "and stops at the first failure" "[ $? != 0 ] && [ ! -e '$work/after' ]"
echo "$passed passed, $failed failed"
[ $failed = 0 ]
