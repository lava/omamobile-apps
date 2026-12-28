import QtQuick
import QtTest

Item {
    width: 720; height: 720
    UiCase {
        name: "Touch"
        function views() { return [{ tag: "list", view: "list" }, { tag: "grid", view: "grid" }] }
        function init() { setup(60) }
        function using(data) { app.setPref("view", data.view); wait(60) }
        function flick() { return get(app.prefs.view === "grid" ? "tiles" : "rows") }
        function lit() { return all(app.prefs.view === "grid" ? "fileTile" : "fileRow").some(r => r.lit) }

        function test_swipe_only_scrolls_data() { return views() }
        function test_swipe_only_scrolls(data) {
            using(data)
            const at = press(row(4), 60, 30)
            let seen = false
            for (let i = 0; i < 12; i++) { drag(at, 0, -20, 2); seen = seen || lit() }
            lift(at); wait(20)
            verify(flick().contentY > 100, "scrolled by " + flick().contentY)
            verify(!seen, "nothing was highlighted")
            compare(selection.changes, 0)
            compare(app.count("activate"), 0)
            tryVerify(() => !flick().moving, 5000)
            verify(!lit())
        }
        function test_swipe_after_a_pause_drops_the_highlight() {
            const at = press(row(4), 60, 30)
            wait(150)
            verify(lit(), "a resting finger gets feedback")
            drag(at, 0, -80)
            verify(!lit())
            lift(at)
            compare(selection.changes, 0); compare(app.count("activate"), 0)
        }
        function test_sideways_swipe_does_nothing_data() { return views() }
        function test_sideways_swipe_does_nothing(data) {
            using(data)
            const at = press(row(2), 30, 30)
            drag(at, 90, 0)
            verify(!lit())
            lift(at); wait(20)
            compare(app.count("activate"), 0); compare(selection.changes, 0)
        }
        function test_swipe_starting_on_the_row_button() {
            const at = press(get("more", row(5)))
            drag(at, 0, -150); lift(at); wait(20)
            verify(flick().contentY > 60)
            compare(shell.overlay, "")
        }
        function test_tap_opens_once_data() { return views() }
        function test_tap_opens_once(data) {
            using(data)
            const id = row(1).fileId
            tap(row(1), 60, 30); wait(400)
            compare(app.count("activate"), 1)
            compare(app.last("activate")[1], id)
            compare(selection.changes, 0)
        }
        function test_double_tap_opens_once() {
            const one = row(1)
            tap(one, 60, 30); tap(one, 60, 30); wait(400)
            compare(app.count("activate"), 1)
            tap(one, 60, 30)
            compare(app.count("activate"), 2, "a later tap counts again")
        }
        function test_tap_that_stops_a_flick_opens_nothing() {
            const at = press(row(6), 60, 30)
            drag(at, 0, -300, 6); lift(at)
            verify(flick().moving, "still flying")
            tap(shell, 100, 400)
            compare(app.count("activate"), 0)
        }
        function test_long_press_selects_then_taps_toggle_data() { return views() }
        function test_long_press_selects_then_taps_toggle(data) {
            using(data)
            const first = row(1).fileId, second = row(2).fileId
            lift(hold(row(1))); wait(20)
            compare(selection.ids, [first])
            compare(app.count("activate"), 0)
            verify(has("selectionBar")); verify(!has("topBar"))
            tap(row(2), 60, 30)
            compare(selection.ids, [first, second])
            tap(row(1), 60, 30); tap(row(2), 60, 30)
            compare(selection.count, 0)
            verify(has("topBar"))
            compare(app.count("activate"), 0)
        }
        function test_long_press_that_becomes_a_swipe() {
            const at = hold(row(5))
            compare(selection.count, 1, "selected while resting")
            drag(at, 0, -200); lift(at); wait(20)
            compare(selection.count, 0)
            verify(flick().contentY > 100)
        }
        function test_slow_swipe_does_not_select() {
            const at = press(row(5), 60, 30)
            wait(300)
            for (let i = 0; i < 10; i++) { drag(at, 0, -8, 1); wait(60) }
            lift(at)
            compare(selection.changes, 0)
        }
        function test_swipe_keeps_an_existing_selection() {
            lift(hold(row(1))); wait(20)
            const at = hold(row(1))
            drag(at, 0, -150); lift(at)
            compare(selection.count, 1)
        }
        function test_swipe_on_a_sheet_action_does_nothing() {
            tap(get("more", row(1)))
            sheet("panel")
            const at = press(get("action-trash"), 40, 20)
            drag(at, 200, 0); lift(at); wait(20)
            compare(app.count("trash"), 0)
            tapName("action-trash")
            compare(app.count("trash"), 1)
        }
        function test_second_tap_does_not_reach_a_new_sheet() {
            tap(get("more", row(5)))
            const target = get("more", row(5)), p = target.mapToItem(shell, 24, 24)
            tap(shell, p.x, p.y)
            compare(shell.overlay, "entry")
            for (const call of ["trash", "copy", "cut", "share"]) compare(app.count(call), 0)
        }
    }
}
