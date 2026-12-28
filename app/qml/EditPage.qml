// SPDX-License-Identifier: MIT
// One alarm, new or known. Nothing is changed until Save.
import QtQuick
import Omakit

Item {
    id: page
    property var alarm: null                         // null: a new one
    property string time: "07:00"
    property var days: []
    property string date                             // kept unless days are touched
    property string label
    property string sound: "dawn"
    property bool vibrate: true
    property int snooze: 9
    property string before
    readonly property string content: JSON.stringify([time, dayList(), date, label, sound, vibrate, snooze])
    readonly property bool changed: !alarm || content !== before
    readonly property bool wide: width > height && width >= 600
    function dayList() { return words.dayKeys.filter(d => days.includes(d)) }

    function begin(what) {
        alarm = what
        const s = app.state.settings || ({})
        time = what ? what.time : "07:00"
        days = what ? Array.from(what.days) : []
        date = what && what.date ? what.date : ""
        label = what ? what.label : ""
        sound = what ? what.sound : s.sound || "dawn"
        vibrate = what ? what.vibrate : true
        snooze = what ? what.snooze_minutes : s.snooze_minutes || 9
        before = content
        wheels.show(time.split(":").map(Number))
    }
    function flip(day) { date = ""; days = days.includes(day) ? days.filter(d => d !== day) : [...days, day] }
    // The next moment this would ring, for the line below the title. The service has the last word.
    readonly property string soon: {
        const [h, m] = time.split(":").map(Number)
        for (let i = 0; i < 9; i++) {
            const at = new Date(shell.now)
            at.setDate(at.getDate() + i); at.setHours(h, m, 0, 0)
            if (at.getTime() <= shell.now) continue
            const key = words.dayKeys[(at.getDay() + 6) % 7]
            if (!date && (days.length === 0 || days.includes(key))) return qsTr("Rings in %1").arg(words.until(at.getTime() - shell.now))
        }
        return date ? words.days({ date: date }) : ""
    }
    function save() {
        const what = { time: time, label: label.trim(), sound: sound, vibrate: vibrate, snooze_minutes: snooze }
        if (date) what.date = date
        else what.days = dayList().join(",") || "once"
        shell.saveAlarm(alarm, what, alarm && time === alarm.time && date === (alarm.date || "") && dayList().join() === Array.from(alarm.days).join())
    }

    Rectangle { anchors.fill: parent; color: theme.background }
    MouseArea { anchors.fill: parent }
    Head {
        id: head
        width: parent.width
        goesBack: true
        title: page.alarm ? qsTr("Alarm") : qsTr("New alarm")
        detail: page.soon
        glyph: page.alarm ? "trash" : ""; glyphText: qsTr("Delete")
        onTapped: shell.removeAlarm(page.alarm)
    }
    TimeWheels {
        id: wheels
        objectName: "timeWheels"
        anchors { top: head.bottom; topMargin: page.wide ? 0 : 8 }
        x: 16
        width: page.wide ? page.width * .42 - 24 : page.width - 32
        shown: page.height < 520 && !page.wide ? 1 : 3
        onPicked: page.time = values.map(words.two).join(":")
    }
    Flickable {
        objectName: "editOptions"
        anchors {
            left: page.wide ? wheels.right : parent.left; leftMargin: page.wide ? 16 : 0; right: parent.right
            top: page.wide ? head.bottom : wheels.bottom; topMargin: page.wide ? 0 : 12; bottom: foot.top
        }
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        contentHeight: options.implicitHeight + 16
        Column {
            id: options
            width: parent.width
            Grid {
                id: chips
                readonly property int cell: 48
                columns: parent.width >= 7 * cell + 16 ? 7 : 4
                anchors.horizontalCenter: parent.horizontalCenter
                Repeater {
                    model: words.dayKeys
                    Press {
                        id: chip
                        required property int index
                        required property string modelData
                        readonly property bool on: page.days.includes(modelData)
                        objectName: "day-" + modelData
                        width: chips.columns === 7 ? Math.min(64, Math.floor((options.width - 16) / 7)) : Math.floor((options.width - 24) / 4)
                        height: Math.max(48, ui.px(13) + 32)
                        text: words.dayNames[index]
                        onTapped: page.flip(modelData)
                        contentItem: Item {
                            Rectangle {
                                anchors { fill: parent; margins: 3 }
                                radius: ui.radius(width, height)
                                color: chip.on ? theme.accent : theme.surface
                                border.width: chip.on ? 0 : 1; border.color: chip.visualFocus ? theme.accent : theme.separator
                                Rectangle { anchors.fill: parent; radius: parent.radius; color: theme.pressed; visible: chip.lit }
                                Txt { anchors.centerIn: parent; text: chip.text; size: 13; color: chip.on ? theme.onAccent : theme.foreground; font.weight: chip.on ? Font.DemiBold : Font.Normal }
                            }
                        }
                        Accessible.role: Accessible.CheckBox
                        Accessible.checked: on
                    }
                }
            }
            Txt { objectName: "dayWords"; width: parent.width; topPadding: 6; bottomPadding: 8; horizontalAlignment: Text.AlignHCenter; text: words.days({ days: page.days, date: page.date }); size: 12.5; color: ui.detail }
            Line {}
            SheetRow { objectName: "labelRow"; glyph: "rename"; text: qsTr("Label"); detailText: page.label || qsTr("None"); onTapped: shell.show("label", page) }
            SheetRow { objectName: "soundRow"; glyph: "bell"; text: qsTr("Sound"); detailText: words.sound(page.sound); onTapped: shell.show("sound", page) }
            SheetRow { objectName: "vibrateRow"; glyph: "vibrate"; text: qsTr("Vibrate"); choice: true; checked: page.vibrate; onTapped: page.vibrate = !page.vibrate }
            SheetRow { objectName: "snoozeRow"; glyph: "snooze"; text: qsTr("Snooze for"); detailText: qsTr("%1 min").arg(page.snooze); onTapped: shell.show("snooze", page) }
            SheetRow {
                objectName: "skipRow"
                visible: !!page.alarm && page.alarm.enabled && page.alarm.days.length > 0
                glyph: "skip"; text: qsTr("Skip the next time")
                detailText: page.alarm && page.alarm.skipped ? page.alarm.skipped.text : ""
                choice: true; checked: !!page.alarm && !!page.alarm.skipped
                onTapped: shell.ask({ op: "skip_next", id: page.alarm.id, undo: checked })
            }
        }
    }
    Item {
        id: foot
        anchors { bottom: parent.bottom; right: parent.right }
        width: page.wide ? page.width - wheels.width - 32 : page.width
        height: save.height + 28
        Line {}
        PushButton {
            id: save
            objectName: "saveButton"
            x: 16; y: 12; width: parent.width - 32
            primary: true
            enabled: page.changed && !wheels.moving
            text: qsTr("Save")
            onTapped: page.save()
        }
    }
}
