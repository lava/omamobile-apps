// SPDX-License-Identifier: MIT
import QtQuick
import QtTest
import Omakit.Test

Item {
    width: 720; height: 720
    TouchCase {
        id: chat
        name: "Chat"
        stageMaker: Component { Stage {} }
        function init() { makeStage() }
        function say(text) { get("input").text = text; tapName("go") }

        function test_starts_with_the_last_model() {
            stage.kept = "b"
            stage.tell({ event: "models", models: stage.models })
            compare(stage.last.model, "b")
            stage.loaded("b")
            compare(get("modelName").text, "Qwen3.5 2B"); compare(get("status").text, "Ready")
            verify(!has("busy"))
        }
        function test_a_conversation() {
            stage.begin()
            say("  timer 5 min "); compare(stage.last.text, "timer 5 min"); compare(get("input").text, "")
            const n = stage.sent.length
            keyClick(Qt.Key_Return); compare(stage.sent.length, n, "nothing is sent while it answers")
            stage.tell({ event: "tool", name: "timer_set", ok: true, arguments: {}, result: { id: "t1", label: "", rings: "Thu 14:10" } })
            stage.tell({ event: "text", text: "\n It rings " }); stage.tell({ event: "text", text: "at 14:10." })
            stage.tell({ event: "stats", seconds: 4, first: 1.5, write_rate: 14.2 }); stage.tell({ event: "idle", model: "a", more: false })
            settle()
            compare(get("entry-tool").parent.head, "Timer set"); compare(get("entry-tool").parent.body, "Thu 14:10")
            compare(get("entry-model").parent.body, "It rings at 14:10.")
            tapName("fresh"); compare(stage.last.do, "clear"); settle(); verify(!has("entry-user"))
        }
        function test_lists_start_with_names() {
            stage.begin()
            stage.tell({ event: "tool", name: "call_history", ok: true, arguments: {}, result: [{ call: "incoming, missed", when: "Thu 12:05", who: "Anna" }, { call: "outgoing", who: "Tom" }] }); settle()
            compare(get("entry-tool").parent.body, "Anna · incoming, missed · Thu 12:05\nTom · outgoing")
        }
        function test_failed_tools_say_so() {
            stage.begin(); say("x")
            stage.tell({ event: "tool", name: "timer_set", ok: false, arguments: {}, result: "no" }); settle()
            compare(get("entry-tool").parent.head, "Timer not set")
        }
        function test_stop() {
            stage.begin(); say("x"); tapName("go"); compare(stage.last.do, "stop")
            stage.tell({ event: "stopped" }); stage.tell({ event: "idle", model: "a", more: false }); settle()
            compare(get("entry-bad").parent.body, "Stopped")
        }
        function test_switch() {
            stage.begin(); tapName("switcher"); sheet("model-b")
            verify(!get("model-c").enabled, "not installed")
            tapName("model-b"); compare(stage.last.model, "b"); compare(get("modelName").text, "Qwen3.5 2B")
            verify(!get("go").enabled)
            stage.loaded("b"); compare(stage.kept, "b")
            tapName("switcher"); sheet("unload"); tapName("unload"); compare(stage.last.do, "unload")
        }
        function test_confirm_data() { return [{ tag: "yes" }, { tag: "no" }, { tag: "back" }, { tag: "beside" }] }
        function test_confirm(data) {
            stage.begin(); say("x")
            stage.tell({ event: "confirm", title: "Delete this event?", message: "Dentist", accept: "Delete" }); calm()
            const n = stage.sent.length
            if (data.tag === "yes") tapName("acceptButton")
            else if (data.tag === "no") tapName("cancelButton")
            else if (data.tag === "back") goBack()
            else tap(shell, 20, 60)
            compare(stage.sent.length, n + 1); compare(stage.last.do, "answer"); compare(stage.last.yes, data.tag === "yes")
            verify(!has("confirmText")); compare(stage.leaves, 0)
        }
        function test_it_dies_and_comes_back() {
            stage.begin(); say("x"); stage.tell({ event: "gone" })
            verify(!get("go").enabled)
            stage.begin(); compare(get("status").text, "Ready")
        }
        function test_fits_data() { return [{ tag: "phone", w: 360, h: 712, s: 1 }, { tag: "keyboard", w: 360, h: 360, s: 1 }, { tag: "large", w: 320, h: 640, s: 1.3 }] }
        function test_fits(data) {
            stage.width = data.w; stage.height = data.h; stage.theme.fontScale = data.s
            stage.begin(); say("x".repeat(300))
            for (let i = 0; i < 12; i++) stage.tell({ event: "tool", name: "note_read", ok: true, arguments: {}, result: "line " + i })
            wait(100)
            walk(shell, i => { if (isTarget(i)) { const p = i.mapToItem(shell, 0, 0); verify(p.x >= 0 && p.x + i.width <= shell.width + .5, i.objectName) } })
            verify(get("talk").atYEnd, "follows what is new")
        }
    }
}
