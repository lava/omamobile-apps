import QtQuick

// `app` as in the contract. It moves no files: it records each call in `calls`, and behaves just enough
// for the interface to be walked through (folders, search, clipboard, questions).
QtObject {
    property string dir: "/home/u"
    property string title: "Home"
    property var crumbs: [{ id: "/home/u", label: "Home" }]
    property var places: [
        { id: "/home/u", label: "Home", kind: "home" },
        { id: "/home/u/Documents", label: "Documents", kind: "documents" },
        { id: "/home/u/Downloads", label: "Downloads", kind: "downloads" },
        { id: "/home/u/Music", label: "Music", kind: "music" },
        { id: "/home/u/Pictures", label: "Pictures", kind: "pictures" },
        { id: "/home/u/Videos", label: "Videos", kind: "videos" },
        { id: "/home/u/projects", label: "Projects", kind: "projects" },
        { id: "/", label: "This phone", kind: "root", free: 81200000000, total: 118000000000 },
        { id: "/run/media/u/STICK", label: "STICK", kind: "drive", free: 12000000000, total: 32000000000 },
        { id: "/home/u/work", label: "work", kind: "bookmark" },
        { id: "trash:", label: "Trash", kind: "trash" }]
    property bool loading: false
    property string error: ""
    property bool inTrash: false
    property bool searching: false
    property bool canGoUp: true
    property var prefs: ({ sort: "name", ascending: true, folders_first: true, show_hidden: false, view: "list", ask_open: false })
    property var clipboard: null
    property var job: null
    property var ask: null
    signal toast(string text, bool canUndo)
    signal chooseApp(string id)
    signal revealed(string id)
    signal showing
    signal marked(var ids)
    signal propertiesWanted(var ids)
    signal propertiesChanged(var info)
    signal previewReady(var info)
    property var previewAnswer: ({ lines: ["first", "", "third"], cut: false })

    property var calls: []
    property bool atTop: false
    property var appAnswer: ({ mime: "text/plain", "default": "org.gnome.TextEditor", apps: [
        { id: "org.gnome.TextEditor", name: "Text Editor", icon: "org.gnome.TextEditor" }, { id: "nvim", name: "Neovim", icon: "nvim" }] })
    function log(...what) { calls = calls.concat([what]) }
    function count(name) { return calls.filter(c => c[0] === name).length }
    function last(name) { const all = calls.filter(c => c[0] === name); return all.length ? all[all.length - 1] : null }

    function open(id) { log("open", id); selection.clear(); searching = false; dir = id }
    function goUp() { log("goUp"); return !atTop }
    function reload() { log("reload") }
    function search(text) { log("search", text); searching = text !== "" }
    function setPref(name, value) { log("setPref", name, value); const p = Object.assign({}, prefs); p[name] = value; prefs = p }
    function activate(id) { log("activate", id) }
    function preview(id, form) { log("preview", id, form); const info = Object.assign({ id: id }, previewAnswer); Qt.callLater(() => previewReady(info)) }
    function openWith(id, app, remember) { log("openWith", id, app, remember) }
    function appsFor(id) { return appAnswer }
    function copy(ids) { log("copy", ids); clipboard = { count: ids.length, move: false } }
    function cut(ids) { log("cut", ids); clipboard = { count: ids.length, move: true } }
    function clearClipboard() { log("clearClipboard"); clipboard = null }
    function paste() { log("paste"); clipboard = null }
    function trash(ids) { log("trash", ids) }
    function restore(ids) { log("restore", ids) }
    function deleteForever(ids) { log("deleteForever", ids) }
    function emptyTrash() { log("emptyTrash") }
    function rename(id, name) { log("rename", id, name) }
    function mkdir(name) { log("mkdir", name) }
    function mkfile(name) { log("mkfile", name) }
    function checkName(name) { return name.includes("/") ? "A name cannot contain a slash." : name === "taken" ? "Something with this name is already here." : "" }
    function undo() { log("undo") }
    function cancelJob() { log("cancelJob") }
    function answer(action, all) { log("answer", action, all); ask = null }
    function properties(ids) { log("properties", ids) }
    function share(ids) { log("share", ids) }
    function addBookmark(id) { log("addBookmark", id) }
    function removeBookmark(id) { log("removeBookmark", id) }
}
