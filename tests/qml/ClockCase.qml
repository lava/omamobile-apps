// SPDX-License-Identifier: MIT
import QtQuick
import Omakit.Test

TouchCase {
    id: self
    readonly property var app: stage ? stage.app : null
    readonly property var watch: stage ? stage.stopwatch : null
    stageMaker: Component { Stage {} }
    function setup() { if (stage) stage.destroy(); makeStage() }
    function editor() { return get("editor").item }
    // Until nothing slides any more; how long that takes depends on the machine.
    function still() {
        let before = ""
        for (let i = 0; i < 40; i++) {
            wait(90)
            const places = []
            walk(shell, item => { const at = item.mapToItem(shell, 0, 0); places.push(at.x, at.y, item.width, item.height) })
            const now = places.join(" ")
            if (now === before) return
            before = now
        }
    }
    function put(state) {
        switch (state) {
        case "alarms": break
        case "none": app.set({}); break
        case "notes":
            app.set({ alarms: [app.alarm("a1", "06:45", app.week, "Work", { state: "ringing", note: "There is no 02:30 on that day, as the clocks change. It rings at 03:30." })],
                missed: [{ id: "a1", kind: "alarm", label: "Work", due: app.moment(-900), reason: "too_late", times: 3 }], problems: ["Alarms cannot be saved: No space left on device (os error 28)"], ringing: [app.ring("a1", "Work")] })
            shell.ringHidden = true; break
        case "offline": app.connected = false; app.state = {}; break
        case "new": shell.editAlarm(null); break
        case "edit": shell.editAlarm(app.state.alarms[3]); break
        case "date": shell.editAlarm(app.state.alarms[2]); break
        case "label": case "sound": case "snooze": shell.editAlarm(app.state.alarms[2]); still(); shell.show(state, editor()); break
        case "discard": shell.editAlarm(app.state.alarms[2]); editor().label = "x"; shell.back(); break
        case "settings": case "about": case "defaultSound": shell.show(state); break
        case "value": shell.show("value", { key: "volume", title: "Alarm volume", values: [{ value: 80, label: "80 %" }, { value: 100, label: "100 %" }] }); break
        case "timerSetup": shell.tab = 1; break
        case "timers": app.set({ timers: [app.timer("t1", 10, 432, "Tea"), app.timer("t2", 90, 3725, "Bread in the oven with a long name", { state: "paused" })] }); shell.tab = 1; break
        case "newTimer": put("timers"); shell.addingTimer = true; break
        case "stopwatch": shell.tab = 2; break
        case "laps": watch.laps = [61230, 125870, 3725990]; watch.at = 3745120; shell.tab = 2; break
        case "toast": app.saved({ alarm: { enabled: true, next: app.moment(560) } }); break
        case "undo": shell.removeAlarm(app.state.alarms[0]); break
        case "ring": app.set({ ringing: [app.ring("a1", "Work")] }); break
        case "ringMany": app.set({ ringing: [app.ring("a1", "Train to Hamburg, platform 7, do not forget the tickets"), app.ring("t2", "", { kind: "timer" }), app.ring("a3", "Medicine"), app.ring("a4", "Work")] }); break
        default: fail("no state " + state)
        }
        still()
    }
    readonly property var states: ["alarms", "none", "notes", "offline", "new", "edit", "date", "label", "sound", "snooze", "discard", "settings", "about", "defaultSound", "value",
        "timerSetup", "timers", "newTimer", "stopwatch", "laps", "toast", "undo", "ring", "ringMany"]
}
