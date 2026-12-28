// SPDX-License-Identifier: MIT
// Pictures of the main screens, with OMAKIT_SHOTS set. Not a test: nothing is compared.
import QtQuick
import QtTest

Item {
    width: 720; height: 720
    ClockCase {
        name: "Shots"
        function init_data() { return [{ tag: "dark", light: false }, { tag: "light", light: true }] }
        function shoot(name, state, data, w, h, scale) {
            setup()
            stage.theme.light = data.light; stage.width = w || 360; stage.height = h || 712; stage.theme.fontScale = scale || 1
            put(state); wait(200)
            let done = false
            verify(stage.grabToImage(r => { verify(r.saveToFile("@OUT@/" + name + "-" + data.tag + ".png")); done = true }, Qt.size(stage.width * 2, stage.height * 2)))
            tryVerify(() => done, 5000)
        }
        function test_shots(data) {
            shoot("01-alarms", "alarms", data); shoot("02-new", "new", data); shoot("03-edit", "edit", data)
            shoot("04-ring", "ring", data); shoot("05-timer", "timerSetup", data); shoot("06-timers", "timers", data)
            shoot("07-stopwatch", "laps", data); shoot("08-notes", "notes", data); shoot("09-settings", "settings", data)
            if (data.light) return
            shoot("10-sound", "sound", data); shoot("11-ring-many", "ringMany", data); shoot("12-none", "none", data); shoot("13-undo", "undo", data)
            shoot("20-alarms-landscape", "alarms", data, 712, 360); shoot("21-edit-landscape", "edit", data, 712, 360); shoot("22-ring-landscape", "ring", data, 712, 360)
            shoot("23-timer-landscape", "timerSetup", data, 712, 360); shoot("24-stopwatch-landscape", "laps", data, 712, 360)
            shoot("30-alarms-large", "alarms", data, 320, 640, 1.3); shoot("31-edit-large", "edit", data, 320, 640, 1.3); shoot("32-ring-large", "ringMany", data, 320, 640, 1.3); shoot("33-timers-large", "timers", data, 320, 640, 1.3)
        }
    }
}
