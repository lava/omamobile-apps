import QtQuick
import QtQuick.Templates as T
import QtTest

// Helpers shared by the tests. Input is a simulated touchscreen; no mouse anywhere.
TestCase {
    id: self
    property Item stage
    readonly property var app: stage ? stage.app : null
    readonly property var files: stage ? stage.files : null
    readonly property var selection: stage ? stage.selection : null
    readonly property var shell: stage ? stage.shell : null
    when: windowShown

    Component { id: stageMaker; Stage {} }

    function setup(rows) {
        stage = createTemporaryObject(stageMaker, self.parent)
        verify(stage)
        stage.fill(rows === undefined ? 40 : rows)
        settle()
        shell.forceActiveFocus()
    }
    function settle() { wait(30) }
    function walk(item, visit) {
        if (!item.visible) return
        visit(item)
        for (const child of item.children) walk(child, visit)
    }
    function all(name, from) { const out = []; walk(from || shell, i => { if (i.objectName === name) out.push(i) }); return out }
    function get(name, from) {
        const found = all(name, from)
        if (!found.length) fail("no visible " + name)
        return found[0]
    }
    function has(name, from) { return all(name, from).length > 0 }
    function row(i) {
        const found = all(stage.app.prefs.view === "grid" ? "fileTile" : "fileRow").filter(r => r.index === i)
        if (!found.length) fail("no row " + i)
        return found[0]
    }
    function press(item, x, y) {
        if (x === undefined) x = item.width / 2
        if (y === undefined) y = item.height / 2
        const touch = touchEvent(item)
        touch.press(1, item, x, y).commit()
        return { touch: touch, item: item, x: x, y: y }
    }
    // A finger moves in steps, as a real one does.
    function drag(at, dx, dy, steps) {
        steps = steps || 10
        // The item moves with the list, so aim by the place on the screen.
        const from = at.item.mapToItem(stage, at.x, at.y)
        for (let i = 1; i <= steps; i++) {
            const p = at.item.mapFromItem(stage, from.x + dx * i / steps, from.y + dy * i / steps)
            at.touch.move(1, at.item, p.x, p.y).commit()
            wait(8)
        }
        const end = at.item.mapFromItem(stage, from.x + dx, from.y + dy)
        at.x = end.x; at.y = end.y
    }
    function lift(at) { at.touch.release(1, at.item, at.x, at.y).commit() }
    function tap(item, x, y) { const at = press(item, x, y); wait(20); lift(at); wait(10) }
    function calm() { wait(320) }                 // past the guards against double taps
    function tapName(name) { tap(get(name)); }
    function hold(item) { const at = press(item, 100, item.height / 2); wait(650); return at }
    function goBack() { keyClick(Qt.Key_Escape); wait(10) }
    function sheet(name) { get(name); calm() }
    function choose(key) { tapName("action-" + key); calm() }
    function isTarget(item) { return item instanceof MouseArea || item instanceof T.AbstractButton || item instanceof T.TextField }
}
