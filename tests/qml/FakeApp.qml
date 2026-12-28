import QtQuick
import Gallery.Test

// `app` as in the contract, around real lists. It touches no files: it records each call in `calls`.
QtObject {
    id: fake
    property PhotoList photos: PhotoList {}
    property PhotoList album: PhotoList {}
    property PhotoList given: PhotoList {}
    property PhotoList kept: PhotoList {}     // what undo brings back
    property Maker maker: Maker {}
    property var albums: []
    property string albumId: ""
    property string albumLabel: ""
    property bool complete: true
    property int waiting: 0
    property bool hasPlaces: true
    property bool months: false
    property bool canShare: true
    property bool busy: false
    property string undoLabel: ""
    signal toast(string text, bool canUndo)
    signal chooseApp(string id)
    signal shown(string id)
    signal restored(var ids)
    signal detailsReady(var info)
    property var info: ({ name: "IMG_00001.jpg", where: "~/Pictures/camera", taken: "Thursday, 24 December 2026, 18:02", dated: true, bytes: 3456789, width: 4032, height: 3024, format: "JPEG", video: false })
    property var appAnswer: ({ mime: "image/jpeg", "default": "imv", apps: [{ id: "imv", name: "Image Viewer", icon: "" }, { id: "gimp", name: "GIMP", icon: "" }] })

    property var calls: []
    property var gone: []
    function log(...what) { calls = calls.concat([what]) }
    function count(name) { return calls.filter(c => c[0] === name).length }
    function last(name) { const all = calls.filter(c => c[0] === name); return all.length ? all[all.length - 1] : null }

    function openAlbum(id) { log("openAlbum", id); albumId = id; const a = albums.find(a => a.id === id); albumLabel = a ? a.label : ""; maker.copy(photos, album, 0, id ? 30 : 0) }
    function closeAlbum() { openAlbum("") }
    function setMonths(on) { log("setMonths", on); months = on; photos.rows.setMonths(on); album.rows.setMonths(on) }
    function trash(ids) {
        log("trash", ids)
        maker.copy(photos, kept, 0, photos.count); gone = ids
        for (const list of [photos, album, given]) maker.remove(list, ids)
        undoLabel = "Delete"
        toast(ids.length + " moved to the trash.", true)
    }
    function undo() { log("undo"); maker.copy(kept, photos, 0, kept.count); undoLabel = ""; restored(gone) }
    function share(ids) { log("share", ids) }
    function play(id) { log("play", id) }
    function openWith(id, app, remember) { log("openWith", id, app, remember) }
    function appsFor(id) { return appAnswer }
    function details(id) { log("details", id); const all = Object.assign({ id: id }, info); Qt.callLater(() => detailsReady(all)) }
}
