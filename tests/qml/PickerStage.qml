import QtQuick
import "../../app/qml"

// The file dialog on the fake backend, as Stage is for the app.
Item {
    id: stage
    property alias app: app
    property alias files: files
    property alias selection: selection
    property alias theme: theme
    property alias picker: picker
    readonly property Item shell: loader.item
    property var drawings: ({})
    width: 360; height: 712

    FakeTheme { id: theme }
    FakeFiles { id: files }
    FakeSelection { id: selection }
    FakeApp { id: app }
    FakePicker { id: picker }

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
    // The picker is told what it is for before the dialog is made, as in the program.
    function start(what) { Object.assign(picker, what || {}); loader.active = true }
    Loader {
        id: loader
        anchors.fill: parent
        active: false
        focus: true
        sourceComponent: PickerUi {
            focus: true
            iconUrl: stage.icon
            pictureUrl: id => stage.icon("image", theme.accent)
            pageUrl: (id, n) => stage.icon("pdf", theme.accent)
        }
    }
}
