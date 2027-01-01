// SPDX-License-Identifier: MIT
import QtQuick

Window {
    id: window
    width: 360; height: 800
    visible: true
    title: "Assistant"
    color: theme.background
    AppUi { anchors.fill: parent; focus: true; onLeave: window.close() }
}
