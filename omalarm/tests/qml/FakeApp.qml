// SPDX-License-Identifier: MIT
// `app` without a service: a fixed state, and a list of what was asked for.
import QtQuick

QtObject {
    id: app
    property var state: ({})
    property bool connected: true
    property var sounds: [{ name: "dawn", label: "Dawn" }, { name: "bells", label: "Bells" }, { name: "marimba", label: "Marimba" }, { name: "beacon", label: "Beacon" }]
    property var calls: []
    property real clock: new Date(2026, 11, 28, 22, 10, 0).getTime()   // a Monday evening
    signal failed(string message)
    signal saved(var reply)
    function now() { return clock }
    function request(what) { calls.push(what) }
    function save(what) { calls.push(what); saved({ alarm: { enabled: true, next: moment(9 * 60 + 20) } }) }
    function count(op) { return calls.filter(c => c.op === op).length }
    function last() { return calls[calls.length - 1] }

    function moment(minutes) {
        const at = clock + minutes * 60000
        return { unix_ms: at, text: new Date(at).toLocaleString(Qt.locale("en_GB"), "ddd d MMM yyyy HH:mm") }
    }
    function alarm(id, time, days, label, more) {
        const minutes = ((Number(time.slice(0, 2)) * 60 + Number(time.slice(3)) - 22 * 60 - 10) + 1440) % 1440
        return Object.assign({ id: id, time: time, days: days, date: null, label: label, sound: "dawn", vibrate: true, snooze_minutes: 9, enabled: true, state: "waiting", next: moment(minutes), skipped: null, note: null }, more || {})
    }
    function timer(id, minutes, left, label, more) {
        return Object.assign({ id: id, label: label, length_ms: minutes * 60000, remaining_ms: left * 1000, state: "running", next: moment(left / 60) }, more || {})
    }
    function ring(id, label, more) { return Object.assign({ id: id, kind: "alarm", label: label, due: moment(0), snooze_minutes: 9, state: "ringing" }, more || {}) }
    function set(more) {
        state = Object.assign({ alarms: [], timers: [], ringing: [], missed: [], problems: [], next: null, wakes_phone: { permitted: true, why_not: null },
            settings: { volume: 80, ramp_seconds: 30, ring_minutes: 10, snooze_minutes: 9, sound: "dawn" } }, more || {})
    }
    readonly property var week: ["mon", "tue", "wed", "thu", "fri"]
    function usual() {
        const alarms = [
            alarm("a1", "06:45", week, "Work"),
            alarm("a2", "07:30", ["sat", "sun"], "", { enabled: false, next: null }),
            alarm("a3", "05:20", [], "Train to Hamburg, platform 7, do not forget the tickets", { date: "2026-12-30", next: moment(1870) }),
            alarm("a4", "09:00", ["mon", "wed", "fri"], "Medicine", { skipped: moment(650), next: moment(3530) }),
            alarm("a5", "21:55", [], "", { state: "snoozed", enabled: false, next: null })]
        set({ alarms: alarms, ringing: [ring("a5", "", { state: "snoozed", until: moment(6) })], next: Object.assign({ kind: "alarm", id: "a1" }, alarms[0].next) })
    }
    Component.onCompleted: usual()
}
