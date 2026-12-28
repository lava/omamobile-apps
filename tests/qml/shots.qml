import QtQuick
import QtTest

// Pictures of the main states, by run.sh with OMAFILES_SHOTS. Not a test: nothing is compared.
Item {
    width: 720; height: 720
    UiCase {
        name: "Shots"
        function init_data() { return [{ tag: "dark", light: false }, { tag: "light", light: true }] }
        function dress(data, w, h, scale) {
            if (stage) stage.destroy()
            setup(0)
            stage.theme.light = data.light; stage.width = w || 360; stage.height = h || 712; stage.theme.fontScale = scale || 1
            const f = (n, k, more) => stage.entry(n, k, more)
            files.append([
                f("Documents", "folder"), f("Downloads", "folder", { detail: "148 items, yesterday" }), f("Pictures", "folder", { detail: "1 item, 3 Dec" }),
                f("projects", "folder", { isLink: true }), f(".config", "folder", { hidden: true }),
                f("Annual report with a rather long name 2026 (final, signed).pdf", "pdf"), f("budget.ods", "document", { detail: "48 kB, 12:40" }),
                f("backup.tar.zst", "archive", { detail: "1.2 GB, 1 Nov 2025" }), f("fjord.jpg", "image", { thumbSource: photo(0) }), f("harbour.jpg", "image", { thumbSource: photo(1) }), f("intro.mp4", "video"),
                f("main.rs", "code"), f("notes.txt", "text"), f("old link", "other", { isLink: true, broken: true }), f("song.flac", "audio"), f("setup.apk", "app")])
            wait(120)
        }
        function photo(i) {
            return "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300"><rect width="400" height="300" fill="' + ["#8fb8d8", "#e0a878"][i] + '"/><path d="M0 200L120 90L220 190L300 120L400 210V300H0z" fill="' + ["#3f6b56", "#6b4a5a"][i] + '"/></svg>')
        }
        function shoot(name, data) {
            wait(450)
            let done = false
            verify(stage.grabToImage(r => { verify(r.saveToFile("@OUT@/" + name + "-" + data.tag + ".png")); done = true }, Qt.size(stage.width * 2, stage.height * 2)))
            tryVerify(() => done, 5000)
        }
        function path() { app.title = "Invoices"; app.crumbs = ["Home", "Documents", "Household papers", "Invoices"].map((l, i) => ({ id: "/" + i, label: l })) }
        function about(i) { const e = files.get(i); return { fileId: e.fileId, name: e.name, isDir: e.isDir } }
        function test_shots(data) {
            dress(data); shoot("01-list", data)
            path(); app.setPref("view", "grid"); wait(50); get("tiles").contentY = 560; shoot("02-grid", data)
            dress(data); path(); selection.set(files.get(1).fileId, true); selection.set(files.get(5).fileId, true); shoot("03-selection", data)
            dress(data); app.clipboard = { count: 3, move: false }; app.job = { op: "copy", label: "Copying 3 items", fraction: .42, name: "Annual report with a rather long name 2026.pdf", cancellable: true }
            app.toast("Moved 2 items to the trash", true); shoot("04-bars", data)
            dress(data); shell.show("drawer"); shoot("05-drawer", data)
            dress(data); shell.show("entry", about(5)); shoot("06-item-sheet", data)
            dress(data); shell.show("menu"); shoot("07-menu", data)
            dress(data); shell.show("sort"); shoot("08-sort", data)
            dress(data); shell.show("openWith", about(12)); shoot("09-open-with", data)
            dress(data); shell.show("properties", { ids: [about(5).fileId] })
            app.propertiesChanged({ name: about(5).name, where: "Home / Documents", kind: "pdf", mime: "application/pdf", bytes: 2400000, files: 1, folders: 0, modified: 1790000000, created: 1780000000, mode: 0o644, owner: "benno", group: "benno" }); shoot("10-properties", data)
            dress(data); shell.show("rename", about(5)); get("nameField").text = "a/b"; shoot("11-rename", data)
            dress(data); app.ask = { name: "Annual report.pdf", src: { size: 2400000, modified: 1790000000, is_dir: false }, dst: { size: 1900000, modified: 1780000000, is_dir: false } }; shoot("12-conflict", data)
            dress(data); app.inTrash = true; app.title = "Trash"; app.crumbs = [{ id: "trash:", label: "Trash" }]; shell.act("forever", files.ids([0, 1, 2])); shoot("13-delete", data)
            dress(data); app.inTrash = true; app.title = "Trash"; app.crumbs = [{ id: "trash:", label: "Trash" }]; files.clear(); shoot("14-trash-empty", data)
            dress(data); path(); app.error = "You are not allowed to look into this folder."; shoot("15-error", data)
            dress(data); shell.beginSearch(); get("searchField").text = "re"; for (let i = 0; i < files.count; i++) files.setProperty(i, "where", "Documents"); shoot("16-search", data)
            dress(data, 712, 360); path(); shoot("17-landscape", data)
            dress(data, 320, 640, 1.3); app.clipboard = { count: 12, move: true }; path(); shoot("18-narrow-large-font", data)
            dress(data); shell.show("create"); shoot("19-new", data)
        }
    }
    UiCase {
        id: dialogs
        name: "PickerShots"
        readonly property var picker: stage ? stage.picker : null
        Component { id: maker; PickerStage {} }
        function init_data() { return [{ tag: "dark", light: false }, { tag: "light", light: true }] }
        function dress(data, what, w, h, scale) {
            if (stage) stage.destroy()
            stage = createTemporaryObject(maker, dialogs.parent)
            stage.theme.light = data.light; stage.width = w || 360; stage.height = h || 712; stage.theme.fontScale = scale || 1
            app.title = "Invoices"; app.crumbs = ["Home", "Documents", "Invoices"].map((l, i) => ({ id: "/" + i, label: l }))
            const f = (n, k, more) => stage.entry(n, k, more)
            files.append([f("2025", "folder"), f("Letters", "folder"), f("Annual report with a rather long name 2026 (final, signed).pdf", "pdf"),
                f("budget.ods", "document"), f("fjord.jpg", "image"), f("harbour.jpg", "image"), f("notes.txt", "text"), f("song.flac", "audio"), f("main.rs", "code")])
            stage.start(what); wait(150)
        }
        function shoot(name, data) {
            wait(450)
            let done = false
            verify(stage.grabToImage(r => { verify(r.saveToFile("@OUT@/picker-" + name + "-" + data.tag + ".png")); done = true }, Qt.size(stage.width * 2, stage.height * 2)))
            tryVerify(() => done, 5000)
        }
        function test_shots(data) {
            const kinds = { filters: ["All files", "Pictures"], wants: ["", ".jpg"] }
            const encoding = [{ id: "e", label: "Encoding", options: [{ id: "u", label: "UTF-8" }, { id: "l", label: "Latin-1" }], value: "u" }, { id: "b", label: "Keep a backup", options: [], value: "true" }]
            dress(data, { title: "File Upload" }); tap(row(2)); shoot("01-open", data)
            dress(data, Object.assign({ multiple: true, filter: 1, choices: encoding }, kinds)); tap(row(4)); tap(row(5)); shoot("02-several-filtered", data)
            tapName("filterButton"); shoot("03-filter", data)
            dress(data, { mode: "folder", title: "Choose the download folder", acceptLabel: "Use" }); shoot("04-folder", data)
            dress(data, { mode: "save", suggestedName: "Invoice 2026-12.pdf" }); shoot("05-save", data)
            tap(row(5)); calm(); tapName("acceptButton"); shoot("06-replace", data)
            dress(data, { mode: "save", suggestedName: "Invoice 2026-12.pdf" }, 360, 430); get("nameField").text = "a/b"; get("nameField").forceActiveFocus(); shoot("07-save-keyboard", data)
            dress(data, { mode: "save", suggestedName: "Invoice 2026-12.pdf" }, 712, 170); get("nameField").forceActiveFocus(); shoot("08-save-keyboard-sideways", data)
            dress(data, Object.assign({ mode: "save", suggestedName: "Invoice 2026-12.pdf", choices: encoding }, kinds), 712, 360); shoot("09-save-sideways", data)
            dress(data, Object.assign({ mode: "save", suggestedName: "Invoice 2026-12.pdf", appName: "LibreOffice Writer", choices: encoding }, kinds), 360, 712, 1.3); shoot("10-save-large-font", data)
            dress(data, { choices: encoding }); tapName("choicesButton"); shoot("11-options", data)
            dress(data); app.previewAnswer = { lines: ["Things to do", "", "- write", "- send"], cut: false }; tap(get("more", row(6))); shoot("12-look", data)
            dress(data, { mode: "saveMany", fileCount: 4, renamed: 1 }); shoot("13-save-several", data)
            dress(data, { multiple: true }); app.setPref("view", "grid"); wait(60); shoot("14-grid", data)
        }
    }
}
