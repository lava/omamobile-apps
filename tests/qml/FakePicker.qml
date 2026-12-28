import QtQuick

// `picker` as in the contract, section 5. It logs its answers.
QtObject {
    property string mode: "open"
    property bool multiple: false
    property string title: ""
    property string appName: "Firefox"
    property string acceptLabel: ""
    property var filters: []
    property int filter: filters.length ? 0 : -1
    property var choices: []
    property string suggestedName: ""
    property int fileCount: 0
    property bool canWrite: true
    property int renamed: 0
    property bool stale: false              // nothing can be chosen any more
    property var wants: ["", ".txt"]        // what the filters let through, by ending
    property var answers: []
    function log(...what) { answers = answers.concat([what]) }
    function last() { return answers[answers.length - 1] }

    function entry(id) { for (let i = 0; i < files.count; i++) if (files.get(i).fileId === id) return files.get(i); return null }
    function accepts(id) {
        const e = entry(id)
        if (!e || e.broken) return false
        return e.isDir || (mode !== "folder" && mode !== "saveMany" && e.name.endsWith(wants[Math.max(0, filter)]))
    }
    function setChoice(id, value) { choices = choices.map(c => c.id === id ? Object.assign({}, c, { value: value }) : c) }
    function takeName(id) { suggestedName = entry(id).name; suggestedNameChanged() }
    function nameProblem(name) { return name.includes("/") ? "A name cannot contain “/”." : name === "Folder 1" ? "A folder has this name." : "" }
    function replaces(name) { for (let i = 0; i < files.count; i++) if (files.get(i).name === name) return true; return false }
    function renamedHere() { return renamed }
    function choose(ids) { if (stale) return false; log("choose", ids); return true }
    function chooseFolder() { log("folder", app.dir); return true }
    function save(name) { log("save", name); return true }
    function saveAll() { log("saveAll"); return true }
    function cancel() { log("cancel") }
}
