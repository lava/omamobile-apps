// SPDX-License-Identifier: MIT
// Numbers on a wheel. Swipe to spin it, or tap a number to bring it to the middle.
import QtQuick
import Omakit

Item {
    id: wheel
    property int count: 60
    property int value: 0            // set it with `show`; reading is always right
    property int shown: 3
    property string unit
    readonly property bool moving: path.moving || path.flicking
    readonly property int rowHeight: Math.max(56, ui.px(40) + 16)
    signal picked
    function show(n) { path.currentIndex = n; path.positionViewAtIndex(n, PathView.Center); value = n }
    implicitHeight: rowHeight * shown
    clip: true

    Rectangle {
        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter }
        height: wheel.rowHeight
        color: theme.selection
        radius: ui.radius(width, height)
    }
    PathView {
        id: path
        objectName: "wheelPath"
        anchors.fill: parent
        model: wheel.count
        pathItemCount: wheel.shown + 2
        preferredHighlightBegin: .5; preferredHighlightEnd: .5
        highlightRangeMode: PathView.StrictlyEnforceRange
        highlightMoveDuration: 140
        snapMode: PathView.SnapToItem
        flickDeceleration: 500
        maximumFlickVelocity: 3000
        dragMargin: 0
        path: Path {
            startX: path.width / 2; startY: path.height / 2 - wheel.rowHeight * (wheel.shown + 2) / 2
            PathLine { x: path.width / 2; y: path.height / 2 + wheel.rowHeight * (wheel.shown + 2) / 2 }
        }
        onCurrentIndexChanged: if (currentIndex !== wheel.value) { wheel.value = currentIndex; wheel.picked() }
        // Not buttons in the delegates: PathView does not take a touch over from those to spin.
        TapHandler {
            property bool still: false
            gesturePolicy: TapHandler.DragThreshold
            onPressedChanged: if (pressed) still = !wheel.moving
            onTapped: point => {
                const rows = Math.round((point.position.y - wheel.height / 2) / wheel.rowHeight)
                if (!still || rows === 0) return
                const to = (path.currentIndex + rows + wheel.count) % wheel.count
                Qt.callLater(() => path.currentIndex = to)    // PathView still has its own to do for this touch
            }
        }
        delegate: Item {
            id: number
            required property int index
            readonly property bool current: PathView.isCurrentItem
            readonly property string text: String(index).padStart(2, "0")
            objectName: "number"
            width: path.width; height: wheel.rowHeight
            Txt {
                anchors.centerIn: parent
                text: number.text
                size: number.current ? 40 : 30
                color: number.current ? theme.foreground : ui.detail
                opacity: number.current ? 1 : .7
            }
        }
    }
    Accessible.role: Accessible.SpinBox
    Accessible.name: unit + " " + value
    Accessible.onIncreaseAction: path.incrementCurrentIndex()
    Accessible.onDecreaseAction: path.decrementCurrentIndex()
}
