// SPDX-License-Identifier: MIT
// The whole interface, and what happens on Back. Needs app, stopwatch and theme in its context
// (docs/CONTRACT.md).
import QtQuick
import Omakit

FocusScope {
    id: shell
    signal leave
    property alias iconUrl: ui.iconUrl
    property int tab: 0
    property bool editing: false
    property bool addingTimer: false
    property string overlay              // one of the keys of `overlays`, or ""
    property var subject: null           // what the overlay is about
    property real now: app.now()
    property bool ringHidden: false
    // Opened by the service for a ringing alarm only: gone again when that is over.
    property bool onlyForRing: false
    readonly property var ringing: Array.from(app.state.ringing || []).filter(r => r.state === "ringing")
    readonly property var snoozed: Array.from(app.state.ringing || []).filter(r => r.state === "snoozed")
    readonly property bool ringShown: ringing.length > 0 && !ringHidden
    readonly property string ringingIds: ringing.map(r => r.id).join()

    Ui { id: ui }
    Words { id: words }

    onRingingIdsChanged: {
        ringHidden = false
        if (ringing.length > 0) { closeOverlay(); Qt.inputMethod.hide() }
        else ringOver()
    }
    function ringOver() {
        if (!onlyForRing || !app.connected || ringing.length > 0) return
        onlyForRing = false
        // Someone who hid the ringing and went on to something else is not thrown out.
        if (!editing && !addingTimer && !overlay && tab === 0) leave()
    }

    function back() {
        if (ringShown) ringHidden = true
        else if (overlay) closeOverlay()
        else if (editing) leaveEdit()
        else if (addingTimer) addingTimer = false
        else leave()
    }
    Shortcut { sequences: ["Escape", "Back"]; autoRepeat: false; onActivated: shell.back() }

    // Whole seconds while a timer is in sight, else often enough for "in 5 min".
    Timer {
        interval: shell.ringShown || (shell.tab === 1 && (app.state.timers || []).length > 0) ? 200 : 2000
        repeat: true; running: true
        onTriggered: shell.now = app.now()
    }
    Connections {
        target: app
        function onStateChanged() {
            shell.now = app.now()
            shell.ringOver()             // dismissed elsewhere before this was up
        }
        function onFailed(message) { toast.show(message, false) }
        function onSaved(reply) { shell.told(reply) }
    }

    // --- Doing things
    function ask(request) { app.request(request) }
    function told(reply) {
        const a = reply.alarm
        if (a && a.next && a.enabled) toast.show(qsTr("Rings in %1").arg(words.until(a.next.unix_ms - app.now())), false)
    }
    function editAlarm(alarm) {
        if (calm.running) return
        now = app.now()
        editing = true
        editor.item.begin(alarm)
        calm.restart()
    }
    function saveAlarm(alarm, what, sameTime) {
        const request = Object.assign({ op: alarm ? "edit" : "add" }, what)
        if (alarm) request.id = alarm.id
        // Untouched times are left out, or saving a label would switch the alarm on and forget a skip.
        if (sameTime) { delete request.time; delete request.days; delete request.date }
        editing = false
        dropKeyboard(); calm.restart()
        app.save(request)
    }
    property var removed: null
    function removeAlarm(alarm) {
        const text = Array.from(alarm.days).join(",") || "once"
        removed = { op: "add", time: alarm.time, label: alarm.label, sound: alarm.sound, vibrate: alarm.vibrate, snooze_minutes: alarm.snooze_minutes, enabled: alarm.enabled }
        if (alarm.date) removed.date = alarm.date; else removed.days = text
        editing = false
        ask({ op: "remove", id: alarm.id })
        toast.show(qsTr("Alarm deleted"), true)
        calm.restart()
    }
    function startTimer(length) { if (calm.running) return; addingTimer = false; calm.restart(); ask({ op: "timer", length: length }) }
    function leaveEdit() {
        if (!editor.item.alarm || !editor.item.changed) { editing = false; calm.restart(); return }
        show("confirm", { title: qsTr("Leave without saving?"), message: qsTr("Your changes to this alarm are lost."), accept: qsTr("Leave"), action: () => shell.editing = false })
    }
    function openTab(index) { if (index === tab) return; tab = index; now = app.now() }

    // --- Overlays
    function dropKeyboard() { shell.forceActiveFocus(); Qt.inputMethod.hide() }
    function show(name, about) { dropKeyboard(); subject = about || null; overlay = ""; overlay = name }
    function closeOverlay() {
        if (overlay === "sound" || overlay === "defaultSound") ask({ op: "sample" })
        overlay = ""; subject = null
        dropKeyboard(); calm.restart()
    }
    // Right after something closes, a second tap belongs to what was there before.
    Timer { id: calm; interval: 300 }

    Rectangle { anchors.fill: parent; color: theme.background }
    Item {
        id: page
        objectName: "page"
        anchors.fill: parent
        readonly property bool flat: height < 480
        readonly property bool canAdd: shell.tab === 0 ? app.connected : shell.tab === 1 && (app.state.timers || []).length > 0
        function addOne() { if (shell.tab === 0) shell.editAlarm(null); else { shell.addingTimer = true; calm.restart() } }
        Head {
            id: head
            width: parent.width
            title: [qsTr("Alarms"), qsTr("Timer"), qsTr("Stopwatch")][shell.tab]
            detail: {
                const next = app.state.next
                if (shell.tab !== 0) return ""
                return next && next.kind === "alarm" ? qsTr("Next in %1").arg(words.until(next.unix_ms - shell.now)) : ""
            }
            glyph: "more"; glyphText: qsTr("Settings")
            onTapped: shell.show("settings")
            glyph2: page.canAdd && page.flat ? "plus" : ""; glyph2Text: add.text
            onTapped2: page.addOne()
        }
        Loader {
            objectName: "tabPage"
            anchors { top: head.bottom; left: parent.left; right: parent.right; bottom: tabs.top }
            sourceComponent: [alarmsPage, timerPage, stopwatchPage][shell.tab]
        }
        Press {
            id: add
            objectName: "add"
            anchors { right: parent.right; rightMargin: 20; bottom: tabs.top; bottomMargin: 20 + (toast.visible ? toast.height + 12 : 0) }
            width: 60; height: 60
            visible: page.canAdd && !page.flat
            text: shell.tab === 0 ? qsTr("New alarm") : qsTr("New timer")
            background: Rectangle { color: theme.accent; radius: ui.radius(width, height); Rectangle { anchors.fill: parent; color: theme.pressed; radius: parent.radius; visible: add.lit } }
            contentItem: Item { Icon { anchors.centerIn: parent; name: "plus"; color: theme.onAccent } }
            onTapped: page.addOne()
        }
        Tabs {
            id: tabs
            objectName: "tabs"
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            current: shell.tab
            pages: [{ key: "alarms", label: qsTr("Alarms"), glyph: "alarm" }, { key: "timer", label: qsTr("Timer"), glyph: "timer" }, { key: "stopwatch", label: qsTr("Stopwatch"), glyph: "stopwatch" }]
            onChosen: index => shell.openTab(index)
        }
    }
    Loader {
        id: editor
        objectName: "editor"
        anchors.fill: parent
        visible: shell.editing
        sourceComponent: EditPage {}
    }
    Loader {
        objectName: "timerSetup"
        anchors.fill: parent
        active: shell.addingTimer
        sourceComponent: Item {
            Rectangle { anchors.fill: parent; color: theme.background }
            MouseArea { anchors.fill: parent }
            Head { id: top; width: parent.width; goesBack: true; title: qsTr("New timer") }
            TimerSetup { anchors { top: top.bottom; left: parent.left; right: parent.right; bottom: parent.bottom } onStart: length => shell.startTimer(length) }
        }
    }
    Toast {
        id: toast
        objectName: "toast"
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: (shell.editing || shell.addingTimer ? 92 : tabs.height) + 12 }
        width: Math.min(parent.width - 32, 480)
        onUndoTapped: if (shell.removed) { app.save(shell.removed); shell.removed = null }
    }

    readonly property var overlays: ({ settings: settings, label: naming, sound: sounds, snooze: snoozing, confirm: confirming, defaultSound: defaultSound, value: value, about: about })
    Loader { objectName: "overlay"; anchors.fill: parent; sourceComponent: shell.overlays[shell.overlay] || null }
    Loader {
        objectName: "ringLoader"
        anchors.fill: parent
        active: shell.ringShown
        sourceComponent: RingCard {
            objectName: "ringCard"
            ringing: shell.ringing; now: shell.now
            background: theme.background; foreground: theme.foreground; accent: theme.accent; inkOnAccent: theme.onAccent
            fontFamily: theme.fontFamily; fontScale: theme.fontScale; radius: theme.radius
            onSnooze: ids => ids.forEach(id => shell.ask({ op: "snooze", id: id }))
            onDismiss: ids => ids.forEach(id => shell.ask({ op: "dismiss", id: id }))
        }
    }

    Component { id: alarmsPage; AlarmsPage {} }
    Component { id: timerPage; TimerPage {} }
    Component { id: stopwatchPage; StopwatchPage {} }

    function soundValues(current) {
        const all = Array.from(app.sounds).map(s => ({ value: s.name, label: s.label }))
        return all.some(s => s.value === current) || !current ? all : [...all, { value: current, label: words.sound(current) }]
    }
    readonly property var minutes: [5, 9, 10, 15, 20, 30].map(m => ({ value: m, label: qsTr("%1 min").arg(m) }))
    function withCurrent(values, current, label) { return values.some(v => v.value === current) ? values : [{ value: current, label: label }, ...values] }

    Component { id: naming; LabelDialog { original: shell.subject ? shell.subject.label : ""; onGiven: text => editor.item.label = text } }
    Component {
        id: sounds
        ChoiceSheet {
            title: qsTr("Sound"); subtitle: qsTr("Tap to listen")
            current: shell.subject ? shell.subject.sound : ""
            values: shell.soundValues(current)
            onGiven: name => { editor.item.sound = name; shell.ask({ op: "sample", sound: name }) }
        }
    }
    Component {
        id: snoozing
        ChoiceSheet {
            title: qsTr("Snooze for")
            current: shell.subject ? shell.subject.snooze : 9
            values: shell.withCurrent(shell.minutes, current, qsTr("%1 min").arg(current))
            onGiven: m => { editor.item.snooze = m; shell.closeOverlay() }
        }
    }
    Component {
        id: confirming
        ConfirmDialog {
            title: shell.subject ? shell.subject.title : ""; message: shell.subject ? shell.subject.message : ""
            acceptText: shell.subject ? shell.subject.accept : ""; action: shell.subject ? shell.subject.action : null
        }
    }
    Component {
        id: settings
        Sheet {
            id: sheet
            readonly property var s: app.state.settings || ({})
            title: qsTr("Settings")
            function choose(key, title, values) { shell.show("value", { key: key, title: title, values: values }) }
            SheetRow { objectName: "set-volume"; glyph: "volume"; text: qsTr("Alarm volume"); detailText: qsTr("%1 %").arg(sheet.s.volume); onTapped: sheet.choose("volume", text, [20, 40, 60, 80, 100].map(v => ({ value: v, label: qsTr("%1 %").arg(v) }))) }
            SheetRow { objectName: "set-ramp"; glyph: "louder"; text: qsTr("Gets louder over"); detailText: sheet.s.ramp_seconds ? qsTr("%1 seconds").arg(sheet.s.ramp_seconds) : qsTr("Loud at once"); onTapped: sheet.choose("ramp_seconds", text, [0, 15, 30, 60, 120].map(v => ({ value: v, label: v ? qsTr("%1 seconds").arg(v) : qsTr("Loud at once") }))) }
            SheetRow { objectName: "set-ring"; glyph: "alarm"; text: qsTr("Gives up after"); detailText: qsTr("%1 min").arg(sheet.s.ring_minutes); onTapped: sheet.choose("ring_minutes", text, [5, 10, 20, 30, 60].map(v => ({ value: v, label: qsTr("%1 min").arg(v) }))) }
            SheetRow { objectName: "set-snooze"; glyph: "snooze"; text: qsTr("Snooze of new alarms"); detailText: qsTr("%1 min").arg(sheet.s.snooze_minutes); onTapped: sheet.choose("snooze_minutes", text, shell.minutes) }
            SheetRow { objectName: "set-sound"; glyph: "bell"; text: qsTr("Sound of new alarms"); detailText: words.sound(sheet.s.sound || ""); onTapped: shell.show("defaultSound") }
            Line {}
            SheetRow { objectName: "set-about"; glyph: "info"; text: qsTr("While the phone sleeps"); detailText: app.state.wakes_phone && app.state.wakes_phone.permitted ? qsTr("Alarms may wake it") : qsTr("Alarms cannot wake it"); onTapped: shell.show("about") }
        }
    }
    Component {
        id: value
        ChoiceSheet {
            readonly property var what: shell.subject || ({ key: "", title: "", values: [] })
            title: what.title
            current: (app.state.settings || ({}))[what.key]
            values: what.values
            onGiven: v => { const r = { op: "settings" }; r[what.key] = v; shell.ask(r); shell.show("settings") }
        }
    }
    Component {
        id: defaultSound
        ChoiceSheet {
            title: qsTr("Sound of new alarms"); subtitle: qsTr("Tap to listen")
            current: (app.state.settings || ({})).sound
            values: shell.soundValues(current)
            onGiven: name => { shell.ask({ op: "settings", sound: name }); shell.ask({ op: "sample", sound: name }) }
        }
    }
    Component {
        id: about
        Dialog {
            title: qsTr("While the phone sleeps")
            Txt {
                objectName: "wakeWords"; width: parent.width; wrapMode: Text.Wrap; color: ui.detail; lineHeight: 1.2
                text: (app.state.wakes_phone || {}).permitted ? qsTr("Alarms are also set in the phone's hardware clock, which can end its sleep.") : (app.state.wakes_phone || {}).why_not || qsTr("Not known.")
            }
            PushButton { objectName: "aboutOk"; width: parent.width; text: qsTr("OK"); onTapped: shell.closeOverlay() }
        }
    }
}
