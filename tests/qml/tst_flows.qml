import QtQuick
import QtTest

Item {
    width: 720; height: 720
    UiCase {
        name: "Flows"
        function init() { setup(20) }
        function openEntry(i) { tap(get("more", row(i))); sheet("panel") }
        function type(text) { for (const c of text) keyClick(c) }

        // --- Back
        function test_escape_order() {
            // Everything at once: a question over a sheet, a selection, a search.
            tapName("searchButton")
            type("abc"); tryCompare(app, "searching", true)
            compare(app.last("search")[1], "abc")
            lift(hold(row(3))); wait(20)
            tapName("selMore"); sheet("panel")
            app.ask = { name: "x", src: { size: 1, modified: 1, is_dir: false }, dst: { size: 2, modified: 1, is_dir: false } }
            wait(20)
            goBack(); compare(app.last("answer")[1], "cancel"); compare(shell.overlay, "chosen")
            goBack(); compare(shell.overlay, ""); compare(selection.count, 1)
            goBack(); compare(selection.count, 0); verify(app.searching)
            goBack(); compare(app.searching, false); verify(!has("searchField")); compare(app.count("goUp"), 0)
            goBack(); compare(app.count("goUp"), 1); compare(stage.leaves, 0)
            app.atTop = true
            goBack(); compare(stage.leaves, 1)
        }
        function test_escape_closes_each_overlay_data() {
            return ["drawer", "menu", "create", "entry", "sort", "openWith", "rename", "mkdir", "mkfile"].map(s => ({ tag: s }))
        }
        function test_escape_closes_each_overlay(data) {
            shell.show(data.tag, { fileId: "/a", name: "a.txt", isDir: false }); wait(30)
            verify(has("panel"))
            goBack(); compare(shell.overlay, ""); verify(!has("panel")); compare(app.count("goUp"), 0)
            goBack(); compare(app.count("goUp"), 1)
        }
        function test_escape_from_an_empty_search_field() {
            tapName("searchButton")
            verify(get("searchField").activeFocus)
            goBack(); verify(has("title")); compare(app.count("goUp"), 0)
        }
        function test_back_key() { keyClick(Qt.Key_Back); wait(10); compare(app.count("goUp"), 1) }
        function test_leaving_during_a_job_asks() {
            app.atTop = true; app.job = { op: "copy", label: "Copying", fraction: .2, name: "a", cancellable: true }
            goBack(); compare(stage.leaves, 0); compare(shell.overlay, "confirm")
            goBack(); compare(shell.overlay, ""); compare(stage.leaves, 0)
            goBack(); calm(); tapName("acceptButton")
            compare(app.count("cancelJob"), 1); compare(stage.leaves, 1)
        }
        function test_backdrop_tap_closes_and_passes_nothing_on() {
            openEntry(2)
            tap(shell, 180, 60)
            compare(shell.overlay, ""); compare(app.count("activate"), 0); compare(app.count("search"), 0)
        }

        // --- Conflicts
        function ask(dirs) { return { name: "report.pdf", src: { size: 1200, modified: 1790000000, is_dir: dirs }, dst: { size: 900, modified: 1780000000, is_dir: dirs } } }
        function test_conflict_answers_data() {
            return [["askReplace", "replace"], ["askKeep", "keep_both"], ["askSkip", "skip"], ["askCancel", "cancel"]].map(a => ({ tag: a[1], button: a[0] }))
        }
        function test_conflict_answers(data) {
            app.ask = ask(false); wait(20); calm()
            compare(get("askName").text, "report.pdf")
            verify(!has("askMerge"), "merge is for folders only")
            tapName(data.button)
            compare(app.last("answer"), ["answer", data.tag, false])
            verify(!has("panel"))
        }
        function test_conflict_merge_for_all() {
            app.ask = ask(true); wait(20); calm()
            tapName("askAll"); tapName("askMerge")
            compare(app.last("answer"), ["answer", "merge", true])
        }
        function test_next_conflict_is_not_answered_by_a_double_tap() {
            app.ask = ask(false); wait(20); calm()
            tapName("askAll")
            const button = get("askReplace"), p = button.mapToItem(shell, 60, 24)
            app.ask = ask(false)          // the next question lands under the finger
            tap(shell, p.x, p.y)
            compare(app.count("answer"), 0)
            calm(); tap(shell, p.x, p.y)
            compare(app.last("answer"), ["answer", "replace", false], "\"for all\" was not carried over")
        }
        function test_backdrop_does_not_answer_a_conflict() {
            app.ask = ask(false); wait(20); calm()
            tap(shell, 180, 8)
            compare(app.count("answer"), 0); verify(has("panel"))
        }

        // --- Deleting
        function test_delete_goes_to_the_trash_with_undo() {
            openEntry(3); const id = files.get(3).fileId
            choose("trash")
            compare(app.last("trash")[1], [id]); compare(app.count("deleteForever"), 0)
            app.toast("Moved to the trash", true); wait(10)
            compare(get("toastText").text, "Moved to the trash")
            tapName("undo"); compare(app.count("undo"), 1); verify(!has("toast"))
        }
        function test_permanent_delete_needs_the_dialog() {
            app.inTrash = true
            openEntry(3); const id = files.get(3).fileId
            choose("forever")
            compare(app.count("deleteForever"), 0)
            verify(get("confirmText").text.includes(files.get(3).name))
            tapName("cancelButton"); compare(app.count("deleteForever"), 0); calm()
            openEntry(3); choose("forever"); tapName("acceptButton")
            compare(app.last("deleteForever")[1], [id]); compare(app.count("deleteForever"), 1)
        }
        function test_permanent_delete_of_a_selection() {
            app.inTrash = true
            selection.selectAll(); wait(20)
            tapName("selDelete"); calm()
            compare(app.count("deleteForever"), 0)
            goBack(); compare(app.count("deleteForever"), 0); compare(selection.count, 20); calm()
            tapName("selDelete"); calm(); tapName("acceptButton")
            compare(app.last("deleteForever")[1].length, 20); compare(selection.count, 0)
        }
        function test_empty_trash_needs_the_dialog() {
            app.inTrash = true
            tapName("overflowButton"); calm(); choose("empty")
            compare(app.count("emptyTrash"), 0)
            tapName("acceptButton"); compare(app.count("emptyTrash"), 1)
        }
        function test_tap_in_the_trash_opens_nothing() {
            app.inTrash = true
            tap(row(2), 60, 30)
            compare(app.count("activate"), 0); compare(shell.overlay, "entry")
            calm(); choose("restore"); compare(app.count("restore"), 1)
        }

        // --- Names
        function test_new_folder() {
            tapName("add"); calm(); choose("mkdir")
            const field = get("nameField")
            verify(field.activeFocus)
            verify(!get("acceptButton").enabled)
            type("a/b"); verify(get("nameProblem").text.includes("slash")); verify(!get("acceptButton").enabled)
            keyClick(Qt.Key_Return); compare(app.count("mkdir"), 0)
            field.text = "taken"; verify(!get("acceptButton").enabled)
            field.text = "Letters"; verify(get("acceptButton").enabled)
            tapName("acceptButton"); compare(app.last("mkdir")[1], "Letters"); compare(shell.overlay, "")
        }
        function test_new_file_with_return() {
            tapName("add"); calm(); choose("mkfile")
            type("n.txt"); keyClick(Qt.Key_Return); compare(app.last("mkfile")[1], "n.txt")
        }
        function test_rename_marks_the_stem() {
            files.setProperty(6, "name", "photo.old.jpg")
            openEntry(6); choose("rename")
            compare(get("nameField").selectedText, "photo.old")
            verify(!get("acceptButton").enabled, "unchanged")
            type("new"); compare(get("nameField").text, "new.jpg")
            tapName("acceptButton")
            compare(app.last("rename"), ["rename", files.get(6).fileId, "new.jpg"])
        }
        function test_rename_from_the_selection() {
            lift(hold(row(1))); wait(20); tapName("selMore"); calm(); choose("rename")
            compare(get("nameField").text, files.get(1).name)
            goBack(); compare(selection.count, 1); calm()
            tapName("selMore"); calm(); verify(!has("action-properties")); verify(!has("action-all")); goBack(); calm()
            tap(row(2), 60, 30); compare(selection.count, 2)
            verify(!has("selMore"), "nothing more to offer for two")
        }

        // --- Looking before opening
        function look(i, kind) {
            app.setPref("ask_open", true)
            files.setProperty(i, "kind", kind)
            tap(row(i)); calm()
        }
        function test_tap_asks_which_app() {
            look(6, "archive")
            compare(shell.overlay, "openWith"); compare(app.count("activate"), 0); compare(app.count("openWith"), 0)
            goBack(); compare(shell.overlay, ""); compare(app.count("openWith"), 0); compare(app.count("goUp"), 0); calm()
            tap(row(6)); calm(); tap(all("app")[0])
            compare(app.last("openWith"), ["openWith", files.get(6).fileId, "org.gnome.TextEditor", false])
        }
        function test_folders_still_open_at_once() { look(1, "folder"); compare(app.last("activate")[1], files.get(1).fileId); compare(shell.overlay, "") }
        function test_broken_links_say_so() {
            files.setProperty(6, "broken", true); look(6, "text")
            compare(app.count("activate"), 1); verify(!has("previewBack"))
        }
        function test_text_preview() {
            look(6, "code"); compare(app.last("preview"), ["preview", files.get(6).fileId, "text"])
            tryCompare(get("lines"), "count", 3); compare(get("previewName").text, files.get(6).name)
            verify(has("previewCaption"))
            const paper = get("paper"), at = paper.mapToItem(shell, 0, 0)
            verify(at.x >= 12 && at.x + paper.width <= shell.width - 12, "set in from the edges")
            verify(!Qt.colorEqual(paper.color, stage.theme.background))
            app.previewReady({ id: "/another", lines: ["x"], cut: false }); compare(get("lines").count, 3)
            // To an app and back, without losing the preview.
            tapName("previewOpenWith"); calm(); compare(shell.overlay, "openWith")
            goBack(); compare(shell.overlay, ""); verify(has("previewBack")); calm()
            goBack(); verify(!has("previewBack")); compare(app.count("goUp"), 0); compare(app.count("openWith"), 0)
        }
        function test_preview_button_goes_back() { look(6, "text"); tapName("previewBack"); verify(!has("previewBack")); compare(stage.leaves, 0) }
        function test_pdf_preview() {
            app.previewAnswer = { pages: 40, ratio: 1.5 }
            look(6, "pdf"); compare(app.last("preview")[2], "pdf")
            const pages = get("pages"); tryCompare(pages, "count", 40)
            compare(pages.contentWidth, 360)
            // Larger around the finger, never beyond the edges, and small again.
            shell.previewed && preview().zoomTo(2, 180, 300); compare(pages.contentWidth, 720)
            verify(pages.contentX > 0 && pages.contentX <= 360)
            preview().zoomTo(100, 0, 0); compare(preview().zoom, 4)
            preview().zoomTo(.1, 0, 0); compare(preview().zoom, 1); compare(pages.contentX, 0)
        }
        function preview() { return get("previewLoader").item }
        function test_image_preview() {
            look(6, "image"); compare(app.count("preview"), 0)
            tryCompare(get("previewImage"), "status", Image.Ready); verify(!has("previewMessage"))
            const at = [180, 300]; tap(get("photo"), ...at); tap(get("photo"), ...at)
            tryVerify(() => preview().zoom > 2, 1000, "a double tap makes it larger")
        }
        function test_unreadable_offers_an_app() {
            app.previewAnswer = { error: "It may be damaged." }
            look(6, "pdf"); tryVerify(() => has("previewMessage")); calm(); tapName("previewElsewhere"); compare(shell.overlay, "openWith")
        }
        function test_setting() {
            app.setPref("ask_open", true)
            tapName("overflowButton"); calm(); choose("ask"); compare(app.prefs.ask_open, false); goBack(); calm()
            tap(row(6)); compare(app.last("activate")[1], files.get(6).fileId)
        }
        function test_going_up_and_down_moves_the_view() {
            app.crumbs = app.crumbs.concat([{ id: "/home/u/a", label: "a" }]); app.dir = "/home/u/a"
            const seen = () => get("view").mapToItem(shell, 0, 0).x
            tryVerify(() => seen() > 0, 500); tryVerify(() => seen() === 0, 1000)
            app.crumbs = app.crumbs.slice(0, 1); app.dir = "/home/u"
            tryVerify(() => seen() < 0, 500); tryVerify(() => seen() === 0 && get("view").opacity === 1, 1000)
        }

        // --- The rest of the bars and sheets
        function test_copy_and_paste() {
            lift(hold(row(1))); wait(20); tap(row(2), 60, 30); tapName("selCopy")
            compare(app.last("copy")[1].length, 2); compare(selection.count, 0)
            compare(get("pasteCount").text, "2 items")
            tapName("paste"); compare(app.count("paste"), 1); verify(!has("pasteBar"))
            app.clipboard = { count: 1, move: true }; settle(); tapName("pasteCancel"); compare(app.count("clearClipboard"), 1)
        }
        function test_job_can_be_stopped() {
            app.job = { op: "copy", label: "Copying", fraction: -1, name: "a", cancellable: true }; settle()
            tapName("jobCancel"); compare(app.count("cancelJob"), 1)
            app.job = { op: "undo", label: "Undoing", fraction: .5, name: "", cancellable: false }; verify(!has("jobCancel"))
        }
        function test_open_with() {
            app.chooseApp(files.get(9).fileId); calm()
            tapName("remember"); tap(all("app")[1])
            compare(app.last("openWith"), ["openWith", files.get(9).fileId, "nvim", true]); compare(shell.overlay, "")
        }
        function test_properties() {
            openEntry(6); choose("properties")
            compare(app.last("properties")[1], [files.get(6).fileId])
            app.propertiesChanged({ bytes: 1500, files: 1, folders: 0 })
            app.propertiesChanged({ name: "x", where: "Home", bytes: 2500000, mode: 420, owner: "u", group: "g" }); wait(20)
            const facts = all("fact").map(f => f.modelData.label + "=" + f.modelData.value)
            verify(facts.includes("Size=2.5 MB")); verify(facts.includes("Permissions=rw-r--r--")); verify(facts.includes("Where=Home"))
        }
        function test_sort_view_and_hidden() {
            tapName("overflowButton"); calm(); choose("sort"); choose("date"); compare(app.prefs.sort, "date")
            choose("descending"); compare(app.prefs.ascending, false)
            choose("folders"); compare(app.prefs.folders_first, false)
            goBack(); calm(); tapName("overflowButton"); calm(); choose("hidden"); compare(app.prefs.show_hidden, true)
            choose("grid"); compare(app.prefs.view, "grid"); verify(has("fileTile"))
        }
        function test_drawer() {
            tapName("menuButton"); calm()
            verify(has("place"))
            verify(all("place").some(p => p.text === "Trash" && p.mapToItem(shell, 0, p.height).y <= shell.height), "the trash is in reach")
            tap(all("place").find(p => p.text === "Downloads")); compare(app.last("open")[1], "/home/u/Downloads"); compare(shell.overlay, "")
        }
        function test_bookmark() {
            tapName("overflowButton"); calm(); choose("mark"); compare(app.last("addBookmark")[1], app.dir)
            app.dir = "/home/u/work"; calm()
            tapName("overflowButton"); calm(); choose("unmark"); compare(app.last("removeBookmark")[1], "/home/u/work")
        }
        function test_states() {
            files.clear(); wait(10); compare(get("messageText").text, "This folder is empty")
            app.loading = true; verify(!has("message")); verify(!has("busy")); wait(350); verify(has("busy"))
            app.loading = false; app.error = "No way in."; compare(get("messageText").text, "No way in."); verify(!has("rows"))
        }
        function test_scroll_place_is_kept_when_going_up() {
            stage.fill(60); wait(30)
            const rows = get("rows")
            rows.contentY = 1000; wait(20)
            tap(all("fileRow").find(r => { const y = r.mapToItem(rows, 0, 0).y; return y > 100 && y < 300 }), 60, 30)
            compare(app.count("activate"), 1)
            app.dir = "/home/u/x"; app.loading = true; stage.fill(30); app.loading = false; wait(40)
            compare(rows.contentY - rows.originY, 0)
            rows.contentY = 300
            app.dir = "/home/u"; app.loading = true; files.clear(); wait(20); stage.fill(60); app.loading = false; wait(40)
            compare(Math.round(rows.contentY - rows.originY), 1000)
        }
        function test_new_item_is_brought_into_view() {
            stage.fill(100); wait(30)
            app.revealed(files.get(90).fileId); wait(60)
            const r = row(90), rows = get("rows"), y = r.mapToItem(rows, 0, 0).y
            verify(y >= 0 && y + r.height <= rows.height); compare(shell.revealedId, r.fileId)
        }
    }
}
