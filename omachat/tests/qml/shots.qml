// SPDX-License-Identifier: MIT
// Pictures of the main screens, with OMAKIT_SHOTS set. Not a test: nothing is compared.
import QtQuick
import QtTest
import Omakit.Test

Item {
    width: 720; height: 720
    TouchCase {
        name: "Shots"
        stageMaker: Component { Stage {} }
        function shoot(name, light) {
            stage.theme.light = light; wait(350)
            let done = false
            verify(stage.grabToImage(r => { verify(r.saveToFile("@OUT@/" + name + ".png")); done = true }, Qt.size(stage.width * 2, stage.height * 2)))
            tryVerify(() => done, 5000)
        }
        function test_shots() {
            makeStage(); stage.begin(); shoot("1-empty", false)
            const say = t => { get("input").text = t; tapName("go") }
            say("Set a pasta timer for 10 minutes")
            stage.tell({ event: "tool", name: "timer_set", ok: true, arguments: {}, result: { id: "t1", label: "Pasta", rings: "Thu 31 Dec 2026 14:15" } })
            stage.tell({ event: "text", text: "Your pasta timer is set. It rings at 14:15." })
            stage.tell({ event: "stats", seconds: 4.2, first: 1.5, write_rate: 14.2 }); stage.tell({ event: "idle", model: "a", more: false })
            say("What do I have tomorrow?")
            stage.tell({ event: "tool", name: "calendar_list", ok: true, arguments: {}, result: [{ id: "e1", title: "Dentist", date: "2027-01-01", time: "10:00-10:30" }, { id: "e2", title: "Dinner with Sam", date: "2027-01-01", time: "19:00-21:00", location: "Luigi's" }] })
            stage.tell({ event: "text", text: "You have the dentist at 10:00 and dinner with Sam at 19:00." })
            shoot("2-talk", false); shoot("3-talk-light", true)
            stage.tell({ event: "confirm", title: "Delete this event?", message: "Dentist\nFri 2027-01-01, 10:00-10:30", accept: "Delete" }); shoot("4-confirm", false)
            tapName("cancelButton"); stage.tell({ event: "idle", model: "a", more: false })
            tapName("switcher"); shoot("5-models", false)
        }
    }
}
