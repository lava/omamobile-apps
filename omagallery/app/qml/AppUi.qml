// SPDX-License-Identifier: MIT
// The whole interface, and what happens on Back. Needs app, selection and theme in its context
// (docs/CONTRACT.md, section 2).
import QtQuick
import Omakit

FocusScope {
    id: shell
    signal leave
    property string tab: "photos"    // or "albums"
    property string overlay          // one of the keys of `overlays`, or ""
    property var subject: null       // what the overlay is about
    property var viewed: null        // the list the viewer goes through, or null
    property string viewedId         // the photo it began with
    property string awaitedId        // to be looked at as soon as it is back
    readonly property bool inAlbum: app.albumId !== ""
    readonly property var page: inAlbum ? album : tab === "albums" ? albums : photos
    readonly property bool flat: height < 480 && width > height

    Ui { id: ui }
    function thumbUrl(id, version) { return id ? "image://shot/" + id + "?v=" + version : "" }
    function pictureUrl(id, version) { return id ? "image://picture/" + id + "?v=" + version : "" }
    function count(n) { return n === 1 ? qsTr("1 item") : qsTr("%1 items").arg(Number(n).toLocaleString(Qt.locale("en_GB"), "f", 0)) }

    // --- Back
    function back() {
        if (overlay) closeOverlay()
        else if (viewed) closeViewer()
        else if (selection.active) selection.clear()
        else if (inAlbum) { app.closeAlbum(); calm.restart() }
        else if (tab !== "photos") go("photos")
        else leave()
    }
    Shortcut { sequences: ["Escape", "Back"]; autoRepeat: false; onActivated: shell.back() }

    // --- Going places
    // Right after something opened or closed, a second tap belongs to what was there before.
    readonly property bool settling: calm.running
    Timer { id: calm; interval: 300 }
    function go(name) { selection.clear(); tab = name; calm.restart() }
    function openAlbum(id) { if (settling) return; app.openAlbum(id); album.toTop(); calm.restart() }
    onPageChanged: aim()
    Component.onCompleted: aim()
    function aim() { selection.setList(page === albums ? null : page.list) }

    // --- Photos
    function look(list, index) {
        if (settling || index < 0) return
        viewedId = list.idAt(index)
        viewed = list
        calm.restart()
    }
    function closeViewer() {
        const id = viewer.item ? viewer.item.currentId : ""
        viewed = null
        calm.restart()
        if (page !== albums) page.reveal(id)
    }
    function trash(ids) { if (ids.length) { app.trash(Array.from(ids)); selection.clear() } }
    function share(ids) { app.share(Array.from(ids)); selection.clear() }

    // --- Overlays
    function show(name, about) { subject = about || null; overlay = ""; overlay = name }
    function closeOverlay() { overlay = ""; subject = null; calm.restart() }

    Connections {
        target: app
        function onToast(text, canUndo) { toast.show(text, canUndo) }
        function onChooseApp(id) { shell.show("openWith", { id: id }) }
        function onShown(id) {
            shell.closeOverlay()
            selection.clear()
            shell.viewed = null
            shell.viewedId = id
            shell.viewed = app.given
        }
        // What was trashed from the viewer comes back there.
        function onRestored(ids) { if (shell.viewed && ids.length === 1) { shell.awaitedId = ids[0]; shell.seek(); given.restart() } }
    }
    Connections { target: shell.viewed; function onChanged() { shell.seek() } }
    function seek() { if (awaitedId && viewer.item && viewer.item.goTo(awaitedId)) awaitedId = "" }
    Timer { id: given; interval: 3000; onTriggered: shell.awaitedId = "" }

    Rectangle { anchors.fill: parent; color: theme.background }
    Item {
        id: main
        objectName: "main"
        anchors.fill: parent
        visible: !viewer.covers

        TopBar { id: topBar; objectName: "topBar"; width: parent.width; visible: !selection.active }
        SelectionBar { objectName: "selectionBar"; width: parent.width; visible: selection.active }
        Line { id: rule; y: topBar.height }
        Item {
            id: pages
            anchors { left: parent.left; right: parent.right; top: rule.bottom; bottom: tabs.visible ? tabs.top : parent.bottom }
            PhotoGrid { id: photos; objectName: "photos"; anchors.fill: parent; list: app.photos; visible: shell.page === photos }
            Albums { id: albums; objectName: "albums"; anchors.fill: parent; visible: shell.page === albums }
            PhotoGrid { id: album; objectName: "album"; anchors.fill: parent; list: app.album; visible: shell.page === album }
            Busy {
                objectName: "busy"
                width: parent.width
                visible: !app.complete && !patience.running
                Timer { id: patience; interval: 400; running: true }
            }
        }
        Tabs {
            id: tabs
            objectName: "tabs"
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            visible: !selection.active && !shell.inAlbum
        }
    }

    Loader {
        id: viewer
        readonly property bool covers: status === Loader.Ready
        objectName: "viewerLoader"
        anchors.fill: parent
        active: !!shell.viewed
        sourceComponent: Viewer { list: shell.viewed; startId: shell.viewedId }
    }

    Toast {
        id: toast
        objectName: "toast"
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom }
        anchors.bottomMargin: 16 + (viewer.item ? viewer.item.footRoom : tabs.visible ? tabs.height : 0)
        width: Math.min(parent.width - 32, 480)
        onUndoTapped: app.undo()
    }

    readonly property var overlays: ({ menu: menu, openWith: openWith, details: details })
    Loader { objectName: "overlay"; anchors.fill: parent; sourceComponent: shell.overlays[shell.overlay] || null }

    Component { id: openWith; OpenWithSheet { fileId: shell.subject ? shell.subject.id : "" } }
    Component { id: details; DetailsSheet { fileId: shell.subject ? shell.subject.id : "" } }
    Component {
        id: menu
        ActionSheet {
            readonly property bool pictures: shell.page !== albums
            actions: [
                pictures ? { key: "day", label: qsTr("Group by day"), glyph: "calendar", on: !app.months, round: true } : null,
                pictures ? { key: "month", label: qsTr("Group by month"), glyph: "grid", on: app.months, round: true } : null,
                pictures && shell.page.list.count > 0 ? { key: "all", label: qsTr("Select all"), glyph: "select-all", line: true } : null,
                app.undoLabel !== "" ? { key: "undo", label: qsTr("Undo: %1").arg(app.undoLabel), glyph: "restore", line: true } : null
            ]
            onChosen: key => {
                shell.closeOverlay()
                if (key === "day" || key === "month") app.setMonths(key === "month")
                else if (key === "all") selection.selectAll()
                else if (key === "undo") app.undo()
            }
        }
    }
}
