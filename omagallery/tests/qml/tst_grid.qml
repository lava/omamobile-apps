import QtQuick
import QtTest

Item {
    width: 720; height: 720
    UiCase {
        name: "Grid"
        function init() { setup() }

        function test_swipe_only_scrolls() {
            const at = pressAt(middle(tile(4)))
            let seen = false
            for (let i = 0; i < 12; i++) { drag(at, 0, -20, 2); seen = seen || lit() }
            lift(at); wait(20)
            verify(rows().contentY > 100, "scrolled by " + rows().contentY)
            verify(!seen, "nothing was highlighted")
            tryVerify(() => !rows().moving, 5000)
            compare(selection.count, 0); verify(!shell.viewed)
        }
        function test_slow_swipe_selects_nothing() {
            const at = pressAt(middle(tile(4)))
            wait(300)
            for (let i = 0; i < 10; i++) { drag(at, 0, -8, 1); wait(60) }
            lift(at)
            verify(rows().contentY > 20)
            compare(selection.count, 0); verify(!shell.viewed)
        }
        function test_sideways_swipe_does_nothing() {
            const at = pressAt(middle(tile(1)))
            drag(at, 120, 0); lift(at); wait(20)
            compare(selection.count, 0); verify(!shell.viewed)
        }
        function test_resting_finger_gets_feedback() {
            const at = pressAt(middle(tile(4)))
            wait(150); verify(lit())
            drag(at, 0, -80); verify(!lit())
            lift(at); compare(selection.count, 0); verify(!shell.viewed)
        }
        function test_one_tap_opens() {
            const id = app.photos.idAt(4)
            tapTile(4)
            verify(shell.viewed); compare(viewer().currentId, id)
            compare(selection.count, 0)
        }
        function test_double_tap_opens_once_and_does_not_zoom() {
            const p = middle(tile(4))
            tap(shell, p.x, p.y); tap(shell, p.x, p.y); wait(500)
            verify(shell.viewed)
            verify(viewer().bars)
        }
        function test_tap_that_stops_a_flick_opens_nothing() {
            const at = pressAt(middle(tile(8)))
            drag(at, 0, -300, 6); lift(at)
            verify(rows().moving, "still flying")
            tap(shell, 100, 400)
            verify(!shell.viewed); compare(selection.count, 0)
        }
        function test_tap_on_a_heading_does_nothing() {
            const p = middle(get("heading"))
            tap(shell, p.x, p.y)
            verify(!shell.viewed); compare(selection.count, 0)
        }
        function test_long_press_selects_then_taps_toggle() {
            lift(holdAt(middle(tile(1)))); wait(20)
            compare(selection.ids, [app.photos.idAt(1)])
            verify(!shell.viewed); verify(has("selectionBar")); verify(!has("topBar"))
            tapTile(3)
            compare(selection.ids, [app.photos.idAt(1), app.photos.idAt(3)])
            tapTile(1); tapTile(3)
            compare(selection.count, 0); verify(has("topBar")); verify(!shell.viewed)
        }
        function test_the_finger_that_stays_down_selects_more() {
            const from = middle(tile(1)), to = middle(tile(5)), y = rows().contentY
            const at = holdAt(from)
            drag(at, to.x - from.x, to.y - from.y)
            compare(selection.count, 5)
            const back = middle(tile(3))
            drag(at, back.x - to.x, back.y - to.y)
            compare(selection.count, 3, "going back takes back")
            lift(at); wait(20)
            compare(selection.ids, [1, 2, 3].map(i => app.photos.idAt(i)))
            compare(rows().contentY, y, "the grid stood still")
            verify(!shell.viewed)
            // It adds to what is chosen already.
            const again = holdAt(middle(tile(6)))
            lift(again); compare(selection.count, 4)
        }
        function test_selecting_scrolls_at_the_edge() {
            const at = holdAt(middle(tile(4))), end = shell.height - 20
            drag(at, 0, end - at.y)
            // However slow the machine is: it goes on for as long as the finger is there.
            tryVerify(() => rows().contentY > 200 && selection.count > 20, 15000)
            lift(at); wait(20)
            const n = selection.count
            wait(200); compare(selection.count, n)
            verify(selection.has(app.photos.idAt(4))); verify(!selection.has(app.photos.idAt(3)))
        }
        function test_swipe_while_selecting_only_scrolls() {
            lift(holdAt(middle(tile(1)))); wait(20)
            const at = pressAt(middle(tile(5)))
            drag(at, 0, -200); lift(at); wait(20)
            verify(rows().contentY > 100)
            compare(selection.count, 1)
        }
        function test_trash_and_undo() {
            lift(holdAt(middle(tile(1)))); wait(20); tapTile(2)
            const ids = Array.from(selection.ids), y = rows().contentY
            tapName("selTrash"); wait(50)
            compare(app.last("trash")[1], ids)
            compare(selection.count, 0); compare(app.photos.count, 398)
            tapName("undo"); wait(50)
            compare(app.count("undo"), 1); compare(app.photos.count, 400)
            compare(rows().contentY, y)
        }
        function test_share() {
            lift(holdAt(middle(tile(1)))); wait(20)
            tapName("selShare")
            compare(app.last("share")[1], [app.photos.idAt(1)])
            compare(selection.count, 0)
        }
        function test_no_share_without_localsend() {
            app.canShare = false
            lift(holdAt(middle(tile(1)))); wait(20)
            verify(!has("selShare"))
        }
        function test_new_photos_do_not_move_the_page() {
            const at = pressAt(middle(tile(8)))
            drag(at, 0, -300, 6); lift(at)
            tryVerify(() => !rows().moving, 8000)
            const first = all("tile").filter(t => middle(t).y > 200)[0], id = first.fileId, y = middle(first).y
            app.maker.insert(app.photos, 0, "new.jpg", false); wait(60)
            const now = all("tile").find(t => t.fileId === id)
            verify(now, "still on the screen")
            fuzzyCompare(middle(now).y, y, 1.5)
        }
        function test_new_photos_show_at_the_top() {
            app.maker.insert(app.photos, 0, "new.jpg", false); wait(60)
            compare(tile(0).name, "new.jpg")
            compare(rows().contentY - rows().originY, 0)
        }
        function test_day_and_month() {
            const days = all("heading").length
            compare(all("heading")[0].text, "Today")
            verify(all("heading").some(h => h.text === "Yesterday"))
            const small = tile(0).width
            tapName("moreButton"); sheet("panel"); choose("month")
            compare(app.last("setMonths")[1], true)
            verify(all("heading").length < days)
            verify(all("heading")[0].text !== "Today")
            verify(tile(0).width < small)
        }
        function test_select_all() {
            tapName("moreButton"); sheet("panel"); choose("all")
            compare(selection.count, 400)
        }
    }
    UiCase {
        name: "FastScroll"
        function init() { setup(10000, 9) }

        function wake() {
            const at = pressAt(middle(tile(4))); drag(at, 0, -60); lift(at)
            tryVerify(() => !rows().moving, 5000)
            wait(250)
            return get("grip")
        }
        function test_hidden_until_scrolled() {
            verify(!has("grip"))
            wake(); verify(has("grip"))
            tryVerify(() => !has("grip"), 4000)
        }
        function test_drag_goes_through_the_months() {
            const grip = wake(), at = press(grip)
            verify(has("bubble"))
            const first = get("bubbleText").text
            drag(at, 0, 280, 20)
            const half = get("bubbleText").text
            verify(first !== half, first + " to " + half)
            verify(all("tile").length > 6, "photos are there")
            const middlePhoto = all("tile")[0].photo
            verify(middlePhoto > 3000 && middlePhoto < 7000, "at photo " + middlePhoto)
            drag(at, 0, 600, 20)
            lift(at); wait(50)
            tile(9999)
            verify(rows().atYEnd)
            compare(selection.count, 0); verify(!shell.viewed)
        }
        function test_few_delegates() {
            let most = 0
            for (let i = 0; i < 60; i++) { rows().contentY += 900; wait(1); most = Math.max(most, rows().contentItem.children.length) }
            verify(most < 40, most + " rows alive")
        }
    }
}
