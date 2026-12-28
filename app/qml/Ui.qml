// SPDX-License-Identifier: MIT
// Sizes, colours made from the theme's, and wording shared by all parts. Used through the id `ui` in AppUi.
import QtQuick
import QtQuick.Window

QtObject {
    id: ui
    readonly property real dpr: Math.max(1, Screen.devicePixelRatio)
    readonly property int target: 48
    readonly property int margin: 16
    readonly property int barHeight: Math.max(56, px(18) + 28)
    readonly property int rowHeight: Math.max(72, Math.ceil(px(15) * 1.4 + px(12.5) * 1.4) + 28)
    // A theme's `muted` is often too dark for small text, so details are the text colour, dimmed.
    readonly property color detail: Qt.tint(theme.background, Qt.rgba(theme.foreground.r, theme.foreground.g, theme.foreground.b, .72))
    // Tests replace this: a QML test cannot register an image provider.
    property var iconUrl: (name, color) => "image://icon/" + name + "?color=" + encodeURIComponent(hex(color))
    property var pictureUrl: id => "image://picture/" + id
    property var pageUrl: (id, n) => "image://page/" + id + "?n=" + n

    function px(size) { return Math.max(1, Math.round(size * theme.fontScale)) }
    function radius(w, h) { return Math.min(Math.max(0, theme.radius), w / 2, h / 2) }
    function hex(color) {
        const part = v => ("0" + Math.round(v * 255).toString(16)).slice(-2)
        const c = Qt.color(color)
        return "#" + part(c.r) + part(c.g) + part(c.b)
    }
    function items(n) { return n === 1 ? qsTr("1 item") : qsTr("%1 items").arg(n) }
    function bytes(n) {
        if (n < 1000) return n === 1 ? qsTr("1 byte") : qsTr("%1 bytes").arg(n)
        const units = ["kB", "MB", "GB", "TB", "PB"]
        let i = -1
        while (n >= 999.5 && i < units.length - 1) { n /= 1000; i++ }
        return n.toFixed(n < 10 ? 1 : 0) + " " + units[i]
    }
    // In English like all other words here, whatever the phone's locale. Unix seconds, or text that is already made for people.
    function date(value) {
        return typeof value === "number" ? new Date(value * 1000).toLocaleString(Qt.locale("en_GB"), "d MMM yyyy, HH:mm") : String(value)
    }
    // 0o644 as rw-r--r--; text is left alone.
    function mode(value) {
        if (typeof value !== "number") return String(value)
        let out = ""
        for (let i = 8; i >= 0; i--) out += (value >> i) & 1 ? "rwx"[(8 - i) % 3] : "-"
        return out
    }
}
