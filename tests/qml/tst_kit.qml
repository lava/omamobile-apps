// SPDX-License-Identifier: MIT
import QtQuick
import QtTest
import Omakit.Test

Item {
    width: 720; height: 720
    TouchCase {
        name: "Kit"
        stageMaker: Component { Stage {} }
        function init() { makeStage() }

        function test_sheet_dialog_toast() {
            tapName("menuButton"); sheet("action-copy")
            choose("copy")
            verify(!has("action-copy"))
            compare(get("toastText").text, "Copied")
            tapName("undo")
            compare(get("toastText").text, "Undone")
            tapName("menuButton"); calm()
            choose("delete")
            compare(get("confirmText").text, "This cannot be undone.")
            tapName("acceptButton")
            verify(!has("confirmText"))
            compare(get("toastText").text, "Deleted")
        }
        function test_a_swipe_is_no_tap() {
            const at = press(get("menuButton"))
            drag(at, 0, 12); drag(at, 0, 12); drag(at, 0, -24)
            lift(at); wait(20)
            verify(!has("action-copy"))
        }
        function test_shade_closes_but_not_at_once() {
            tapName("menuButton")
            tap(shell, 100, 60)
            verify(has("action-copy"), "the second half of a double tap")
            calm()
            tap(shell, 100, 60)
            verify(!has("action-copy"))
        }
        function test_back() {
            tapName("menuButton"); calm()
            goBack(); verify(!has("action-copy")); compare(stage.leaves, 0)
            goBack(); compare(stage.leaves, 1)
        }
        function test_targets_fit_data() { return [{ tag: "phone", w: 360, h: 712, s: 1 }, { tag: "narrow", w: 320, h: 480, s: 1.3 }, { tag: "sideways", w: 712, h: 320, s: 1.3 }] }
        function test_targets_fit(data) {
            stage.width = data.w; stage.height = data.h; stage.theme.fontScale = data.s
            tapName("menuButton"); wait(400)
            let seen = 0
            walk(shell, i => {
                if (!isTarget(i)) return
                seen++
                const p = i.mapToItem(stage, 0, 0)
                verify(i.width >= 48 && i.height >= 48, i + " " + i.width + "x" + i.height)
                verify(p.x >= 0 && p.x + i.width <= data.w, i + " sticks out")
            })
            verify(seen > 3)
        }
    }
}
