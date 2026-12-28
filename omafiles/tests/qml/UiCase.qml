import QtQuick
import Omakit.Test

// Helpers shared by the tests, on top of the kit's simulated finger.
TouchCase {
    id: self
    readonly property var app: stage ? stage.app : null
    readonly property var files: stage ? stage.files : null
    readonly property var selection: stage ? stage.selection : null
    stageMaker: Component { Stage {} }

    function setup(rows) {
        makeStage()
        stage.fill(rows === undefined ? 40 : rows)
        settle()
    }
    function row(i) {
        const found = all(stage.app.prefs.view === "grid" ? "fileTile" : "fileRow").filter(r => r.index === i)
        if (!found.length) fail("no row " + i)
        return found[0]
    }
}
