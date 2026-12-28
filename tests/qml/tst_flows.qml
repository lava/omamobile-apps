// SPDX-License-Identifier: MIT
import QtQuick
import QtTest

Item {
    width: 720; height: 720
    ClockCase {
        name: "Flows"
        function init() { setup() }
        function wheel(i) { return get("wheel" + i) }
        function numberOf(w, n) { return all("number", w).find(x => x.text === String(n).padStart(2, "0")) }

        function test_the_switch_and_only_the_switch() {
            tap(all("alarmSwitch")[1])
            compare(app.calls.length, 1)
            compare(app.last().op, "disable"); compare(app.last().id, "a1")
            tap(all("alarmSwitch")[2])
            compare(app.last().op, "enable"); compare(app.last().id, "a2")
            verify(!shell.editing)
        }
        function test_alarms_are_in_order_of_the_day() {
            compare(all("openAlarm").slice(0, 3).map(a => a.text.slice(0, 5)).join(), "05:20,06:45,07:30")
            verify(all("when")[1].text.includes("8 h 35 min"), all("when")[1].text)
            compare(get("titleDetail").text, "Next in 8 h 35 min")
        }
        function test_new_alarm() {
            tapName("add"); calm()
            verify(shell.editing)
            compare(get("title", get("editor")).text, "New alarm")
            compare(wheel(0).value, 7); compare(wheel(1).value, 0)
            // A tap on the number below brings it to the middle.
            tap(numberOf(wheel(0), 8)); still()
            compare(wheel(0).value, 8)
            tap(numberOf(wheel(1), 59)); still()
            compare(editor().time, "08:59")
            tapName("day-mon"); tapName("day-wed"); tapName("day-mon")
            compare(get("dayWords").text, "Wed")
            compare(get("titleDetail", get("editor")).text, "Rings in 1 day 10 h 49 min")
            tapName("saveButton")
            compare(app.count("add"), 1)
            const r = app.last()
            compare(r.time, "08:59"); compare(r.days, "wed"); compare(r.sound, "dawn"); compare(r.vibrate, true); compare(r.snooze_minutes, 9)
            verify(!shell.editing)
            compare(get("toastText").text, "Rings in 9 h 20 min")
        }
        function test_new_alarm_where_there_is_little_height() {
            stage.width = 712; stage.height = 360; wait(50)
            verify(!has("add"))
            tapName("headButton2"); calm()
            verify(shell.editing)
        }
        function test_once() {
            tapName("add"); calm()
            compare(get("titleDetail", get("editor")).text, "Rings in 8 h 50 min")
            tapName("saveButton")
            compare(app.last().days, "once")
        }
        function test_the_wheel_spins_and_snaps() {
            tapName("add"); calm()
            const w = wheel(1)
            const at = press(w, w.width / 2, w.height / 2); drag(at, 0, -w.rowHeight * 2 - 10, 20); wait(120); lift(at)
            still()
            verify(w.value >= 2 && w.value <= 4, w.value)
            compare(editor().time, "07:" + String(w.value).padStart(2, "0"))
            compare(app.calls.length, 0)
        }
        function test_edit_a_label_leaves_the_time_out() {
            tap(get("openAlarm", all("alarmRow")[1])); calm()
            compare(wheel(0).value, 6); compare(wheel(1).value, 45)
            verify(!get("saveButton").enabled)
            tapName("labelRow"); calm()
            get("labelField").text = "Early shift"
            tapName("acceptButton"); calm()
            tapName("saveButton")
            const r = app.last()
            compare(r.op, "edit"); compare(r.id, "a1"); compare(r.label, "Early shift")
            verify(!("time" in r) && !("days" in r) && !("date" in r))
        }
        function test_a_date_is_kept_until_days_are_touched() {
            tap(get("openAlarm", all("alarmRow")[0])); calm()
            compare(get("dayWords").text, "Wed 30 Dec 2026")
            tap(numberOf(wheel(0), 6)); still()
            tapName("saveButton")
            compare(app.last().date, "2026-12-30"); compare(app.last().time, "06:20"); verify(!("days" in app.last()))
            calm()
            tap(get("openAlarm", all("alarmRow")[0])); calm()
            tapName("day-fri"); tapName("saveButton")
            compare(app.last().days, "fri"); verify(!("date" in app.last()))
        }
        function test_sound_is_played_and_stopped() {
            tapName("add"); calm()
            tapName("soundRow"); calm()
            choose("1")
            compare(app.last().op, "sample"); compare(app.last().sound, "bells")
            goBack()
            compare(app.last().op, "sample"); verify(!("sound" in app.last()))
            compare(editor().sound, "bells")
            verify(shell.editing)
        }
        function test_delete_and_undo() {
            tap(get("openAlarm", all("alarmRow")[1])); calm()
            tap(get("headButton", get("editor")))
            compare(app.last().op, "remove"); compare(app.last().id, "a1")
            verify(!shell.editing)
            tapName("undo")
            compare(app.last().op, "add"); compare(app.last().time, "06:45"); compare(app.last().days, "mon,tue,wed,thu,fri"); compare(app.last().label, "Work")
        }
        function test_skip() {
            shell.editAlarm(app.state.alarms[0]); calm()
            const list = get("editOptions"); list.contentY = list.contentHeight - list.height; wait(30)
            tapName("skipRow")
            compare(app.last().op, "skip_next"); compare(app.last().undo, false)
        }
        function test_back_goes_one_level_at_a_time() {
            shell.editAlarm(app.state.alarms[0]); calm()
            tapName("labelRow"); calm()
            goBack(); compare(shell.overlay, ""); verify(shell.editing)
            tapName("day-sat")
            goBack(); compare(shell.overlay, "confirm"); verify(shell.editing)
            goBack(); compare(shell.overlay, ""); verify(shell.editing); calm()
            tapName("backButton"); calm()
            tapName("acceptButton"); verify(!shell.editing)
            compare(stage.leaves, 0); compare(app.calls.length, 0)
            tapName("headButton"); calm()
            tapName("set-volume"); calm(); compare(shell.overlay, "value")
            goBack(); compare(shell.overlay, "")
            goBack(); compare(stage.leaves, 1)
        }
        function test_leaving_an_unchanged_alarm_asks_nothing() {
            shell.editAlarm(app.state.alarms[0]); calm()
            goBack(); verify(!shell.editing); compare(shell.overlay, "")
            tapName("add")
            verify(!shell.editing, "a double tap does not go on to the next screen")
        }
        function test_settings() {
            tapName("headButton"); calm()
            tapName("set-ramp"); calm(); choose("3")
            compare(app.last().op, "settings"); compare(app.last().ramp_seconds, 60)
            compare(shell.overlay, "settings")
        }
        function test_timers() {
            tapName("tab-timer"); wait(50)
            const before = JSON.stringify(app.last() || null)
            for (const usual of [60, 3, 10]) { tapName("usual-" + usual); still() }
            compare(JSON.stringify(app.last() || null), before, "a usual length starts nothing by itself")
            compare(wheel(0).value, 0); compare(wheel(1).value, 10); compare(wheel(2).value, 0)
            tap(numberOf(wheel(1), 11)); still()
            tapName("startTimer")
            compare(app.last().length, "0h11m0s")
            put("timers")
            compare(all("timeLeft").map(t => t.text).join(), "7:12,1:02:05")
            tap(all("holdTimer")[0]); compare(app.last().op, "pause"); compare(app.last().id, "t1")
            tap(all("holdTimer")[1]); compare(app.last().op, "resume"); compare(app.last().id, "t2")
            tap(all("moreTimer")[0]); compare(app.last().op, "extend")
            tap(all("endTimer")[0]); compare(app.last().op, "remove")
            tapName("add"); calm()
            verify(shell.addingTimer)
            goBack(); verify(!shell.addingTimer); compare(stage.leaves, 0)
        }
        function test_the_countdown_moves() {
            put("timers")
            app.clock += 12000; wait(400)
            compare(all("timeLeft").map(t => t.text).join(), "7:00,1:02:05")
        }
        function test_stopwatch() {
            tapName("tab-stopwatch"); wait(50)
            verify(!get("lapButton").enabled)
            tapName("runButton"); verify(watch.running)
            watch.at = 61230; tapName("lapButton"); compare(watch.laps.length, 1)
            watch.at = 100000; tapName("runButton"); verify(!watch.running)
            compare(get("elapsed").text, "01:40.00")
            compare(get("runButton").text, "Go on")
            tapName("lapButton"); compare(watch.laps.length, 0); compare(get("elapsed").text, "00:00.00")
        }
        function test_notes() {
            put("notes")
            tap(get("noteButton", get("missedNote")))
            compare(app.last().op, "clear_missed"); compare(app.last().id, "a1")
            tap(get("noteButton", get("ringingNote")))
            verify(has("ringCard"))
        }
        function test_a_snooze_can_be_ended() {
            verify(get("snoozedNote"))
            app.set({ alarms: [app.state.alarms[4]], ringing: app.state.ringing }); wait(30)
            compare(get("when").text, "Snoozed, rings in 6 min")
            tap(get("noteButton", get("snoozedNote")))
            compare(app.last().op, "dismiss"); compare(app.last().id, "a5")
        }
        function test_news_do_not_move_the_list() {
            const list = get("alarmList"), many = []
            app.set({}); wait(30)
            for (let i = 0; i < 20; i++) many.push(app.alarm("a" + i, "0" + i % 10 + ":" + (10 + i), [], ""))
            app.set({ alarms: many, problems: ["x"] }); wait(50)
            compare(list.contentY, 0, "a note that comes is in sight")
            verify(get("problemNote").mapToItem(list, 0, 0).y >= 0)
            list.contentY = 500
            app.set({ alarms: many.map(a => Object.assign({}, a, { enabled: false })), problems: ["x"] }); wait(50)
            compare(list.contentY, 500)
        }
        function test_no_service() {
            put("offline")
            verify(has("problemNote")); verify(!has("add")); verify(!has("noAlarms"))
        }
        function test_what_goes_wrong_is_said() {
            app.failed("Alarms cannot be saved: disk full")
            compare(get("toastText").text, "Alarms cannot be saved: disk full")
        }
    }
}
