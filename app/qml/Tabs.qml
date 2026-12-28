// SPDX-License-Identifier: MIT
// Photos and Albums, at the bottom where a thumb is.
import QtQuick
import Omakit

Rectangle {
    id: tabs
    readonly property bool flat: shell.flat
    height: flat ? 52 : Math.max(68, 24 + ui.px(12.5) * 1.4 + 24)
    color: theme.surface
    Line {}
    Row {
        anchors.fill: parent
        Repeater {
            model: [{ key: "photos", label: qsTr("Photos"), glyph: "pictures" }, { key: "albums", label: qsTr("Albums"), glyph: "folder" }]
            Press {
                id: tab
                required property var modelData
                readonly property bool current: shell.tab === modelData.key
                readonly property color ink: current ? theme.accent : ui.detail
                objectName: "tab-" + modelData.key
                width: tabs.width / 2; height: tabs.height
                text: modelData.label
                Accessible.role: Accessible.PageTab
                Accessible.selected: current
                background: Rectangle { color: tab.lit ? theme.pressed : "transparent" }
                contentItem: Item {
                    Icon { id: icon; name: tab.modelData.glyph; color: tab.ink; x: tabs.flat ? (parent.width - width - label.width - 10) / 2 : (parent.width - width) / 2; y: tabs.flat ? (parent.height - height) / 2 : (parent.height - height - label.height - 4) / 2 }
                    Txt { id: label; text: tab.text; size: 12.5; color: tab.ink; x: tabs.flat ? icon.x + icon.width + 10 : (parent.width - width) / 2; y: tabs.flat ? (parent.height - height) / 2 : icon.y + icon.height + 4 }
                }
                onTapped: if (!current) shell.go(modelData.key); else shell.page.toTop()
            }
        }
    }
}
