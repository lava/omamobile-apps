// SPDX-License-Identifier: MIT
import QtQuick
import QtTest

Item {
    width: 720; height: 720
    ClockCase {
        name: "Layout"
        function sizes() {
            const out = []
            for (const [w, h] of [[360, 712], [320, 640], [712, 360], [360, 400]])
                for (const scale of [1, 1.3]) out.push({ tag: w + "x" + h + " font " + scale, w: w, h: h, scale: scale })
            return out
        }
        function test_everything_fits_data() { return sizes() }
        function test_everything_fits(data) {
            for (const state of states) {
                setup()
                stage.width = data.w; stage.height = data.h; stage.theme.fontScale = data.scale
                put(state)
                const where = state + " at " + data.tag + ": "
                // A wheel shows parts of numbers above and below on purpose.
                const inWheel = i => { for (; i; i = i.parent) if (i.objectName === "wheelPath") return true; return false }
                walk(shell, item => {
                    if (!(item.width > 0 && item.height > 0) || inWheel(item) || item.opacity === 0) return
                    const at = item.mapToItem(shell, 0, 0), label = item.objectName || item.text || String(item)
                    if (at.x < -.5 || at.x + item.width > data.w + .5) fail(where + label + " spans " + at.x + " to " + (at.x + item.width))
                    if (item instanceof Flickable && item.contentWidth > item.width + .5) fail(where + label + " scrolls sideways")
                    if (item instanceof Flickable && item.height < 48) fail(where + label + " is only " + item.height + " high")
                    if (isTarget(item) && (item.width < 48 || item.height < 48)) fail(where + label + " is " + item.width + "x" + item.height)
                    if (item instanceof Text && item.text.trim() !== "" && item.fontSizeMode === Text.FixedSize && item.paintedWidth > item.width + 1) fail(where + "text cut: " + item.text)
                    if (item instanceof Text && !item.truncated && item.paintedHeight > item.height + 1) fail(where + "text too tall: " + item.text)
                    if (item instanceof Text && item.text.trim() !== "" && item.width < 14) fail(where + "no room for: " + item.text)
                    if (item instanceof Text && item.textFormat !== Text.PlainText) fail(where + "not plain text: " + item.text)
                })
                for (const panel of all("panel")) {
                    const at = panel.mapToItem(shell, 0, 0)
                    verify(at.y >= 0 && at.y + panel.height <= data.h + .5, where + "panel leaves the window")
                }
            }
        }
        // What does not scroll must be in the window and must not lie on top of something else.
        function test_targets_are_apart_data() { return sizes() }
        function test_targets_are_apart(data) {
            for (const state of ["alarms", "new", "edit", "timerSetup", "stopwatch", "laps", "ring", "ringMany"]) {
                setup()
                stage.width = data.w; stage.height = data.h; stage.theme.fontScale = data.scale
                put(state)
                const spots = []
                const top = has("ringCard") ? get("ringCard") : shell.editing ? get("editor") : get("page")
                walk(top, i => {
                    const named = isTarget(i) && i.objectName !== "" && i.objectName !== "add"
                    for (let p = i.parent; named && p; p = p.parent) if (p instanceof Flickable || p.objectName === "wheelPath") return
                    if (named) { const p = i.mapToItem(shell, 0, 0); spots.push([p.x, p.y, i.width, i.height, i.objectName]) }
                })
                if (shell.editing) for (const w of [0, 1]) { const i = get("wheel" + w), p = i.mapToItem(shell, 0, 0); spots.push([p.x, p.y, i.width, i.height, "wheel" + w]) }
                for (const [x, y, w, h, name] of spots) verify(y >= -.5 && y + h <= data.h - 8, state + " " + data.tag + ": " + name + " from " + y + " to " + (y + h))
                for (let a = 0; a < spots.length; a++) for (let b = a + 1; b < spots.length; b++) {
                    const [ax, ay, aw, ah, an] = spots[a], [bx, by, bw, bh, bn] = spots[b]
                    verify(ax + aw <= bx + .5 || bx + bw <= ax + .5 || ay + ah <= by + .5 || by + bh <= ay + .5, state + " " + data.tag + ": " + an + " and " + bn)
                }
            }
        }
        function test_the_last_alarm_clears_the_add_button() {
            setup()
            const many = []
            for (let i = 0; i < 20; i++) many.push(app.alarm("a" + i, "0" + i % 10 + ":" + (10 + i), [], ""))
            app.set({ alarms: many }); wait(50)
            const list = get("alarmList")
            list.positionViewAtEnd(); list.contentY = list.originY + list.contentHeight + list.bottomMargin - list.height; wait(50)
            const last = all("alarmSwitch").reduce((a, b) => a.mapToItem(shell, 0, 0).y > b.mapToItem(shell, 0, 0).y ? a : b)
            verify(last.mapToItem(shell, 0, last.height).y <= get("add").mapToItem(shell, 0, 0).y)
        }
    }
}
