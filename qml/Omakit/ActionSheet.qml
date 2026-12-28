// SPDX-License-Identifier: MIT
// A sheet of actions given as [{key, label, glyph, danger?, on?, line?}]. `on` makes it a tick and keeps the sheet open.
import QtQuick

Sheet {
    id: sheet
    property var actions: []
    signal chosen(string key)
    Repeater {
        model: sheet.actions.filter(a => a)
        Column {
            id: slot
            required property var modelData
            width: parent.width
            Line { visible: !!slot.modelData.line }
            SheetRow {
                objectName: "action-" + slot.modelData.key
                text: slot.modelData.label
                glyph: slot.modelData.glyph || ""
                danger: !!slot.modelData.danger
                choice: slot.modelData.on !== undefined
                roundTick: !!slot.modelData.round
                checked: !!slot.modelData.on
                onTapped: sheet.chosen(slot.modelData.key)
            }
        }
    }
}
