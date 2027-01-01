// SPDX-License-Identifier: MIT
import QtQuick
import Omakit.Test
import "../../app/qml"

// The interface with a pretend assistant. `sent` is what it was asked, tell() what it says.
Item {
    id: stage
    property alias theme: theme
    property alias bridge: bridge
    property alias shell: shell
    property int leaves: 0
    property var sent: []
    property string kept: ""
    readonly property var last: sent[sent.length - 1]
    readonly property var models: [
        { id: "a", name: "LFM3 1.7B", note: "Liquid AI", installed: true, bytes: 1099627808 },
        { id: "b", name: "Qwen3.5 2B", note: "Alibaba", installed: true, bytes: 1280835840 },
        { id: "c", name: "Gemma 4 E2B", note: "Google", installed: false, bytes: 0 }]
    function tell(message) { bridge.received(message) }
    function loaded(id) {
        tell({ event: "loading", model: id }); tell({ event: "reading", model: id })
        tell({ event: "ready", model: id, seconds: 1 }); tell({ event: "idle", model: id, more: false })
    }
    function begin() { tell({ event: "models", models: models }); loaded(last.model) }
    width: 360; height: 712
    FakeTheme { id: theme }
    Drawings { id: drawings; folders: [Qt.resolvedUrl("../../app/qml/icons/")] }
    QtObject {
        id: bridge
        signal received(var message)
        function send(command) { stage.sent = [...stage.sent, command] }
        function remembered() { return stage.kept }
        function remember(id) { stage.kept = id }
    }
    AppUi { id: shell; anchors.fill: parent; focus: true; iconUrl: drawings.url; onLeave: stage.leaves++ }
}
