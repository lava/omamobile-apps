import QtQuick
import QtTest

Item {
    width: 720; height: 720
    UiCase {
        name: "Viewer"
        function init() { setup(60) }
        function swipe(dx, steps) { const at = press(shell, 180, 350); drag(at, dx, 0, steps); lift(at); tryVerify(() => !get("pages").moving, 5000); wait(30) }
        function doubleTap(x, y) { tap(shell, x, y); tap(shell, x, y); wait(350) }

        function test_swipe_to_the_next_and_back() {
            look(4)
            swipe(-220); compare(viewer().currentId, app.photos.idAt(5))
            compare(get("viewerName").text, app.photos.at(5).name)
            swipe(-220); compare(viewer().currentId, app.photos.idAt(6))
            swipe(220); compare(viewer().currentId, app.photos.idAt(5))
            verify(viewer().bars, "swipes do not toggle the bars")
        }
        function test_a_long_swipe_goes_one_photo_only() {
            look(4)
            swipe(-340, 4); compare(viewer().currentId, app.photos.idAt(5))
        }
        function test_ends() {
            look(0)
            swipe(220); compare(viewer().currentId, app.photos.idAt(0))
        }
        function test_vertical_swipe_does_nothing() {
            look(4)
            const at = press(shell, 180, 350); drag(at, 0, 200); lift(at); wait(300)
            compare(viewer().currentId, app.photos.idAt(4)); verify(viewer().bars)
        }
        function test_tap_toggles_the_bars() {
            look(4)
            tap(shell, 180, 350); wait(350)
            verify(!viewer().bars); verify(!has("viewerHead")); verify(!has("viewerFoot"))
            tap(shell, 180, 350); wait(350)
            verify(viewer().bars); verify(has("viewerHead"))
        }
        function test_double_tap_zooms_at_the_finger() {
            look(4)
            const image = get("image", page()), wide = image.width
            doubleTap(100, 350)
            fuzzyCompare(page().zoom, 2.5, .01); fuzzyCompare(image.width, wide * 2.5, 2)
            verify(viewer().bars, "no single tap in it")
            // What was under the finger still is.
            fuzzyCompare(shell.mapToItem(image, 100, 350).x / image.width, 100 / 360, .02)
            doubleTap(100, 350)
            compare(page().zoom, 1)
        }
        function test_pinch_zooms() {
            look(4)
            const touch = touchEvent(shell)
            touch.press(1, shell, 150, 350).press(2, shell, 210, 350).commit()
            for (let i = 1; i <= 12; i++) { touch.move(1, shell, 150 - i * 8, 350).move(2, shell, 210 + i * 8, 350).commit(); wait(16) }
            verify(page().zoom > 1.5, "zoom " + page().zoom)
            touch.release(1, shell, 54, 350).release(2, shell, 306, 350).commit()
            wait(350)
            compare(viewer().currentId, app.photos.idAt(4)); verify(viewer().bars)
            // And together again: back to the whole picture.
            touch.press(1, shell, 40, 350).press(2, shell, 320, 350).commit()
            for (let i = 1; i <= 12; i++) { touch.move(1, shell, 40 + i * 10, 350).move(2, shell, 320 - i * 10, 350).commit(); wait(16) }
            touch.release(1, shell, 160, 350).release(2, shell, 200, 350).commit()
            wait(50)
            compare(page().zoom, 1)
            swipe(-220); compare(viewer().currentId, app.photos.idAt(5), "swiping works again")
        }
        function test_enlarged_a_swipe_never_changes_the_photo() {
            look(4)
            doubleTap(180, 350)
            const photo = get("photo", page())
            for (let i = 0; i < 5; i++) swipe(-300)
            fuzzyCompare(photo.contentX, photo.contentWidth - photo.width, 1)
            for (let i = 0; i < 3; i++) swipe(-300)
            compare(viewer().currentId, app.photos.idAt(4))
            fuzzyCompare(page().zoom, 2.5, .01)
            compare(get("pages").contentX % 360, 0)
        }
        function test_the_next_photo_is_whole_again() {
            look(4)
            doubleTap(180, 350); doubleTap(180, 350); swipe(-220); swipe(220)
            compare(page().zoom, 1)
        }
        function test_trash_goes_on_and_undo_comes_back() {
            look(4)
            const id = app.photos.idAt(4), next = app.photos.idAt(5)
            tapName("viewer-trash"); wait(80)
            compare(app.last("trash")[1], [id])
            compare(viewer().currentId, next); compare(page().fileId, next)
            tapName("undo"); wait(80)
            compare(viewer().currentId, id); compare(page().fileId, id)
        }
        function test_trash_the_last_one() {
            stage.fill(2); wait(50)
            look(1)
            tapName("viewer-trash"); wait(80)
            compare(viewer().currentId, app.photos.idAt(0))
            tapName("viewer-trash"); wait(80)
            verify(!shell.viewed); verify(has("message"))
        }
        function test_a_new_photo_does_not_change_what_is_looked_at() {
            look(4)
            const id = viewer().currentId
            app.maker.insert(app.photos, 0, "new.jpg", false); wait(80)
            compare(viewer().currentId, id); compare(page().fileId, id)
        }
        function test_details_share_open_with() {
            look(4)
            const id = viewer().currentId
            tapName("viewer-details"); sheet("panel"); wait(50)
            verify(all("factValue").some(f => f.text === "4032 x 3024 (12.2 megapixels)"))
            goBack(); calm(); verify(shell.viewed)
            tapName("viewer-share"); compare(app.last("share")[1], [id])
            tapName("viewer-openWith"); sheet("panel")
            tap(all("app")[1]); compare(app.last("openWith"), ["openWith", id, "gimp", false])
        }
        function test_video_plays_elsewhere() {
            app.maker.insert(app.photos, 0, "clip.mp4", true); wait(50)
            tapTile(0); calm()
            verify(has("play")); compare(app.count("play"), 0)
            tapName("play"); compare(app.last("play")[1], app.photos.idAt(0))
        }
        function test_broken_picture_says_so() {
            app.maker.insert(app.photos, 0, "broken.jpg", false); wait(50)
            tapTile(0); calm()
            tryVerify(() => has("elsewhere"), 5000)
            swipe(-220); compare(viewer().currentId, app.photos.idAt(1))
        }
        function test_turning_the_phone() {
            look(4)
            const id = viewer().currentId
            stage.width = 712; stage.height = 360; wait(100)
            compare(viewer().currentId, id); compare(page().fileId, id)
            compare(page().mapToItem(shell, 0, 0).x, 0)
        }
        function test_opened_from_outside() {
            app.maker.insert(app.given, 0, "sent.jpg", false)
            app.shown(app.given.idAt(0)); wait(50)
            compare(get("viewerName").text, "sent.jpg")
            goBack(); verify(!shell.viewed); compare(stage.leaves, 0)
        }
    }
    UiCase {
        name: "Back"
        function init() { setup(60) }
        function test_one_level_at_a_time() {
            tapName("tab-albums"); calm()
            tap(all("albumTile")[0]); calm()
            compare(get("title").text, "Camera")
            lift(holdAt(middle(tile(1)))); wait(20)
            goBack(); compare(selection.count, 0); calm()
            look(1)
            tapName("viewer-details"); sheet("panel")
            goBack(); compare(shell.overlay, ""); verify(shell.viewed); calm()
            goBack(); verify(!shell.viewed); compare(app.albumId, "/a0"); calm()
            goBack(); compare(app.albumId, ""); compare(shell.tab, "albums")
            goBack(); compare(shell.tab, "photos"); compare(stage.leaves, 0)
            goBack(); compare(stage.leaves, 1)
        }
        function test_leaving_the_viewer_shows_where_one_is() {
            look(1)
            viewer().goTo(app.photos.idAt(50)); wait(30)
            goBack(); wait(30)
            tile(50)
        }
        function test_changing_tabs_ends_the_selection() {
            selection.selectAll()
            shell.go("albums"); compare(selection.count, 0)
        }
    }
}
