import QtQuick

// `selection` as in the contract. The model's `selected` role follows it.
QtObject {
    property var ids: []
    readonly property int count: ids.length
    readonly property bool active: count > 0
    property int changes: 0
    function write(next) {
        changes++
        ids = next
        for (let i = 0; i < files.count; i++) {
            const on = next.includes(files.get(i).fileId)
            if (files.get(i).selected !== on) files.setProperty(i, "selected", on)
        }
    }
    function set(id, on) { if (ids.includes(id) !== on) write(on ? ids.concat([id]) : ids.filter(x => x !== id)) }
    function toggle(id) { set(id, !ids.includes(id)) }
    function clear() { if (ids.length) write([]) }
    function selectAll() { const all = []; for (let i = 0; i < files.count; i++) all.push(files.get(i).fileId); write(all) }
}
