import QtQuick
import QtTest

// The file dialog, by simulated touch.
Item {
    width: 720; height: 720
    UiCase {
        id: test
        name: "Picker"
        readonly property var picker: stage ? stage.picker : null
        Component { id: maker; PickerStage {} }
        readonly property var encoding: [
            { id: "enc", label: "Encoding", options: [{ id: "u8", label: "UTF-8" }, { id: "l1", label: "Latin-1" }], value: "u8" },
            { id: "crlf", label: "Windows line ends", options: [], value: "false" }]

        // Rows 0-3 folders, 4-7 .txt, 8-11 .jpg.
        function begin(what) {
            if (stage) stage.destroy()
            stage = createTemporaryObject(maker, test.parent)
            verify(stage)
            const all = []
            for (let i = 0; i < 12; i++) all.push(i < 4 ? stage.entry("Folder " + i, "folder") : i < 8 ? stage.entry("note " + i + ".txt", "text") : stage.entry("photo " + i + ".jpg", "image"))
            files.append(all)
            stage.start(what)
            shell.forceActiveFocus()
            wait(330)
        }
        function type(text) { for (const c of text) keyClick(c) }
        function ends(what) { compare(JSON.stringify(picker.last()), JSON.stringify(what)); compare(picker.answers.length, 1) }

        function test_one_file() {
            begin()
            compare(get("title").text, "Open a file"); compare(get("asker").text, "for Firefox")
            compare(get("acceptButton").text, "Open"); compare(get("acceptButton").enabled, false)
            tap(row(5)); compare(selection.count, 1); compare(picker.answers.length, 0)
            tap(row(6)); compare(selection.count, 1); compare(selection.ids[0], row(6).fileId)
            tap(row(6)); compare(selection.count, 1, "a second tap does not take it back")
            tapName("acceptButton"); ends(["choose", [row(6).fileId]])
            compare(app.count("activate") + app.count("openWith"), 0)
        }
        function test_the_apps_words() {
            begin({ title: "Attach", acceptLabel: "Attach it", appName: "" })
            compare(get("title").text, "Attach"); compare(get("acceptButton").text, "Attach it"); verify(!has("asker"))
        }
        function test_several_files() {
            begin({ multiple: true })
            tap(row(4)); tap(row(5)); tap(row(4))
            compare(selection.count, 1); compare(get("note").text, "1 item selected")
            tap(row(6)); goBack()
            compare(selection.count, 0); compare(picker.answers.length, 0)
            tap(row(4)); tap(row(5)); tapName("acceptButton")
            ends(["choose", [row(4).fileId, row(5).fileId]])
        }
        function test_a_swipe_only_scrolls() {
            begin()
            const at = press(row(5), 100, 30); drag(at, 0, -200); lift(at); wait(30)
            verify(get("rows").contentY > 0); compare(selection.count, 0); compare(app.count("open"), 0)
        }
        function test_folders_and_back() {
            begin()
            const home = app.dir
            tap(row(1)); compare(app.count("open"), 1); const inside = app.dir; verify(inside !== home)
            tap(row(1)); compare(app.count("open"), 1, "the second half of a double tap")
            calm(); shell.go("/else"); compare(app.dir, "/else")
            goBack(); compare(app.dir, inside)
            goBack(); compare(app.dir, home); compare(picker.answers.length, 0)
            goBack(); ends(["cancel"]); compare(app.count("goUp"), 0)
        }
        function test_back_order() {
            begin({ mode: "save", suggestedName: "a.txt" })
            tapName("overflowButton"); calm(); verify(has("panel"))
            goBack(); verify(!has("panel")); calm()
            tap(get("more", row(5))); wait(30); verify(has("previewName"))
            goBack(); verify(!has("previewName"))
            tapName("searchButton"); verify(has("searchField"))
            goBack(); verify(!has("searchField"))
            tapName("nameField"); verify(get("nameField").activeFocus)
            goBack(); verify(!get("nameField").activeFocus); compare(picker.answers.length, 0)
            goBack(); ends(["cancel"])
        }
        function test_filter() {
            begin({ multiple: true, filters: ["All", "Text"] })
            compare(get("filterButton").text, "Show: All")
            files.remove(6, 2); files.remove(1, 3); wait(30) // a folder, two texts, four pictures
            tap(row(2)); tap(row(3)); compare(selection.count, 2)
            tapName("filterButton"); calm(); tapName("action-1"); calm()
            compare(get("filterButton").text, "Show: Text")
            compare(selection.count, 1, "what no longer matches is let go")
            verify(row(3).opacity < .5); compare(row(2).opacity, 1); compare(row(0).opacity, 1)
            tap(row(3)); compare(selection.count, 1)
            verify(!has("more", row(3)), "and is not looked at")
            tap(row(0)); compare(app.count("open"), 1)
        }
        function test_choices() {
            begin({ choices: encoding })
            tapName("choicesButton"); calm()
            tapName("action-1"); compare(picker.choices[1].value, "true"); verify(has("panel"), "a tick keeps the sheet open"); wait(30)
            tapName("action-0"); calm(); tapName("action-l1"); calm()
            compare(picker.choices[0].value, "l1"); verify(!has("panel"))
        }
        function test_a_folder() {
            begin({ mode: "folder" })
            compare(get("acceptButton").text, "Choose"); verify(get("acceptButton").enabled)
            verify(row(5).opacity < .5); tap(row(5)); compare(selection.count, 0)
            tap(row(2)); calm(); const dir = app.dir
            tapName("acceptButton"); ends(["folder", dir])
        }
        function test_save() {
            begin({ mode: "save", suggestedName: "new.txt" })
            compare(get("nameField").text, "new.txt")
            tapName("acceptButton"); ends(["save", "new.txt"])
        }
        function test_save_asks_before_replacing() {
            begin({ mode: "save", suggestedName: "x" })
            tap(row(5)); compare(get("nameField").text, "note 5.txt")
            tapName("acceptButton"); calm(); compare(picker.answers.length, 0)
            verify(get("confirmText").text.includes("Firefox will write over it"))
            tap(all("cancelButton", all("panel")[0])[0]); calm(); compare(picker.answers.length, 0)
            tapName("acceptButton"); calm()
            tap(all("acceptButton", all("panel")[0])[0]); ends(["save", "note 5.txt"])
        }
        function test_save_names() {
            begin({ mode: "save" })
            verify(get("nameField").activeFocus, "nothing suggested: ask for it")
            compare(get("acceptButton").enabled, false)
            type("a/b"); compare(get("nameProblem").text, "A name cannot contain “/”."); compare(get("acceptButton").enabled, false)
            keyClick(Qt.Key_Return); compare(picker.answers.length, 0)
            get("nameField").text = "Folder 1"; compare(get("nameProblem").text, "A folder has this name.")
            get("nameField").text = "ok"; verify(!has("nameProblem"))
            keyClick(Qt.Key_Return); ends(["save", "ok"])
        }
        function test_save_where_nothing_can_be_written() {
            begin({ mode: "save", suggestedName: "a", canWrite: false })
            compare(get("acceptButton").enabled, false); compare(get("note").text, "Nothing can be saved in this folder")
        }
        function test_save_several() {
            begin({ mode: "saveMany", fileCount: 3 })
            compare(get("note").text, "3 items into Home")
            picker.renamed = 2; files.append([stage.entry("z", "text")])
            compare(get("note").text, "3 items, 2 with a number added")
            tapName("acceptButton"); ends(["saveAll"])
        }
        function test_new_folder() {
            begin({ mode: "save", suggestedName: "a" })
            tapName("overflowButton"); calm(); tapName("action-mkdir"); calm()
            const field = all("nameField", all("panel")[0])[0]
            verify(field.activeFocus); field.text = "Letters"
            tap(all("acceptButton", all("panel")[0])[0])
            compare(app.last("mkdir")[1], "Letters")
            app.revealed("/home/u/Letters"); compare(app.dir, "/home/u/Letters"); compare(get("nameField").text, "a")
        }
        function test_a_long_press_looks_and_changes_nothing() {
            begin({ multiple: true })
            lift(hold(row(5))); wait(30)
            verify(has("previewName")); compare(selection.count, 0)
            verify(!has("previewOpenWith")); verify(has("cancelButton"), "the buttons stay")
            goBack(); calm(); lift(hold(row(1))); wait(30)
            verify(!has("previewName")); compare(app.count("open"), 0)
        }
        function test_looking_at_the_one_file_chooses_it() {
            begin()
            tap(get("more", row(5))); wait(30); compare(selection.count, 1)
            tapName("acceptButton"); compare(picker.answers.length, 0, "not at once")
            calm(); tapName("acceptButton"); ends(["choose", [files.get(5).fileId]])
        }
        function test_nothing_here_changes_files() {
            for (const what of [{}, { multiple: true }, { mode: "save" }, { mode: "folder" }]) {
                begin(what)
                tapName("overflowButton"); calm()
                const keys = all("panel")[0], names = []
                walk(keys, i => { if (i.objectName.startsWith("action-")) names.push(i.objectName) })
                compare(names.join(), "action-mkdir,action-sort,action-grid,action-hidden")
            }
        }
        function test_gone_meanwhile() {
            begin({ stale: true }); tap(row(5)); tapName("acceptButton")
            verify(has("toastText")); compare(picker.answers.length, 0)
        }
        function test_search() {
            begin({ mode: "save", suggestedName: "a" })
            tapName("searchButton"); type("no"); tryCompare(app, "searching", true)
            compare(get("acceptButton").enabled, false, "which folder would it be?")
            tap(row(2)); wait(20); compare(app.searching, false); verify(get("acceptButton").enabled)
        }

        // --- Layout
        readonly property var states: ["open", "many", "folder", "save", "typing", "problem", "saveMany", "grid", "search", "drawer", "menu", "filter", "choices", "choice", "confirm", "mkdir", "preview", "error"]
        function put(state) {
            const longName = "A very long file name that goes on and on, holiday in Norway 2026 (final version).tar.gz"
            const what = { appName: "An app with quite a long name", title: "Choose what is to be sent to everybody", filters: ["All", "Pictures and other images (*.jpg, *.png)"], choices: encoding }
            if (["save", "typing", "problem", "confirm"].includes(state)) Object.assign(what, { mode: "save", suggestedName: longName })
            if (state === "many") what.multiple = true
            if (state === "folder" || state === "saveMany") Object.assign(what, { mode: state, filters: [], fileCount: 12, renamed: 3 })
            return what
        }
        function enter(state) {
            files.setProperty(5, "name", "A very long file name that goes on and on, holiday in Norway 2026 (final version).tar.gz")
            switch (state) {
            case "many": selection.selectAll(); break
            case "typing": get("nameField").forceActiveFocus(); break
            case "problem": get("nameField").text = "a/b"; get("nameField").forceActiveFocus(); break
            case "grid": app.setPref("view", "grid"); break
            case "search": shell.beginSearch(); break
            case "choice": shell.show("choice", { index: 0 }); break
            case "confirm": shell.show("confirm", { title: "Replace this file?", message: files.get(5).name, accept: "Replace", action: () => {} }); break
            case "preview": app.previewAnswer = { lines: ["x"], cut: false }; shell.previewed = { fileId: "/x", name: files.get(5).name, kind: "text" }; break
            case "error": app.error = "You may not look into this folder. Ask its owner to let you in."; break
            case "drawer": case "menu": case "filter": case "choices": case "mkdir": shell.show(state)
            }
            wait(400)
        }
        function test_fits_data() {
            const out = []
            // The last two: what the keyboard leaves of an upright and of a sideways phone.
            for (const [w, h] of [[320, 640], [360, 712], [712, 360], [360, 430], [712, 170]])
                for (const scale of [1, 1.3]) out.push({ tag: w + "x" + h + " font " + scale, w: w, h: h, scale: scale })
            return out
        }
        function test_fits(data) {
            for (const state of states) {
                const typing = data.h === 170 || data.h === 430
                if (typing && !["typing", "problem", "search", "mkdir"].includes(state)) continue
                begin(put(state))
                stage.width = data.w; stage.height = data.h; stage.theme.fontScale = data.scale
                wait(30); enter(state)
                const where = state + " at " + data.tag + ": "
                const inPath = i => { for (; i; i = i.parent) if (i.objectName === "pathBar") return true; return false }
                walk(shell, item => {
                    if (!(item.width > 0 && item.height > 0)) return
                    const at = item.mapToItem(shell, 0, 0), label = item.objectName || item.text || String(item)
                    if (!inPath(item) && (at.x < -.5 || at.x + item.width > data.w + .5)) fail(where + label + " spans " + at.x + " to " + (at.x + item.width))
                    if (isTarget(item) && (item.width < 48 || item.height < 48)) fail(where + label + " is " + item.width + "x" + item.height)
                    if (item instanceof Text && item.text.trim() !== "" && item.paintedWidth > item.width + 1) fail(where + "text cut: " + item.text)
                    if (item instanceof Text && item.textFormat !== Text.PlainText) fail(where + "not plain text: " + item.text)
                })
                for (const panel of all("panel")) {
                    const at = panel.mapToItem(shell, 0, 0)
                    verify(at.y >= 0 && at.y + panel.height <= data.h + .5, where + "panel leaves the window")
                }
                if (!has("foot")) continue
                const foot = get("foot"), top = foot.mapToItem(shell, 0, 0).y
                verify(top >= 0 && top + foot.height <= data.h + .5, where + "the bottom bar leaves the window")
                for (const name of ["cancelButton", "acceptButton"].concat(["save", "typing", "problem"].includes(state) ? ["nameField"] : [])) {
                    const item = all(name, foot)[0]
                    verify(item, where + "no " + name)
                    const at = item.mapToItem(shell, 0, 0)
                    verify(at.x >= 8 && at.y >= top + 8 && at.x + item.width <= data.w - 8 && at.y + item.height <= data.h - 8, where + name + " is at the edge")
                }
                if (!typing && data.h > 400) verify(get("view").height >= 144, where + "only " + get("view").height + " px of files")
            }
        }
    }
}
