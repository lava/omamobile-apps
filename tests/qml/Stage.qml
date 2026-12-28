// SPDX-License-Identifier: MIT
import QtQuick
import Omakit.Test
import "../../example/qml"

// The example app on a pretend theme. The id `theme` is what the context property is in an app.
Item {
    id: stage
    property alias theme: theme
    property alias shell: shell
    property int leaves: 0
    width: 360; height: 712
    FakeTheme { id: theme }
    Drawings { id: drawings }
    AppUi { id: shell; anchors.fill: parent; focus: true; iconUrl: drawings.url; onLeave: stage.leaves++ }
}
