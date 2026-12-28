// SPDX-License-Identifier: MIT
// All touch behaviour of a file, for rows and tiles alike:
//   a swipe, in any direction, does nothing here (the list scrolls);
//   a tap opens, or toggles while something is selected;
//   a long press selects, and is taken back if the same touch goes on to swipe.
import QtQuick
import Omakit

MouseArea {
    id: touch
    required property Item entry
    property bool lit: false
    property bool wandered: false
    property bool held: false
    property bool before: false
    property string heldId
    property point start
    // Lets the interface name a selected file later (rename needs it), as `files` has no lookup by id.
    readonly property string chosenId: entry.selected ? entry.fileId : ""
    onChosenIdChanged: if (chosenId) shell.remember(entry)

    function reset() { delay.stop(); lit = false }
    function takeBack() {
        if (held) { held = false; selection.set(heldId, before) }
        wandered = true
        reset()
    }
    pressAndHoldInterval: 500
    onPressed: mouse => { start = Qt.point(mouse.x, mouse.y); wandered = false; held = false; delay.restart() }
    onPositionChanged: mouse => {
        if (!wandered && Math.hypot(mouse.x - start.x, mouse.y - start.y) > 10) takeBack()
    }
    onReleased: reset()
    onCanceled: takeBack()
    onPressAndHold: {
        if (wandered) return
        if (shell.picking) { wandered = true; reset(); shell.showEntry(entry); return }
        heldId = entry.fileId; before = entry.selected; held = true
        reset()
        shell.remember(entry)
        selection.set(heldId, true)
    }
    onClicked: if (!wandered && !held) shell.tapEntry(entry)

    Timer { id: delay; interval: 90; onTriggered: touch.lit = touch.pressed && !touch.wandered }

    Accessible.role: Accessible.ListItem
    Accessible.name: entry.name
    Accessible.description: entry.detail
    Accessible.selected: entry.selected
    Accessible.onPressAction: shell.tapEntry(entry)
}
