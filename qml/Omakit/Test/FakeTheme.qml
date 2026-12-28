// SPDX-License-Identifier: MIT
import QtQuick

// `theme` for tests, with the names of src/theme.h.
QtObject {
    property bool light: false
    readonly property color background: light ? "#eff1f5" : "#1a1b26"
    readonly property color foreground: light ? "#4c4f69" : "#a9b1d6"
    readonly property color accent: light ? "#8839ef" : "#ad8ee6"
    readonly property color folder: light ? "#df8e1d" : "#e0af68"
    readonly property color muted: light ? "#9ca0b0" : "#414868"
    readonly property color error: light ? "#d20f39" : "#f7768e"
    readonly property color surface: Qt.rgba(foreground.r, foreground.g, foreground.b, .06)
    readonly property color raised: light ? "#e6e9ef" : "#24283b"
    readonly property color separator: Qt.rgba(foreground.r, foreground.g, foreground.b, .16)
    readonly property color scrim: Qt.rgba(background.r, background.g, background.b, .5)
    readonly property color selection: Qt.rgba(accent.r, accent.g, accent.b, .22)
    readonly property color pressed: Qt.rgba(foreground.r, foreground.g, foreground.b, .18)
    // QML would take a binding on this name for a signal handler, so it is set by hand.
    property color onAccent
    function ink() { onAccent = light ? "#ffffff" : "#1a1b26" }
    onLightChanged: ink()
    Component.onCompleted: ink()
    property string fontFamily: "monospace"
    property real fontScale: 1
    property real radius: 0
}
