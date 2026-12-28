import QtQuick
import QtTest

Item {
    width: 720; height: 720
    UiCase {
        name: "Layout"
        readonly property var states: ["photos", "months", "scrolling", "selection", "toast", "reading", "empty", "nowhere", "albums", "noAlbums", "album",
            "menu", "viewer", "viewerToast", "video", "broken", "details", "openWith"]
        function put(state) {
            const longName = "A very long file name that goes on and on, holiday in Norway 2026 (final version).jpg"
            app.undoLabel = "Delete “" + longName + "”"
            switch (state) {
            case "months": app.setMonths(true); break
            case "scrolling": rows().contentY = 400; { const at = pressAt(middle(all("tile")[4])); drag(at, 0, -60); lift(at) } break
            case "selection": selection.selectAll(); break
            case "toast": app.toast("1234 items moved to the trash. 3 items failed: “" + longName + "”: You do not have permission.", true); break
            case "reading": app.complete = false; app.waiting = 9876; wait(400); break
            case "empty": stage.fill(0); break
            case "nowhere": stage.fill(0); app.hasPlaces = false; break
            case "albums": shell.go("albums"); break
            case "noAlbums": stage.fill(0); shell.go("albums"); break
            case "album": app.openAlbum("/a2"); break
            case "menu": shell.show("menu"); break
            case "viewer": app.maker.insert(app.photos, 0, longName, false); shell.look(app.photos, 0); break
            case "viewerToast": shell.look(app.photos, 0); app.toast("1 item moved to the trash.", true); break
            case "video": app.maker.insert(app.photos, 0, "clip.mp4", true); shell.look(app.photos, 0); break
            case "broken": app.maker.insert(app.photos, 0, "broken.jpg", false); shell.look(app.photos, 0); wait(200); break
            case "details": app.info = Object.assign({}, app.info, { name: longName, where: "~/Pictures/" + "deeper/".repeat(12) }); shell.show("details", { id: "x" }); break
            case "openWith": shell.show("openWith", { id: "x" }); break
            }
            wait(300)
        }
        function test_everything_fits_data() {
            const out = []
            for (const [w, h] of [[320, 640], [360, 712], [712, 360]])
                for (const scale of [1, 1.3]) out.push({ tag: w + "x" + h + " font " + scale, w: w, h: h, scale: scale })
            return out
        }
        function test_everything_fits(data) {
            for (const state of states) {
                if (stage) stage.destroy()
                makeStage()
                stage.width = data.w; stage.height = data.h; stage.theme.fontScale = data.scale
                stage.fill(200); wait(30)
                put(state)
                const where = state + " at " + data.tag + ": "
                let targets = 0
                const inPages = i => { for (; i; i = i.parent) if (i.objectName === "pages") return true; return false }
                walk(shell, item => {
                    if (!(item.width > 0 && item.height > 0)) return
                    const at = item.mapToItem(shell, 0, 0), label = item.objectName || item.text || String(item)
                    if (!inPages(item)) {   // the neighbours of the photo on screen are beside it
                        if (at.x < -.5 || at.x + item.width > data.w + .5) fail(where + label + " spans " + at.x + " to " + (at.x + item.width))
                        if (item instanceof Flickable && item.contentWidth > item.width + .5) fail(where + label + " scrolls sideways")
                    }
                    if (isTarget(item)) { targets++; if (item.width < 48 || item.height < 48) fail(where + label + " is " + item.width + "x" + item.height) }
                    if (item instanceof Text && item.text.trim() !== "") {
                        if (item.paintedWidth > item.width + 1) fail(where + "text cut: " + item.text)
                        if (!item.truncated && item.paintedHeight > item.height + 1) fail(where + "text too tall: " + item.text)
                        if (item.width < 14) fail(where + "no room for: " + item.text)
                        if (item.textFormat !== Text.PlainText) fail(where + "not plain text: " + item.text)
                    }
                })
                verify(targets > 0)
                for (const t of all("tile")) verify(t.width >= 48, where + "a photo is " + t.width + " wide")
                for (const panel of all("panel")) {
                    const at = panel.mapToItem(shell, 0, 0)
                    verify(at.y >= 0 && at.y + panel.height <= data.h + .5, where + "panel leaves the window")
                }
            }
        }
        function test_buttons_do_not_overlap() {
            for (const state of ["photos", "selection", "album", "viewer", "viewerToast", "toast"]) {
                if (stage) stage.destroy()
                makeStage(); stage.width = 320; stage.theme.fontScale = 1.3; stage.fill(100)
                put(state)
                const spots = []
                walk(shell, i => { if (isTarget(i) && !(i instanceof MouseArea)) { const p = i.mapToItem(shell, 0, 0); spots.push([p.x, p.y, i.width, i.height, i.text]) } })
                for (let a = 0; a < spots.length; a++) for (let b = a + 1; b < spots.length; b++) {
                    const [ax, ay, aw, ah, at] = spots[a], [bx, by, bw, bh, bt] = spots[b]
                    verify(ax + aw <= bx + .5 || bx + bw <= ax + .5 || ay + ah <= by + .5 || by + bh <= ay + .5, state + ": " + at + " and " + bt)
                }
            }
        }
        function test_last_photo_can_be_reached() {
            makeStage(); stage.fill(200); wait(50)
            rows().positionViewAtEnd(); wait(50)
            rows().contentY = rows().originY + rows().contentHeight + rows().bottomMargin - rows().height; wait(50)
            const last = tile(199), tabs = get("tabs")
            verify(last.mapToItem(shell, 0, last.height).y <= tabs.mapToItem(shell, 0, 0).y - 8)
        }
    }
}
