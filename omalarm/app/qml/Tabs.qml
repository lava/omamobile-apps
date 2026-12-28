// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Item {
    id: tabs
    property int current: 0
    property var pages: []
    signal chosen(int index)
    // Kept off the lowest edge, which belongs to the system's swipe.
    implicitHeight: row.height + 12
    Rectangle { anchors.fill: parent; color: theme.raised }
    Line {}
    Row {
        id: row
        x: 12; width: parent.width - 24
        height: Math.max(60, 24 + ui.px(12) * 1.4 + 16)
        Repeater {
            model: tabs.pages
            Press {
                id: tab
                required property int index
                required property var modelData
                readonly property bool current: index === tabs.current
                objectName: "tab-" + modelData.key
                width: row.width / tabs.pages.length; height: row.height
                text: modelData.label
                onTapped: tabs.chosen(index)
                background: Rectangle { color: tab.lit ? theme.pressed : "transparent"; border.width: tab.visualFocus ? 1 : 0; border.color: theme.accent }
                contentItem: Item {
                    Icon { id: picture; anchors.horizontalCenter: parent.horizontalCenter; y: 8; name: tab.modelData.glyph; color: tab.current ? theme.accent : ui.detail }
                    Txt { anchors { top: picture.bottom; topMargin: 3; horizontalCenter: parent.horizontalCenter } text: tab.text; size: 12; color: tab.current ? theme.accent : ui.detail; font.weight: tab.current ? Font.DemiBold : Font.Normal }
                    Rectangle { anchors.horizontalCenter: parent.horizontalCenter; width: 40; height: 3; color: theme.accent; visible: tab.current }
                }
                Accessible.role: Accessible.PageTab
                Accessible.selected: current
            }
        }
    }
}
