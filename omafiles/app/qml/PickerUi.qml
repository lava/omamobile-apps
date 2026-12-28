// SPDX-License-Identifier: MIT
// A file dialog for another app, made of Omafiles' own parts. Needs app, files, selection, theme and picker in its
// context (docs/CONTRACT.md, section 5). It chooses files and changes none.
import QtQuick
import Omakit

FocusScope {
    id: shell
    property alias iconUrl: ui.iconUrl
    property alias pictureUrl: ui.pictureUrl
    property alias pageUrl: ui.pageUrl
    property bool searchOpen: false
    property string overlay
    property var previewed: null
    property var subject: null
    property var trail: []           // the folders one came through, for Back
    readonly property bool searchShown: searchOpen || app.searching
    readonly property bool saving: picker.mode === "save"
    readonly property bool many: picker.mode === "open" && picker.multiple
    readonly property var filterNames: picker.filters
    readonly property var choices: picker.choices
    readonly property string asker: picker.appName
    // Little height left, as with the keyboard up on a phone held sideways.
    readonly property bool cramped: height < 300
    readonly property bool low: cramped || (height < 380 && foot.typing)

    // What FileView's parts ask.
    readonly property bool picking: true
    property string revealedId
    readonly property var markedIds: []
    function dimmed(entry) { const now = picker.filter; return !picker.accepts(entry.fileId) }
    function canLook(entry) { return !entry.isDir && !entry.broken && !dimmed(entry) && ["image", "pdf", "text", "code"].includes(entry.kind) }
    function remember(entry) {}

    Ui { id: ui; property var pageUrl: (id, n) => "image://page/" + id + "?n=" + n }

    // --- Back: one step at a time, through the folders one came by, and out at the first
    function back() {
        if (overlay) closeOverlay()
        else if (previewed) closePreview()
        else if (searchShown) endSearch()
        else if (foot.typing) dropKeyboard()
        else if (many && selection.active) selection.clear()
        else if (trail.length) {
            const last = trail[trail.length - 1]
            trail = trail.slice(0, -1)
            view.leaveMark()
            app.open(last)
        }
        else picker.cancel()
    }
    Shortcut { sequences: ["Escape", "Back"]; autoRepeat: false; onActivated: shell.back() }

    function go(id) {
        view.leaveMark()
        if (searchShown) endSearch()
        if (id === app.dir) return
        trail = trail.concat([app.dir])
        app.open(id)
    }
    function beginSearch() { view.leaveMark(); searchOpen = true; bar.begin() }
    function endSearch() { searchOpen = false; bar.halt(); dropKeyboard(); app.search("") }
    function dropKeyboard() { shell.forceActiveFocus(); page.focus = true; Qt.inputMethod.hide() }

    // --- Files
    function tapEntry(entry) {
        if (entry.isDir) {
            if (calm.running) return
            calm.restart()
            dropKeyboard()
            go(entry.fileId)
        } else if (!dimmed(entry)) choose(entry)
    }
    function choose(entry) {
        if (saving) { picker.takeName(entry.fileId); return }
        if (many) { selection.toggle(entry.fileId); return }
        if (!entry.selected) { selection.clear(); selection.set(entry.fileId, true) }
    }
    function showEntry(entry) {
        if (calm.running || !canLook(entry)) return
        dropKeyboard()
        calm.restart()
        // What one looks at is what Open then means, where there can be only one.
        if (!many && !saving) choose(entry)
        previewed = { fileId: entry.fileId, name: entry.name, kind: entry.kind }
    }
    function closePreview() { previewed = null; dropKeyboard(); calm.restart() }

    // --- The answer
    property string problem
    function check() { problem = saving && foot.typed !== "" ? picker.nameProblem(foot.typed) : "" }
    readonly property bool settled: app.error === "" && app.dir !== "" && !searchShown
    readonly property bool ready: picker.mode === "open" ? selection.count > 0
        : picker.mode === "folder" ? settled
        : settled && picker.canWrite && (!saving || (foot.typed !== "" && problem === ""))
    function accept() {
        if (calm.running || overlay) return
        Qt.inputMethod.commit()
        check()
        if (!ready) return
        if (picker.mode === "open") refuse(picker.choose(Array.from(selection.ids)))
        else if (picker.mode === "folder") refuse(picker.chooseFolder())
        else if (picker.mode === "saveMany") refuse(picker.saveAll())
        else {
            const name = foot.typed
            if (!picker.replaces(name)) { refuse(picker.save(name)); return }
            show("confirm", {
                title: qsTr("Replace this file?"),
                message: name + "\n\n" + (asker ? qsTr("It is already in this folder. %1 will write over it.").arg(asker) : qsTr("It is already in this folder and will be written over.")),
                accept: qsTr("Replace"), action: () => refuse(picker.save(name))
            })
        }
    }
    function refuse(taken) { if (!taken) toast.show(qsTr("This cannot be chosen any more. Look again."), false) }
    readonly property string word: picker.acceptLabel || (picker.mode === "open" ? qsTr("Open") : picker.mode === "folder" ? qsTr("Choose") : qsTr("Save"))
    readonly property string heading: picker.title || (picker.mode === "open" ? (many ? qsTr("Open files") : qsTr("Open a file"))
        : picker.mode === "folder" ? qsTr("Choose a folder") : picker.mode === "saveMany" ? qsTr("Save files") : qsTr("Save a file"))
    readonly property string note: {
        if (!settled && picker.mode !== "open") return ""
        const only = filterNames.length === 1 ? qsTr("Only %1").arg(filterNames[0]) : ""
        if (many) return selection.count ? qsTr("%1 selected").arg(ui.items(selection.count)) : only || qsTr("Tap the files to choose")
        if (picker.mode === "folder") return qsTr("Folder: %1").arg(app.title)
        if (picker.mode !== "open" && !picker.canWrite) return qsTr("Nothing can be saved in this folder")
        if (picker.mode === "saveMany") {
            files.count
            const renamed = picker.renamedHere()
            return renamed ? qsTr("%1, %2 with a number added").arg(ui.items(picker.fileCount)).arg(renamed) : qsTr("%1 into %2").arg(ui.items(picker.fileCount)).arg(app.title)
        }
        return only
    }
    function choiceText(choice) {
        if (!choice.options.length) return choice.label + ": " + (choice.value === "true" ? qsTr("yes") : qsTr("no"))
        const now = choice.options.find(o => o.id === choice.value)
        return choice.label + ": " + (now ? now.label : "")
    }

    // --- Overlays
    function show(name, about) { dropKeyboard(); subject = about || null; overlay = ""; overlay = name }
    function closeOverlay() { overlay = ""; subject = null; dropKeyboard(); calm.restart() }
    Timer { id: calm; interval: 300 }

    Connections {
        target: app
        function onDirChanged() {
            shell.previewed = null
            const depth = (app.crumbs || []).length
            step.from = depth < shell.depth ? -36 : depth > shell.depth ? 36 : 0
            shell.depth = depth
            if (step.from) arrival.restart()
            if (shell.searchOpen) { shell.searchOpen = false; bar.halt(); shell.dropKeyboard() }
            view.arrive()
            shell.check()
        }
        function onToast(text, canUndo) { toast.show(text, false) }
        // A new folder is made to be used.
        function onRevealed(id) { shell.go(id) }
    }
    Connections { target: files; function onCountChanged() { Qt.callLater(shell.check) } }
    Connections {
        target: picker
        function onSuggestedNameChanged() { foot.setName(picker.suggestedName) }
        // What the new filter hides cannot stay chosen.
        function onFilterChanged() { for (const id of Array.from(selection.ids)) if (!picker.accepts(id)) selection.set(id, false) }
    }
    property int depth: (app.crumbs || []).length
    Component.onCompleted: {
        depth = (app.crumbs || []).length
        foot.setName(picker.suggestedName)
        if (saving && picker.suggestedName === "") foot.focusName()
    }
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
        Item {
            id: head
            width: parent.width
            height: (bar.visible ? bar.height : 0) + (pathBar.visible ? pathBar.height + rule.height : 0)
            PickerBar { id: bar; objectName: "topBar"; width: parent.width; title: shell.heading; subtitle: shell.asker ? qsTr("for %1").arg(shell.asker) : ""; searching: shell.searchShown; visible: !shell.low || shell.searchShown }
            PathBar { id: pathBar; objectName: "pathBar"; y: bar.height; width: parent.width; visible: !shell.low }
            Line { id: rule; y: pathBar.y + pathBar.height; visible: pathBar.visible }
        }
        FileView {
            id: view
            objectName: "view"
            anchors { left: parent.left; right: parent.right; top: head.bottom; bottom: foot.top }
            transform: Translate { id: slide }
        }
        Loader {
            objectName: "previewLoader"
            anchors { left: parent.left; right: parent.right; top: parent.top; bottom: foot.top }
            active: !!shell.previewed
            sourceComponent: Preview { readonly property var file: shell.previewed || ({ fileId: "", name: "", kind: "text" }); fileId: file.fileId; name: file.name; kind: file.kind }
        }
        PickerFoot {
            id: foot
            objectName: "foot"
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            low: shell.low
            closed: shell.cramped && shell.searchShown
            note: shell.note
            problem: shell.problem
            acceptText: shell.word
            acceptEnabled: shell.ready
            onTypedChanged: shell.check()
            onCancelled: picker.cancel()
            onAccepted: shell.accept()
        }
        Toast {
            id: toast
            objectName: "toast"
            anchors { horizontalCenter: parent.horizontalCenter; bottom: foot.top; bottomMargin: 16 }
            width: Math.min(parent.width - 32, 480)
        }
    }

    readonly property var overlays: ({ drawer: drawer, menu: menu, sort: sort, mkdir: naming, filter: filtering, choices: choosing, choice: optioning, confirm: confirming })
    Loader { objectName: "overlay"; anchors.fill: parent; sourceComponent: shell.overlays[shell.overlay] || null }

    Component { id: drawer; Drawer {} }
    Component { id: sort; SortSheet {} }
    Component { id: naming; NameDialog { purpose: "mkdir" } }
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
            actions: [
                shell.searchShown ? null : { key: "mkdir", label: qsTr("New folder"), glyph: "new-folder" },
                { key: "sort", label: qsTr("Sort by"), glyph: "sort" },
                prefs.view === "grid" ? { key: "list", label: qsTr("Show as list"), glyph: "list" } : { key: "grid", label: qsTr("Show as grid"), glyph: "grid" },
                { key: "hidden", label: qsTr("Show hidden files"), glyph: "eye", on: !!prefs.show_hidden }
            ]
            onChosen: key => {
                if (key === "hidden") { app.setPref("show_hidden", !prefs.show_hidden); return }
                if (key === "sort" || key === "mkdir") { shell.show(key); return }
                shell.closeOverlay()
                app.setPref("view", key)
            }
        }
    }
    Component {
        id: filtering
        ActionSheet {
            title: qsTr("Show")
            actions: shell.filterNames.map((name, i) => ({ key: String(i), label: name, on: picker.filter === i, round: true }))
            onChosen: key => { shell.closeOverlay(); picker.filter = Number(key) }
        }
    }
    Component {
        id: choosing
        ActionSheet {
            title: qsTr("Options")
            actions: shell.choices.map((c, i) => c.options.length ? { key: String(i), label: shell.choiceText(c) } : { key: String(i), label: c.label, on: c.value === "true" })
            onChosen: key => {
                const c = shell.choices[Number(key)]
                if (c.options.length) shell.show("choice", { index: Number(key) })
                else picker.setChoice(c.id, c.value === "true" ? "false" : "true")
            }
        }
    }
    Component {
        id: optioning
        ActionSheet {
            readonly property var choice: shell.subject && shell.choices[shell.subject.index] || ({ id: "", label: "", options: [], value: "" })
            title: choice.label
            actions: choice.options.map(o => ({ key: o.id, label: o.label, on: o.id === choice.value, round: true }))
            onChosen: key => { const id = choice.id; shell.closeOverlay(); picker.setChoice(id, key) }
        }
    }
}
