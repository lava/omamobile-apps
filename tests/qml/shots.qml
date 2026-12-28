import QtQuick
import QtTest

// Pictures of the main states, into $OMAGALLERY_SHOTS. Not a test: nothing is compared.
Item {
    width: 720; height: 720
    UiCase {
        name: "Shots"
        function init_data() { return [{ tag: "dark", light: false }, { tag: "light", light: true }] }
        function dress(data, w, h, scale) {
            if (stage) stage.destroy()
            makeStage()
            stage.theme.light = data.light; stage.width = w || 360; stage.height = h || 712; stage.theme.fontScale = scale || 1
            stage.fill(1500, 11)
            app.maker.insert(app.photos, 5, "sunset_walk.mp4", true)
            wait(80)
        }
        function shoot(name, data) {
            wait(500)
            tryVerify(() => all("image").every(i => i.status !== Image.Loading), 10000)
            let done = false
            verify(stage.grabToImage(r => { verify(r.saveToFile(app.maker.shots() + "/" + name + "-" + data.tag + ".png")); done = true }, Qt.size(stage.width * 2, stage.height * 2)))
            tryVerify(() => done, 10000)
        }
        function test_shots(data) {
            dress(data); shoot("01-photos", data)
            dress(data); app.setMonths(true); shoot("02-months", data)
            dress(data); lift(holdAt(middle(tile(1)))); selection.toggle(app.photos.idAt(3)); selection.toggle(app.photos.idAt(4)); shoot("03-selection", data)
            dress(data); { const at = pressAt(middle(tile(4))); drag(at, 0, -60); lift(at) } tryVerify(() => !rows().moving, 5000); wait(250)
            { const at = press(get("grip")); drag(at, 0, 200, 10); shoot("04-fast-scroll", data); lift(at) }
            dress(data); shell.go("albums"); shoot("05-albums", data)
            dress(data); app.openAlbum("/a2"); shoot("06-album", data)
            dress(data); shell.look(app.photos, 2); shoot("07-viewer", data)
            dress(data); shell.look(app.photos, 3); viewer().bars = false; shoot("08-viewer-bare", data)
            dress(data); shell.look(app.photos, 2); wait(300); shell.trash([app.photos.idAt(2)]); shoot("09-viewer-undo", data)
            dress(data); shell.look(app.photos, 5); shoot("10-video", data)
            dress(data); shell.look(app.photos, 2); shell.show("details", { id: app.photos.idAt(2) }); shoot("11-details", data)
            dress(data); app.undoLabel = "Delete 3 items"; shell.show("menu"); shoot("12-menu", data)
            dress(data); stage.fill(0); shoot("13-empty", data)
            dress(data); app.complete = false; app.waiting = 9876; shoot("14-reading", data)
            dress(data, 712, 360); shoot("15-landscape", data)
            dress(data, 712, 360); shell.look(app.photos, 2); shoot("16-landscape-viewer", data)
            dress(data, 320, 640, 1.3); shoot("17-narrow-large-font", data)
            dress(data); shell.show("openWith", { id: "x" }); shoot("18-open-with", data)
        }
    }
}
