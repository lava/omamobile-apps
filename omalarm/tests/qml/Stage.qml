// SPDX-License-Identifier: MIT
// The real interface on pretend data. The ids are what context properties are in the app.
import QtQuick
import Omakit.Test
import "../../app/qml"

Item {
    id: stage
    property alias app: app
    property alias stopwatch: stopwatch
    property alias theme: theme
    property alias shell: shell
    property int leaves: 0
    width: 360; height: 712
    FakeTheme { id: theme }
    FakeApp { id: app }
    FakeStopwatch { id: stopwatch }
    Drawings { id: drawings; folders: [Qt.resolvedUrl("../../app/qml/icons/")] }
    AppUi { id: shell; anchors.fill: parent; focus: true; iconUrl: drawings.url; onLeave: stage.leaves++ }
}
