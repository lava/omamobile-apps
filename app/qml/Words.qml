// SPDX-License-Identifier: MIT
// How times, days and lengths are written. Used through the id `words` in AppUi.
import QtQuick

QtObject {
    readonly property var dayKeys: ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
    readonly property var dayNames: [qsTr("Mon"), qsTr("Tue"), qsTr("Wed"), qsTr("Thu"), qsTr("Fri"), qsTr("Sat"), qsTr("Sun")]
    function two(n) { return String(n).padStart(2, "0") }
    function days(alarm) {
        if (alarm.date) return new Date(alarm.date + "T12:00:00").toLocaleString(Qt.locale("en_GB"), "ddd d MMM yyyy")
        const on = dayKeys.map(k => (alarm.days || []).includes(k)), n = on.filter(d => d).length
        if (n === 0) return qsTr("Once")
        if (n === 7) return qsTr("Every day")
        if (n === 2 && on[5] && on[6]) return qsTr("Weekend")
        const first = on.indexOf(true), last = on.lastIndexOf(true)
        if (n > 2 && last - first + 1 === n) return dayNames[first] + "–" + dayNames[last]
        return dayNames.filter((d, i) => on[i]).join(", ")
    }
    // To the full minute above: "in 1 min" until it rings.
    function until(ms) {
        const minutes = Math.max(1, Math.ceil(ms / 60000)), d = Math.floor(minutes / 1440), h = Math.floor(minutes / 60) % 24, m = minutes % 60
        const parts = []
        if (d) parts.push(d === 1 ? qsTr("1 day") : qsTr("%1 days").arg(d))
        if (h) parts.push(qsTr("%1 h").arg(h))
        if (m && d < 2) parts.push(qsTr("%1 min").arg(m))
        return parts.join(" ")
    }
    function countdown(ms) {
        const s = Math.max(0, Math.ceil(ms / 1000)), h = Math.floor(s / 3600)
        return (h ? h + ":" + two(Math.floor(s / 60) % 60) : Math.floor(s / 60)) + ":" + two(s % 60)
    }
    function length(ms) {
        const s = Math.round(ms / 1000), h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60
        return [h ? qsTr("%1 h").arg(h) : "", m ? qsTr("%1 min").arg(m) : "", s % 60 ? qsTr("%1 s").arg(s % 60) : ""].filter(p => p).join(" ")
    }
    function lap(ms) {
        const c = Math.floor(ms / 10), s = Math.floor(c / 100), h = Math.floor(s / 3600)
        return (h ? h + ":" : "") + two(Math.floor(s / 60) % 60) + ":" + two(s % 60) + "." + two(c % 100)
    }
    function sound(name) {
        const known = app.sounds.find(s => s.name === name)
        return known ? known.label : String(name).split("/").pop()
    }
}
