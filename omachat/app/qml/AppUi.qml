// SPDX-License-Identifier: MIT
import QtQuick
import Omakit
import "words.js" as Words

FocusScope {
    id: shell
    signal leave
    property alias iconUrl: ui.iconUrl // for tests
    property Component overlay: null
    property var models: []
    property string current: ""   // the model that is loaded
    property string wanted: ""    // the one that is on its way
    property string status: qsTr("Starting")
    property bool busy: true
    property bool answering: false
    property var question: ({})
    readonly property var chosen: models.find(m => m.id === (wanted || current)) || null
    readonly property bool canSend: !busy && current !== "" && input.text.trim() !== ""

    // However a question is closed, it is answered: the assistant waits for that.
    function closeOverlay() { if (question.title) answer(false); else overlay = null }
    function back() {
        if (overlay) closeOverlay()
        else leave()
    }
    function add(kind, head, body) {
        talk.append({ kind: kind, head: head, body: body })
        list.follow()
    }
    function load(id) {
        if (question.title) answer(false)
        wanted = id; busy = true
        bridge.send({ do: "load", model: id })
    }
    function send() {
        if (!canSend) return
        const text = input.text.trim()
        input.clear()
        add("user", "", text)
        list.stick = true; list.follow()
        busy = true; answering = true; status = qsTr("Reading")
        bridge.send({ do: "ask", text: text })
    }
    function answer(yes) {
        question = {}
        overlay = null
        bridge.send({ do: "answer", yes: yes })
    }
    function take(m) {
        switch (m.event) {
        case "models": {
            models = m.models
            const last = bridge.remembered(), there = models.filter(x => x.installed)
            const first = there.find(x => x.id === last) || there[0]
            busy = false
            if (first) load(first.id); else status = qsTr("No models installed")
            break
        }
        case "loading": current = ""; wanted = m.model; busy = true; status = qsTr("Loading"); break
        case "reading": status = qsTr("Preparing. This is slow the first time"); break
        case "ready": current = m.model; wanted = ""; bridge.remember(m.model); break
        case "thinking": status = qsTr("Thinking"); break
        case "text": {
            status = qsTr("Writing")
            const last = talk.count - 1
            if (last >= 0 && talk.get(last).kind === "model") talk.setProperty(last, "body", talk.get(last).body + m.text)
            else add("model", "", m.text.replace(/^\s+/, ""))
            list.follow()
            break
        }
        case "tool": status = qsTr("Reading"); add("tool", Words.title(m.name, m.ok, m.result), Words.line(m.result)); break
        case "confirm": question = m; overlay = sure; break
        case "stats": add("stats", "", qsTr("%1 · %2 s, first word after %3 s · %4 tokens/s").arg(chosen ? chosen.name : "").arg(m.seconds).arg(m.first).arg(m.write_rate)
            + (m.hottest ? qsTr(" · %1 °C").arg(m.hottest) : "") + (m.halts ? qsTr(", paused to cool") : "")); break
        case "stopped": if (answering) add("bad", "", qsTr("Stopped")); break
        case "error": add("bad", "", m.text); break
        case "gone": current = ""; wanted = ""; busy = true; answering = false; question = {}; overlay = null; status = qsTr("Starting again"); break
        case "idle":
            answering = false
            if (m.more) break
            busy = false; current = m.model; wanted = ""
            status = current ? qsTr("Ready") : qsTr("No model loaded")
            break
        }
    }
    Connections { target: bridge; function onReceived(message) { shell.take(message) } }

    Ui { id: ui }
    Shortcut { sequences: ["Escape", "Back"]; autoRepeat: false; onActivated: shell.back() }
    Rectangle { anchors.fill: parent; color: theme.background }

    Item {
        id: bar
        width: parent.width; height: ui.barHeight
        Press {
            objectName: "switcher"
            anchors { left: parent.left; right: fresh.left; top: parent.top; bottom: parent.bottom }
            enabled: shell.models.length > 0
            Accessible.name: qsTr("Choose a model")
            onTapped: { Qt.inputMethod.hide(); shell.overlay = switcher }
            background: Rectangle { color: parent.lit ? theme.pressed : "transparent" }
            contentItem: Item {
                Column {
                    anchors { left: parent.left; leftMargin: ui.margin; right: parent.right; verticalCenter: parent.verticalCenter }
                    Row {
                        spacing: 4
                        Txt { objectName: "modelName"; text: shell.chosen ? shell.chosen.name : qsTr("Assistant"); size: 17; font.weight: Font.DemiBold }
                        Icon { name: "chevron"; color: ui.detail; size: 18; anchors.verticalCenter: parent.verticalCenter }
                    }
                    Txt { objectName: "status"; width: parent.width; text: shell.status; size: 12.5; color: ui.detail; elide: Text.ElideRight }
                }
            }
        }
        IconButton {
            id: fresh
            objectName: "fresh"
            anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
            glyph: "plus"; text: qsTr("New conversation")
            enabled: !shell.busy && talk.count > 0
            onTapped: { talk.clear(); bridge.send({ do: "clear" }) }
        }
        Line { anchors.bottom: parent.bottom; width: parent.width }
        Busy { objectName: "busy"; anchors.bottom: parent.bottom; width: parent.width; visible: shell.busy }
    }

    ListModel { id: talk }
    ListView {
        id: list
        objectName: "talk"
        property bool stick: true // stays at the end unless the user scrolled up
        function follow() { if (stick) Qt.callLater(list.positionViewAtEnd) }
        anchors { left: parent.left; right: parent.right; top: bar.bottom; bottom: foot.top; leftMargin: ui.margin; rightMargin: ui.margin }
        clip: true
        model: talk
        topMargin: 12
        footer: Item { width: 1; height: 4 }
        boundsBehavior: Flickable.StopAtBounds
        onMovementEnded: stick = atYEnd
        onHeightChanged: follow()
        onContentHeightChanged: follow()
        delegate: Entry {}
    }
    Column {
        visible: talk.count === 0
        anchors { left: parent.left; right: parent.right; margins: 32; verticalCenter: list.verticalCenter }
        spacing: 14
        Txt { width: parent.width; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.Wrap; color: ui.detail; text: qsTr("Runs on this phone. Nothing is sent anywhere.") }
        Repeater {
            model: [qsTr("Set a timer for 10 minutes"), qsTr("What do I have tomorrow?"), qsTr("Add bread to my shopping list")]
            PushButton {
                required property string modelData
                width: parent.width; text: modelData; quiet: true
                onTapped: { input.text = modelData; input.forceActiveFocus() }
            }
        }
    }

    Item {
        id: foot
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
        height: input.height + 16
        Line { width: parent.width }
        Field {
            id: input
            objectName: "input"
            anchors { left: parent.left; leftMargin: 10; right: go.left; rightMargin: 4; verticalCenter: parent.verticalCenter }
            placeholderText: qsTr("Ask or tell")
            inputMethodHints: Qt.ImhNone
            focus: true
            onAccepted: shell.send()
        }
        IconButton {
            id: go
            objectName: "go"
            anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
            glyph: shell.answering ? "stop" : "send"; text: shell.answering ? qsTr("Stop") : qsTr("Send")
            tint: theme.accent
            enabled: shell.answering || shell.canSend
            onTapped: if (shell.answering) bridge.send({ do: "stop" }); else shell.send()
        }
    }

    Loader { anchors.fill: parent; sourceComponent: shell.overlay }
    Component {
        id: switcher
        Sheet {
            title: qsTr("Model")
            subtitle: qsTr("One at a time is kept in memory")
            Repeater {
                model: shell.models
                SheetRow {
                    required property var modelData
                    objectName: "model-" + modelData.id
                    text: modelData.name
                    detailText: modelData.note + " · " + (modelData.installed ? ui.bytes(modelData.bytes) : qsTr("not installed"))
                    enabled: modelData.installed
                    current: modelData.id === (shell.wanted || shell.current)
                    onTapped: { shell.closeOverlay(); if (!current) shell.load(modelData.id) }
                }
            }
            Line { width: parent.width }
            SheetRow {
                objectName: "unload"
                text: qsTr("Free the memory"); detailText: qsTr("Until a model is chosen again")
                enabled: !shell.busy && shell.current !== ""
                onTapped: { shell.closeOverlay(); shell.busy = true; bridge.send({ do: "unload" }) }
            }
        }
    }
    Component {
        id: sure
        Dialog {
            title: shell.question.title || ""
            Txt { objectName: "confirmText"; width: parent.width; text: shell.question.message || ""; wrapMode: Text.WrapAtWordBoundaryOrAnywhere; color: ui.detail; maximumLineCount: 12; elide: Text.ElideRight }
            Pair {
                width: parent.width
                acceptText: shell.question.accept || ""
                danger: true
                onCancelled: shell.answer(false)
                onAccepted: shell.answer(true)
            }
        }
    }
}
