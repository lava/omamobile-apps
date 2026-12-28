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
        delegate: Press {
            id: number
            required property int index
            readonly property bool current: PathView.isCurrentItem
            objectName: "number"
            width: path.width; height: wheel.rowHeight
            text: String(index).padStart(2, "0")
            onTapped: path.currentIndex = index
            contentItem: Txt {
                text: number.text
                size: number.current ? 40 : 30
                color: number.current ? theme.foreground : ui.detail
                opacity: number.current ? 1 : .7
                horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
            }
            Accessible.name: number.text + " " + wheel.unit
        }
    }
}
