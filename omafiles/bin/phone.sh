# SPDX-License-Identifier: MIT
# Sourced by the scripts that use a phone. Work happens in a directory of its
# own on the phone, which is removed on exit.
phone_host=${OMAFILES_PHONE:-benno@172.16.42.1}
control=$(mktemp -d)
ssh_options=(-o BatchMode=yes -o ConnectTimeout=6 -o StrictHostKeyChecking=no
             -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR
             -o ServerAliveInterval=5 -o ServerAliveCountMax=3
             -o ControlMaster=auto -o ControlPersist=60 -o "ControlPath=$control/s")
work=
phone() { ssh "${ssh_options[@]}" "$phone_host" "$@"; }
phone_close() {
    case "$work" in /tmp/omafiles.*) phone "rm -rf -- '$work'" || echo "Left behind on the phone: $work" >&2 ;; esac
    ssh "${ssh_options[@]}" -O exit "$phone_host" 2>/dev/null || true
    rm -rf -- "$control"
}
phone_open() {
    trap phone_close EXIT
    work=$(phone 'mktemp -d /tmp/omafiles.XXXXXXXX')
    case "$work" in /tmp/omafiles.*) ;; *) echo "No working directory on $phone_host" >&2; exit 1 ;; esac
}
# Anything that makes the phone work goes through here: see bin/phone-guard.
# Takes one script; its make runs one job.
phone_guarded() {
    phone "cat > '$work/phone-guard'" < "$root/bin/phone-guard"
    phone "bash '$work/phone-guard' bash -c $(printf %q "set -e; $1")"
}
# Everything the phone needs to compile; not the Rust build tree.
sync_sources() {
    tar -C "${OMAKIT:-$root/../omakit}" --exclude=./build --exclude=./.git -cf - . |
        phone "mkdir -p '$work/omakit' && tar -C '$work/omakit' -xf -"
    tar -C "$root" --exclude=./core/target --exclude=./build --exclude=./.git -cf - . |
        phone "mkdir -p '$work/src' && tar -C '$work/src' -xf -"
}
# A static library needs no linker for the phone, only its Rust target.
core_target=aarch64-unknown-linux-gnu
build_core() {
    nice -n 15 cargo build --release --locked --target "$core_target" -j "${OMAFILES_JOBS:-3}" \
        --manifest-path "$root/core/Cargo.toml"
}
sync_core() {
    phone "cat > '$work/libomafiles_core.a'" < "$root/core/target/$core_target/release/libomafiles_core.a"
}
