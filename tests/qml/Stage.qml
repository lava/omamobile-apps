import QtQuick
import Omakit.Test
import Gallery.Test
import "../../app/qml"

// The real interface on real lists and a pretend app. The ids are what context properties are in the app.
Item {
    id: stage
    property alias app: app
    property alias selection: selection
    property alias theme: theme
    property alias shell: shell
    property int leaves: 0
    width: 360; height: 712
    FakeTheme { id: theme }
    FakeApp { id: app }
    Selection { id: selection }
    function fill(count, perDay) {
        app.maker.fill(app.photos, count, perDay || 7)
        const cover = i => { const s = app.photos.at(i); return { cover: s.id || "", version: s.version || "", video: false } }
        app.albums = count === 0 ? [] : [["Camera", 812], ["Screenshots", 96], ["Holiday in Norway, summer 2026", 1240], ["Received", 1], ["Pictures", 14]]
            .map((a, i) => Object.assign({ id: "/a" + i, label: a[0], where: "~/Pictures/" + a[0], count: a[1] }, cover(i * 3)))
    }
    AppUi { id: shell; anchors.fill: parent; focus: true; onLeave: stage.leaves++ }
}
