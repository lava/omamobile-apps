import QtQuick
import "../../app/qml"

// The real interface on the fake backend. The ids here are what context properties are in the app.
Item {
    id: stage
    property alias app: app
    property alias files: files
    property alias selection: selection
    property alias theme: theme
    property alias shell: shell
    property int leaves: 0
    property var drawings: ({})
    width: 360; height: 712

    FakeTheme { id: theme }
    FakeFiles { id: files }
    FakeSelection { id: selection }
    FakeApp { id: app }

    function icon(name, color) {
        if (!(name in drawings)) {
            const xhr = new XMLHttpRequest()
            xhr.open("GET", Qt.resolvedUrl("../../app/qml/icons/" + name + ".svg"), false)
            xhr.send()
            if (!xhr.responseText) console.warn("no drawing for icon " + name)
            drawings[name] = xhr.responseText
        }
        return "data:image/svg+xml," + encodeURIComponent(drawings[name].replace(/#000/g, "#" + String(color).slice(-6)))
    }
    function entry(name, kind, more) {
        const dir = kind === "folder"
        return Object.assign({
            fileId: app.dir + "/" + encodeURIComponent(name), name: name, isDir: dir, isLink: false, broken: false,
            sizeText: dir ? "" : "2.4 MB", dateText: "today", detail: dir ? "12 items, today" : "2.4 MB, today",
            kind: kind, iconSource: icon(kind, dir ? theme.folder : theme.foreground), thumbSource: "", hidden: false, where: "", selected: false
        }, more || {})
    }
    function fill(count) {
        files.clear()
        const all = []
        for (let i = 0; i < count; i++) all.push(entry((i < count / 4 ? "Folder " : "File ") + i, i < count / 4 ? "folder" : "text"))
        files.append(all)
    }
    AppUi {
        id: shell
        anchors.fill: parent
        focus: true
        iconUrl: stage.icon
        pictureUrl: id => id.includes("broken") ? "data:image/png,nothing" : stage.icon("image", theme.accent)
        pageUrl: (id, n) => stage.icon("pdf", theme.accent)
        onLeave: stage.leaves++
    }
}
