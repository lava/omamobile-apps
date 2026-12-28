import QtQuick
import Omakit.Test

TouchCase {
    id: self
    readonly property var app: stage ? stage.app : null
    readonly property var selection: stage ? stage.selection : null
    stageMaker: Component { Stage {} }
    function setup(count, perDay) { makeStage(); stage.fill(count === undefined ? 400 : count, perDay); wait(60) }
    function rows() { return get("rows") }
    function tile(photo) {
        const found = all("tile").filter(t => t.photo === photo)
        if (!found.length) fail("photo " + photo + " is not on the screen")
        return found[0]
    }
    function lit() { return all("tile").some(t => t.lit) }
    // Touches go to the grid as a whole, so aim by the place on the screen.
    function middle(item) { return item.mapToItem(shell, item.width / 2, item.height / 2) }
    function pressAt(p) { return press(shell, p.x, p.y) }
    function tapTile(photo) { const p = middle(tile(photo)); tap(shell, p.x, p.y) }
    function holdAt(p) { const at = pressAt(p); wait(600); return at }
    function viewer() { return get("viewerLoader").item }
    function page() { return viewer().current }
    function look(photo) { tapTile(photo); calm(); tryVerify(() => page() && get("image", page()).status === Image.Ready, 8000) }
}
