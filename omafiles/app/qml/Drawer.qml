// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Shade {
    id: drawer
    onDismissed: shell.closeOverlay()
    // The trash stays in reach at the bottom, however long the list gets.
    readonly property var places: (app.places || []).filter(p => p.kind !== "trash")
    readonly property var trash: (app.places || []).find(p => p.kind === "trash") || null
    Rectangle {
        id: panel
        objectName: "panel"
        width: Math.min(drawer.width - 56, 320); height: parent.height
        property real away
        x: -width * away
        NumberAnimation on away { from: 1; to: 0; duration: 130; easing.type: Easing.OutCubic }
        color: theme.background
        MouseArea { anchors.fill: parent }
        Rectangle { anchors.fill: parent; color: theme.raised }
        Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: theme.separator }
        Txt { id: head; x: 20; height: ui.barHeight; verticalAlignment: Text.AlignVCenter; text: qsTr("Places"); size: 18; font.weight: Font.DemiBold }
        Column {
            id: bin
            anchors { bottom: parent.bottom; left: parent.left; right: parent.right; rightMargin: 1 }
            visible: !!drawer.trash
            height: visible ? implicitHeight : 0
            bottomPadding: 8
            Line {}
            Item { width: 1; height: 8 }
            SheetRow {
                objectName: "place"
                text: drawer.trash ? drawer.trash.label : ""
                glyph: "trash"
                current: app.inTrash
                onTapped: { const id = drawer.trash.id; shell.closeOverlay(); shell.go(id) }
            }
        }
        ListView {
            objectName: "placeList"
            anchors { fill: parent; topMargin: head.height; rightMargin: 1; bottomMargin: bin.height }
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            bottomMargin: 16
            model: drawer.places
            delegate: Column {
                id: place
                required property var modelData
                required property int index
                readonly property string group: groupOf(modelData.kind)
                readonly property var disk: modelData.total > 0 && modelData.free !== undefined ? modelData : null
                function groupOf(kind) { return kind === "drive" || kind === "root" ? "drives" : kind === "bookmark" ? kind : "places" }
                width: ListView.view.width
                Item { width: 1; height: 8; visible: line.visible }
                Line { id: line; visible: place.index > 0 && place.groupOf(drawer.places[place.index - 1].kind) !== place.group }
                Item { width: 1; height: 8; visible: line.visible }
                SheetRow {
                    objectName: "place"
                    text: place.modelData.label
                    glyph: place.modelData.kind
                    detailText: place.disk ? qsTr("%1 free of %2").arg(ui.bytes(place.disk.free)).arg(ui.bytes(place.disk.total)) : ""
                    current: place.modelData.id === app.dir
                    onTapped: { const id = place.modelData.id; shell.closeOverlay(); shell.go(id) }
                }
                Item {
                    width: 1; height: place.disk ? 12 : 0
                    visible: !!place.disk
                    Busy { x: 64; width: place.width - 84; fraction: place.disk ? 1 - place.disk.free / place.disk.total : 0 }
                }
            }
        }
    }
}
