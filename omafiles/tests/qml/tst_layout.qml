import QtQuick
import QtTest

Item {
    width: 720; height: 720
    UiCase {
        id: test
        name: "Layout"
        readonly property var states: ["list", "grid", "selection", "search", "bars", "error", "empty", "trash", "trashSelection",
            "drawer", "menu", "create", "entry", "chosen", "sort", "openWith", "properties", "rename", "confirm", "ask",
            "previewText", "previewPdf", "previewImage", "previewFailed"]
        function init() { setup(24) }
        function put(state) {
            const longName = "A very long file name that goes on and on, holiday in Norway 2026 (final version).tar.gz"
            files.setProperty(1, "name", longName)
            app.crumbs = ["Home", "Documents", "A folder with a long name", "Invoices", "2026"].map((l, i) => ({ id: "/" + i, label: l }))
            app.title = "A folder with a long name"
            const subject = { fileId: files.get(1).fileId, name: longName, isDir: false }
            shell.remember(subject)
            switch (state) {
            case "grid": app.setPref("view", "grid"); break
            case "selection": selection.selectAll(); break
            case "search": shell.beginSearch(); break
            case "bars":
                app.clipboard = { count: 1234, move: true }
                app.job = { op: "copy", label: "Copying 1234 items to A folder", fraction: .4, name: longName, cancellable: true }
                app.toast("Moved 1234 items to the trash, and some could not be moved", true); break
            case "error": app.error = "You may not look into this folder. Ask its owner to let you in."; break
            case "empty": files.clear(); break
            case "trash": app.inTrash = true; break
            case "trashSelection": app.inTrash = true; selection.selectAll(); break
            case "entry": case "openWith": case "rename": shell.show(state, subject); break
            case "chosen": selection.set(subject.fileId, true); shell.show("chosen"); break
            case "properties":
                shell.show("properties", { ids: [subject.fileId] })
                app.propertiesChanged({ name: longName, where: "/home/u/" + "deeper/".repeat(12), kind: "archive", mime: "application/gzip", bytes: 123456789, modified: 1790000000, mode: 0o644, owner: "u", group: "u" }); break
            case "confirm": shell.act("forever", [subject.fileId]); break
            case "ask": app.ask = { name: longName, src: { size: 0, modified: 1790000000, is_dir: true }, dst: { size: 0, modified: 1780000000, is_dir: true } }; break
            case "list": break
            case "previewText": app.previewAnswer = { lines: [longName.repeat(5), "", "\tx"], cut: true }; shell.previewed = { fileId: "/x", name: longName, kind: "text" }; break
            case "previewPdf": app.previewAnswer = { pages: 3, ratio: 1.4 }; shell.previewed = { fileId: "/x", name: longName, kind: "pdf" }; break
            case "previewImage": shell.previewed = { fileId: "/x", name: longName, kind: "image" }; break
            case "previewFailed": app.previewAnswer = { error: "This PDF cannot be shown here. It may be damaged or need a password." }; shell.previewed = { fileId: "/x", name: longName, kind: "pdf" }; break
            default: shell.show(state)
            }
            still()
        }
        // Until nothing slides any more; how long that takes depends on the machine.
        function still() {
            let before = ""
            for (let i = 0; i < 40; i++) {
                wait(90)
                const places = []
                walk(shell, item => { if (item.objectName) { const at = item.mapToItem(shell, 0, 0); places.push(item.objectName, at.x, at.y, item.width, item.height) } })
                const now = places.join(" ")
                if (now === before) return
                before = now
            }
        }
        function sizes_data() {
            const out = []
            for (const [w, h] of [[320, 640], [360, 712], [712, 360], [360, 330]])
                for (const scale of [1, 1.3]) out.push({ tag: w + "x" + h + " font " + scale, w: w, h: h, scale: scale })
            return out
        }
        function test_everything_fits_data() { return sizes_data() }
        function test_everything_fits(data) {
            for (const state of states) {
                if (stage) stage.destroy()
                setup(24)
                stage.width = data.w; stage.height = data.h; stage.theme.fontScale = data.scale
                put(state)
                const where = state + " at " + data.tag + ": "
                const inPath = i => { for (; i; i = i.parent) if (i.objectName === "pathBar") return true; return false }
                walk(shell, item => {
                    if (!(item.width > 0 && item.height > 0)) return
                    const at = item.mapToItem(shell, 0, 0), label = item.objectName || item.text || String(item)
                    if (!inPath(item)) {
                        if (at.x < -.5 || at.x + item.width > data.w + .5) fail(where + label + " spans " + at.x + " to " + (at.x + item.width))
                        if (item instanceof Flickable && item.contentWidth > item.width + .5) fail(where + label + " scrolls sideways")
                    }
                    if (isTarget(item) && (item.width < 48 || item.height < 48)) fail(where + label + " is " + item.width + "x" + item.height)
                    if (item instanceof Text && item.text.trim() !== "" && item.paintedWidth > item.width + 1) fail(where + "text cut: " + item.text)
                    if (item instanceof Text && !item.truncated && item.paintedHeight > item.height + 1) fail(where + "text too tall: " + item.text)
                    if (item instanceof Text && item.text.trim() !== "" && item.width < 14) fail(where + "no room for: " + item.text)
                    if (item instanceof Text && item.textFormat !== Text.PlainText) fail(where + "not plain text: " + item.text)
                })
                for (const panel of all("panel")) {
                    const at = panel.mapToItem(shell, 0, 0)
                    verify(at.y >= 0 && at.y + panel.height <= data.h + .5, where + "panel leaves the window")
                }
                if (state === "list") for (const r of all("fileRow")) verify(r.height >= 64)
            }
        }
        function test_no_two_targets_overlap() {
            // Buttons side by side must not share ground. Whole-row and backdrop areas lie under theirs on purpose.
            for (const state of ["list", "selection", "bars", "search", "ask", "rename"]) {
                stage.destroy(); setup(24); stage.width = 320; stage.theme.fontScale = 1.3
                put(state)
                const spots = []
                walk(shell.overlay || app.ask ? all("panel")[0] : get("page"), i => {
                    if (isTarget(i) && !(i instanceof MouseArea) && i.objectName !== "add") { const p = i.mapToItem(shell, 0, 0); spots.push([p.x, p.y, i.width, i.height, i]) }
                })
                const clipped = spots.filter(s => { for (let p = s[4].parent; p; p = p.parent) if (p instanceof Flickable) return false; return true })
                for (let a = 0; a < clipped.length; a++) for (let b = a + 1; b < clipped.length; b++) {
                    const [ax, ay, aw, ah, ai] = clipped[a], [bx, by, bw, bh, bi] = clipped[b]
                    verify(ax + aw <= bx + .5 || bx + bw <= ax + .5 || ay + ah <= by + .5 || by + bh <= ay + .5, state + ": " + ai.text + " and " + bi.text)
                }
            }
        }
        function test_last_row_clears_the_add_button_data() { return [{ tag: "list", view: "list" }, { tag: "grid", view: "grid" }] }
        function test_last_row_clears_the_add_button(data) {
            app.setPref("view", data.view); wait(60)
            const flick = get(data.view === "grid" ? "tiles" : "rows")
            flick.contentY = flick.originY + flick.contentHeight + flick.bottomMargin - flick.height
            wait(60)
            const more = get("more", row(files.count - 1)), add = get("add")
            verify(more.mapToItem(shell, 0, more.height).y <= add.mapToItem(shell, 0, 0).y)
        }
        function test_path_bar_shows_the_current_folder() {
            put("list")
            const crumbs = all("crumb"), last = crumbs[crumbs.length - 1], bar = get("pathBar")
            verify(bar.contentWidth > bar.width)
            const x = last.mapToItem(bar, 0, 0).x
            verify(x >= 0 && x + last.width <= bar.width)
            const at = press(bar, 100, 24); drag(at, 200, 0); lift(at); wait(20)
            verify(bar.contentX < bar.contentWidth - bar.width, "it scrolls sideways")
            compare(app.count("open"), 0)
        }
        function test_many_files_few_delegates() {
            stage.fill(5000)
            wait(60)
            const rows = get("rows")
            compare(rows.count, 5000)
            let most = 0
            const alive = () => { let n = 0; for (const c of rows.contentItem.children) if (c.objectName === "fileRow") n++; return n }
            for (let i = 0; i < 200; i++) { rows.contentY = i * 1700; if (i % 10 === 0) wait(1); most = Math.max(most, alive()) }
            rows.positionViewAtEnd(); wait(30)
            verify(row(4999))
            verify(most < 45, most + " delegates for " + Math.ceil(rows.height / 72) + " rows on screen")
        }
    }
}
