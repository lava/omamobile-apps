// SPDX-License-Identifier: MIT
// Swipes only scroll, and what rings cannot be ended by accident.
import QtQuick
import QtTest

Item {
    width: 720; height: 720
    ClockCase {
        name: "Touch"
        function init() { setup() }
        function test_swiping_over_alarms_only_scrolls() {
            const many = []
            for (let i = 0; i < 30; i++) many.push(app.alarm("a" + i, "0" + i % 10 + ":" + (10 + i), app.week, "Nr " + i))
            app.set({ alarms: many }); wait(50)
            const list = get("alarmList")
            for (const name of ["openAlarm", "alarmSwitch"]) for (const [dx, dy] of [[0, -200], [0, 150], [-150, 0], [120, 10]]) {
                const at = press(all(name)[4]); drag(at, dx, dy); wait(100); lift(at); wait(30)
                if (dy === -200) verify(list.contentY > list.originY + 100)
            }
            compare(app.calls.length, 0); verify(!shell.editing); compare(shell.tab, 0)
        }
        function test_sideways_does_not_change_the_tab() {
            for (const tab of [0, 1, 2]) {
                shell.tab = tab; wait(30)
                const at = press(get("tabPage"), 300, 300); drag(at, -250, 0); lift(at); wait(30)
                compare(shell.tab, tab)
            }
        }
        function test_swiping_over_buttons_does_nothing() {
            put("timers")
            for (const name of ["holdTimer", "moreTimer", "endTimer", "add", "tab-alarms"]) {
                const at = press(all(name)[0]); drag(at, 0, -60); lift(at); wait(20)
            }
            compare(app.calls.length, 0); compare(shell.tab, 1)
        }

        // --- Ringing
        function slide(name) { return get(name, get("ringCard")) }
        function test_only_a_full_slide_counts() {
            put("ring")
            for (const name of ["snoozeSlide", "dismissSlide"]) {
                const s = slide(name)
                // Taps and long presses anywhere, short slides, slides across the track without the handle, up and down.
                tap(s); tap(s, 30, 38); tap(s, s.width - 20, 38)
                let at = press(s, 38, 38); wait(700); lift(at)
                at = press(s, 38, 38); drag(at, s.width * .4, 0); lift(at); wait(20)
                at = press(s, s.width / 2, 38); drag(at, s.width / 2 - 10, 0); lift(at); wait(20)
                at = press(s, 38, 38); drag(at, 0, -200); lift(at); wait(20)
                // All the way, and back again.
                at = press(s, 38, 38); drag(at, s.width - 80, 0); drag(at, -(s.width - 80), 0); lift(at); wait(20)
                compare(app.calls.length, 0, name)
                wait(250)
                compare(get("handle", s).x, 6)
            }
            const s = slide("dismissSlide")
            let at = press(s, 38, 38); drag(at, s.width - 80, 0); lift(at)
            compare(app.calls.length, 1); compare(app.last().op, "dismiss"); compare(app.last().id, "a1")
            const z = slide("snoozeSlide")
            at = press(z, 38, 38); drag(at, z.width - 80, 40); lift(at)
            compare(app.last().op, "snooze")
        }
        function test_random_touches_end_nothing() {
            put("ring")
            const card = get("ringCard")
            let seed = 7
            const dice = n => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed % n }
            for (let i = 0; i < 60; i++) {
                const at = press(card, 10 + dice(340), 10 + dice(690))
                drag(at, dice(120) - 60, dice(300) - 150, 3); lift(at)
            }
            compare(app.calls.length, 0)
        }
        function test_all_that_ring_are_dismissed_but_no_later_one() {
            put("ringMany")
            const s = slide("dismissSlide")
            const at = press(s, 38, 38); drag(at, s.width - 80, 0); lift(at)
            compare(app.calls.map(c => c.id).join(), "a1,t2,a3,a4")
        }
        function test_back_hides_and_does_not_dismiss() {
            put("ring")
            goBack()
            verify(!has("ringCard")); compare(app.calls.length, 0); compare(stage.leaves, 0)
            verify(has("ringingNote"))
            app.set({ ringing: [app.ring("a1", "Work"), app.ring("a2", "")] }); wait(30)
            verify(has("ringCard"), "another one shows itself")
        }
        function test_it_covers_whatever_was_open() {
            tapName("add"); calm(); tapName("labelRow"); calm()
            app.set({ ringing: [app.ring("a1", "Work")] }); wait(30)
            verify(has("ringCard")); compare(shell.overlay, "")
            app.set({}); wait(30)
            verify(!has("ringCard")); verify(shell.editing, "the unsaved alarm is still there")
        }
        function test_opened_only_for_ringing() {
            shell.onlyForRing = true
            put("ring"); compare(stage.leaves, 0)
            app.set({}); wait(30); compare(stage.leaves, 1)
            setup()
            shell.onlyForRing = true
            app.set({}); wait(30); compare(stage.leaves, 1, "nothing rings any more")
            setup()
            shell.onlyForRing = true
            put("ring"); goBack(); calm(); tapName("add"); wait(30); verify(shell.editing)
            app.set({}); wait(30); compare(stage.leaves, 0)
        }
    }
}
