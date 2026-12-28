// SPDX-License-Identifier: MIT
// Two or three wheels side by side with a word above each.
import QtQuick
import Omakit

Item {
    id: wheels
    property var counts: [24, 60]
    property var units: []
    property int shown: 3
    readonly property var values: { const out = []; for (let i = 0; i < all.count; i++) out.push(all.itemAt(i) ? all.itemAt(i).wheel.value : 0); return out }
    readonly property bool moving: { for (let i = 0; i < all.count; i++) if (all.itemAt(i) && all.itemAt(i).wheel.moving) return true; return false }
    signal picked
    function show(numbers) { numbers.forEach((n, i) => all.itemAt(i).wheel.show(n)) }
    implicitHeight: row.height
    Row {
        id: row
        anchors.horizontalCenter: parent.horizontalCenter
        spacing: 12
        Repeater {
            id: all
            model: wheels.counts
            Column {
                id: slot
                required property int index
                required property var modelData
                readonly property alias wheel: wheel
                spacing: 6
                width: Math.min(120, (wheels.width - 12 * (wheels.counts.length - 1)) / wheels.counts.length)
                Txt { visible: text !== ""; width: parent.width; horizontalAlignment: Text.AlignHCenter; text: wheels.units[slot.index] || ""; size: 12.5; color: ui.detail }
                Wheel {
                    id: wheel
                    objectName: "wheel" + slot.index
                    width: parent.width
                    count: slot.modelData; shown: wheels.shown
                    unit: wheels.units[slot.index] || ""
                    onPicked: wheels.picked()
                }
            }
        }
    }
}
