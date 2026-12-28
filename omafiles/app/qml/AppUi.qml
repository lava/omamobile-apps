// SPDX-License-Identifier: MIT
// The whole interface, and what happens on Back. Needs app, files, selection and theme in its context
// (docs/CONTRACT.md, section 2).
import QtQuick
import Omakit

FocusScope {
    id: shell
    signal leave
    property alias iconUrl: ui.iconUrl
    property alias pictureUrl: ui.pictureUrl
    property alias pageUrl: ui.pageUrl
    property bool searchOpen: false
    property string overlay          // one of the keys of `overlays`, or ""
    property var previewed: null     // the file on the preview screen: {fileId, name, kind}
    property var subject: null       // what the overlay is about: {fileId, name, isDir}
    property string revealedId
    property string awaitedId
    property var markedIds: []       // what another program asked to be shown; until one goes on
    // What the parts shared with the file dialog (PickerUi) ask.
    readonly property bool picking: false
    function dimmed(entry) { return false }
    property bool answered: false
    readonly property bool asking: !!app.ask && !answered
    readonly property bool searchShown: searchOpen || app.searching
    property var known: ({})
    // `canShare` is an extra of the C++ side: false where nothing can take a share.
    readonly property bool canShare: app.canShare !== false

    Ui { id: ui; property var pageUrl: (id, n) => "image://page/" + id + "?n=" + n }

    // --- Back
    function back() {
        if (asking) answer("cancel", false)
        else if (overlay) closeOverlay()
        else if (previewed) closePreview()
        else if (selection.active) selection.clear()
        else if (searchShown) endSearch()
        else { view.leaveMark(); if (!app.goUp()) quit() }
    }
    function quit() {
        if (!app.job) return leave()
        confirm(qsTr("Leave now?"), qsTr("%1 is not finished. Leaving stops it.").arg(app.job.label || qsTr("A task")),
                qsTr("Stop and leave"), () => { app.cancelJob(); leave() })
    }
    Shortcut { sequences: ["Escape", "Back"]; autoRepeat: false; onActivated: shell.back() }

    // --- Going places
    function go(id) { view.leaveMark(); if (searchShown) endSearch(); app.open(id) }
    function beginSearch() { view.leaveMark(); searchOpen = true; topBar.begin() }
    function endSearch() { searchOpen = false; topBar.halt(); dropKeyboard(); app.search("") }
    function dropKeyboard() { shell.forceActiveFocus(); page.focus = true; Qt.inputMethod.hide() }

    // --- Files
    function remember(entry) {
        if (known[entry.fileId]) return
        known[entry.fileId] = { fileId: entry.fileId, name: entry.name, isDir: entry.isDir }
        knownChanged()
    }
    function tapEntry(entry) {
        if (calm.running) return
        if (selection.active) { selection.toggle(entry.fileId); return }
        if (app.inTrash) { showEntry(entry); return }
        remember(entry)
        markedIds = []
        view.leaveMark()
        dropKeyboard()
        calm.restart()
        const looks = app.prefs && app.prefs.ask_open !== false && !entry.isDir && !entry.broken
        if (looks && ["image", "pdf", "text", "code"].includes(entry.kind)) previewed = { fileId: entry.fileId, name: entry.name, kind: entry.kind }
        else if (looks) show("openWith", known[entry.fileId])
        else app.activate(entry.fileId)
    }
    function closePreview() { previewed = null; dropKeyboard(); calm.restart() }
    function showEntry(entry) { if (calm.running) return; remember(entry); show("entry", known[entry.fileId]) }
    // The one selected file, if there is just one and it has been seen.
    function single() { return selection.count === 1 ? known[selection.ids[0]] || null : null }

    readonly property var chosenActions: {
        const one = selection.count > 0 ? single() : null
        return app.inTrash ? [] : [
            one && !one.isDir ? { key: "open", label: qsTr("Open with"), glyph: "open-with" } : null,
            one ? { key: "rename", label: qsTr("Rename"), glyph: "rename" } : null,
            shell.width >= 350 || !shell.canShare ? null : { key: "share", label: qsTr("Share"), glyph: "share" }
        ].filter(a => a)
    }
    readonly property bool moreForChosen: chosenActions.length > 0

    // Everything one can do to files, from the selection bar and the sheets.
    function act(key, ids) {
        ids = Array.from(ids)
        const one = ids.length === 1 ? known[ids[0]] : null
        switch (key) {
        case "copy": app.copy(ids); break
        case "cut": app.cut(ids); break
        case "share": app.share(ids); break
        case "trash": app.trash(ids); break
        case "restore": app.restore(ids); break
        case "bookmark": app.addBookmark(ids[0]); break
        case "select": selection.set(ids[0], true); return
        case "all": selection.selectAll(); return
        case "open": show("openWith", one || { fileId: ids[0], name: "", isDir: false }); return
        case "rename": show("rename", one); return
        case "properties": show("properties", { ids: ids }); return
        case "forever":
            confirm(ids.length === 1 && one ? qsTr("Delete this for ever?") : qsTr("Delete %1 for ever?").arg(ui.items(ids.length)),
                    (one ? one.name + "\n\n" : "") + qsTr("This cannot be undone."), qsTr("Delete for ever"),
                    () => { app.deleteForever(ids); selection.clear() })
            return
        }
        selection.clear()
    }

    // --- Overlays
    function show(name, about) { dropKeyboard(); subject = about || null; overlay = ""; overlay = name }
    function closeOverlay() { overlay = ""; subject = null; dropKeyboard(); calm.restart() }
    function confirm(title, message, accept, action) { show("confirm", { title: title, message: message, accept: accept, action: action }) }
    // Here and not in the menu: what a closed sheet leaves behind can no longer reach `app`.
    function confirmEmpty() {
        confirm(qsTr("Empty the trash?"), qsTr("Everything in it is deleted for ever, also in the trash of connected drives. This cannot be undone."), qsTr("Empty the trash"), () => app.emptyTrash())
    }
    function answer(action, all) { answered = true; app.answer(action, all); calm.restart() }
    // Right after a sheet closes or a folder opens, a second tap belongs to what was there before.
    Timer { id: calm; interval: 300 }

    Connections {
        target: app
        function onAskChanged() { shell.answered = false }
        function onDirChanged() {
            shell.known = {}
            shell.markedIds = []
            shell.previewed = null
            // A small step sideways says which way it went.
            const depth = (app.crumbs || []).length
            step.from = depth < shell.depth ? -36 : depth > shell.depth ? 36 : 0
            shell.depth = depth
            if (step.from) arrival.restart()
            if (shell.searchOpen) { shell.searchOpen = false; topBar.halt(); shell.dropKeyboard() }
            view.arrive()
        }
        function onToast(text, canUndo) { toast.show(text, canUndo) }
        function onChooseApp(id) { shell.show("openWith", shell.known[id] || { fileId: id, name: "", isDir: false }) }
        function onShowing() {
            if (shell.overlay) shell.closeOverlay()
            shell.previewed = null
            shell.markedIds = []
            if (shell.searchShown) shell.endSearch()
        }
        function onMarked(ids) { shell.markedIds = ids; shell.awaitedId = ids[0]; Qt.callLater(shell.seek); given.restart() }
        function onPropertiesWanted(ids) { shell.show("properties", { ids: ids }) }
        function onRevealed(id) { shell.awaitedId = id; Qt.callLater(shell.seek); given.restart() }
    }
    Connections { target: files; function onCountChanged() { if (shell.awaitedId) Qt.callLater(shell.seek) } }
    function seek() {
        if (!awaitedId || !view.reveal(awaitedId)) return
        revealedId = awaitedId; awaitedId = ""
        glow.restart()
    }
    Timer { id: given; interval: 3000; onTriggered: shell.awaitedId = "" }
    Timer { id: glow; interval: 1800; onTriggered: shell.revealedId = "" }

    property int depth: (app.crumbs || []).length
    Component.onCompleted: depth = (app.crumbs || []).length
    ParallelAnimation {
        id: arrival
        NumberAnimation { id: step; target: slide; property: "x"; to: 0; duration: 160; easing.type: Easing.OutCubic }
        NumberAnimation { target: view; property: "opacity"; from: .25; to: 1; duration: 160 }
    }

    Rectangle { anchors.fill: parent; color: theme.background }
    Item {
        id: page
        objectName: "page"
        anchors.fill: parent
        focus: true
        TopBar { id: topBar; objectName: "topBar"; width: parent.width; visible: !selection.active; searching: shell.searchShown }
        SelectionBar { objectName: "selectionBar"; width: parent.width; visible: selection.active }
        PathBar { id: pathBar; objectName: "pathBar"; y: topBar.height; width: parent.width }
        Line { id: rule; y: pathBar.y + pathBar.height }
        FileView {
            id: view
            objectName: "view"
            anchors { left: parent.left; right: parent.right; top: rule.bottom; bottom: foot.top }
            transform: Translate { id: slide }
            bottomRoom: add.visible ? add.height + 40 : 24
        }
        Press {
            id: add
            objectName: "add"
            anchors { right: parent.right; rightMargin: 20; bottom: foot.top; bottomMargin: 20 + (toast.visible ? toast.height + 12 : 0) }
            width: 56; height: 56
            visible: !selection.active && !app.inTrash && !shell.searchShown && app.error === ""
            text: qsTr("New")
            background: Rectangle { color: theme.accent; radius: ui.radius(width, height); Rectangle { anchors.fill: parent; color: theme.pressed; radius: parent.radius; visible: add.lit } }
            contentItem: Item { Icon { anchors.centerIn: parent; name: "plus"; color: theme.onAccent } }
            onTapped: shell.show("create")
        }
        Column {
            id: foot
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            JobStrip { objectName: "jobStrip"; width: parent.width; visible: !!app.job }
            PasteBar { objectName: "pasteBar"; width: parent.width; visible: !!app.clipboard && !selection.active }
        }
        Toast {
            id: toast
            objectName: "toast"
            onUndoTapped: app.undo()
            anchors { horizontalCenter: parent.horizontalCenter; bottom: foot.top; bottomMargin: 16 }
            width: Math.min(parent.width - 32, 480)
        }
    }

    Loader {
        objectName: "previewLoader"
        anchors.fill: parent
        active: !!shell.previewed
        sourceComponent: Preview { readonly property var file: shell.previewed || ({ fileId: "", name: "", kind: "text" }); fileId: file.fileId; name: file.name; kind: file.kind }
    }

    readonly property var overlays: ({
        drawer: drawer, menu: menu, create: create, entry: entrySheet, chosen: chosen, sort: sort, openWith: openWith,
        properties: properties, rename: naming, mkdir: naming, mkfile: naming, confirm: confirming
    })
    Loader { id: overlayLoader; objectName: "overlay"; anchors.fill: parent; sourceComponent: shell.overlays[shell.overlay] || null }
    Loader { objectName: "askLoader"; anchors.fill: parent; active: shell.asking; sourceComponent: ConflictDialog {} }

    Component { id: drawer; Drawer {} }
    Component { id: sort; SortSheet {} }
    Component { id: openWith; OpenWithSheet { fileId: shell.subject ? shell.subject.fileId : ""; name: shell.subject ? shell.subject.name : "" } }
    Component { id: properties; PropertiesSheet { ids: shell.subject ? shell.subject.ids : [] } }
    Component {
        id: naming
        NameDialog {
            purpose: shell.overlay
            fileId: shell.subject ? shell.subject.fileId : ""
            original: shell.subject ? shell.subject.name : ""
            isDir: !!shell.subject && shell.subject.isDir
        }
    }
    Component {
        id: confirming
        ConfirmDialog {
            title: shell.subject ? shell.subject.title : ""
            message: shell.subject ? shell.subject.message : ""
            acceptText: shell.subject ? shell.subject.accept : ""
            action: shell.subject ? shell.subject.action : null
        }
    }
    Component {
        id: menu
        ActionSheet {
            readonly property var prefs: app.prefs || ({})
            readonly property bool marked: (app.places || []).some(p => p.kind === "bookmark" && p.id === app.dir)
            readonly property bool plain: !app.inTrash && !shell.searchShown
            actions: [
                { key: "sort", label: qsTr("Sort by"), glyph: "sort" },
                prefs.view === "grid" ? { key: "list", label: qsTr("Show as list"), glyph: "list" } : { key: "grid", label: qsTr("Show as grid"), glyph: "grid" },
                app.inTrash ? null : { key: "hidden", label: qsTr("Show hidden files"), glyph: "eye", on: !!prefs.show_hidden },
                app.inTrash ? null : { key: "ask", label: qsTr("Look before opening a file"), glyph: "open-with", on: prefs.ask_open !== false },
                files.count > 0 ? { key: "all", label: qsTr("Select all"), glyph: "select-all" } : null,
                plain ? { key: "mkdir", label: qsTr("New folder"), glyph: "new-folder", line: true } : null,
                plain ? { key: marked ? "unmark" : "mark", label: marked ? qsTr("Remove bookmark") : qsTr("Bookmark this folder"), glyph: "bookmark" } : null,
                app.inTrash && files.count > 0 ? { key: "empty", label: qsTr("Empty the trash"), glyph: "delete-forever", danger: true, line: true } : null
            ]
            onChosen: key => {
                if (key === "hidden") { app.setPref("show_hidden", !prefs.show_hidden); return }
                if (key === "ask") { app.setPref("ask_open", prefs.ask_open === false); return }
                if (key === "sort" || key === "mkdir") { shell.show(key); return }
                if (key === "empty") { shell.confirmEmpty(); return }
                const dir = app.dir
                shell.closeOverlay()
                if (key === "all") selection.selectAll()
                else if (key === "mark") app.addBookmark(dir)
                else if (key === "unmark") app.removeBookmark(dir)
                else app.setPref("view", key)
            }
        }
    }
    Component {
        id: create
        ActionSheet {
            title: qsTr("New")
            actions: [{ key: "mkdir", label: qsTr("Folder"), glyph: "new-folder" }, { key: "mkfile", label: qsTr("Empty file"), glyph: "new-file" }]
            onChosen: key => shell.show(key)
        }
    }
    Component {
        id: entrySheet
        ActionSheet {
            readonly property var file: shell.subject || ({ fileId: "", name: "", isDir: false })
            title: file.name
            actions: app.inTrash ? [
                { key: "restore", label: qsTr("Restore"), glyph: "restore" },
                { key: "select", label: qsTr("Select"), glyph: "select-all" },
                { key: "properties", label: qsTr("Properties"), glyph: "info" },
                { key: "forever", label: qsTr("Delete for ever"), glyph: "delete-forever", danger: true, line: true }
            ] : [
                file.isDir ? null : { key: "open", label: qsTr("Open with"), glyph: "open-with" },
                { key: "copy", label: qsTr("Copy"), glyph: "copy" },
                { key: "cut", label: qsTr("Cut"), glyph: "cut" },
                { key: "rename", label: qsTr("Rename"), glyph: "rename" },
                file.isDir || !shell.canShare ? null : { key: "share", label: qsTr("Share"), glyph: "share" },
                file.isDir ? { key: "bookmark", label: qsTr("Bookmark"), glyph: "bookmark" } : null,
                { key: "select", label: qsTr("Select"), glyph: "select-all" },
                { key: "properties", label: qsTr("Properties"), glyph: "info" },
                { key: "trash", label: qsTr("Delete"), glyph: "trash", danger: true, line: true }
            ]
            onChosen: key => { const id = file.fileId; shell.closeOverlay(); shell.act(key, [id]) }
        }
    }
    Component {
        id: chosen
        ActionSheet {
            title: qsTr("%1 selected").arg(ui.items(selection.count))
            actions: shell.chosenActions
            onChosen: key => { const ids = Array.from(selection.ids); shell.closeOverlay(); shell.act(key, ids) }
        }
    }
}
