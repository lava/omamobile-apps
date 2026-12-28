// SPDX-License-Identifier: MIT
// The base of every button. Use `tapped`, not `clicked`: a finger that wandered is a swipe and does nothing,
// and the pressed look comes after a moment so that a scroll that starts here never flashes.
import QtQuick
import QtQuick.Templates as T

T.AbstractButton {
    id: control
    property bool lit: false
    property bool wandered: false
    property real startX: 0
    property real startY: 0
    signal tapped

    function follow() {
        if (down && Math.hypot(pressX - startX, pressY - startY) > 14) { wandered = true; lit = false; delay.stop() }
    }
    implicitWidth: ui.target
    implicitHeight: ui.target
    hoverEnabled: false
    focusPolicy: Qt.TabFocus
    onPressed: { startX = pressX; startY = pressY; wandered = false }
    onPressXChanged: follow()
    onPressYChanged: follow()
    onDownChanged: if (down) delay.restart(); else { delay.stop(); lit = false }
    onClicked: if (!wandered) tapped()

    Timer { id: delay; interval: 80; onTriggered: control.lit = control.down && !control.wandered }
}
