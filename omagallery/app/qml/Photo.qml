// SPDX-License-Identifier: MIT
// One page of the viewer: a picture to enlarge with two fingers or a double tap, or a video to play.
import QtQuick
import Omakit

Item {
    id: page
    required property string fileId
    required property string name
    required property string version
    required property bool video
    property bool current: false
    property real zoom: 1
    property bool pinching: false
    readonly property bool enlarged: zoom > 1
    signal tapped
    clip: true
    onCurrentChanged: if (!current) { glide.stop(); zoom = 1 }
    onWidthChanged: { glide.stop(); zoom = 1 }

    // The picture as it fits the page, before enlarging.
    readonly property real ratio: image.implicitWidth > 0 && image.implicitHeight > 0 ? image.implicitWidth / image.implicitHeight : 1
    readonly property real fitWidth: Math.min(width, height * ratio)
    readonly property real fitHeight: fitWidth / ratio

    // Keeps the place under the fingers where it is, as far as the picture goes.
    function zoomTo(wanted, x, y) {
        const next = Math.max(1, Math.min(8, wanted))
        if (next === zoom) return
        const px = (photo.contentX + x - image.x) / image.width, py = (photo.contentY + y - image.y) / image.height
        zoom = next
        photo.contentX = Math.max(0, Math.min(image.x + px * image.width - x, photo.contentWidth - photo.width))
        photo.contentY = Math.max(0, Math.min(image.y + py * image.height - y, photo.contentHeight - photo.height))
    }
    NumberAnimation {
        id: glide
        property real x
        property real y
        target: page; property: "gliding"; duration: 160; easing.type: Easing.OutCubic
        function go(to, atX, atY) { x = atX; y = atY; from = page.zoom; this.to = to; restart() }
    }
    property real gliding: 1
    onGlidingChanged: if (glide.running) zoomTo(gliding, glide.x, glide.y)

    Flickable {
        id: photo
        objectName: "photo"
        anchors.fill: parent
        contentWidth: Math.max(width, page.fitWidth * page.zoom)
        contentHeight: Math.max(height, page.fitHeight * page.zoom)
        boundsBehavior: Flickable.StopAtBounds
        interactive: page.enlarged && !page.pinching
        Image { // at once, while the picture itself is being read
            anchors.fill: image
            visible: image.status === Image.Loading && page.zoom === 1
            source: page.video ? "" : shell.thumbUrl(page.fileId, page.version)
            fillMode: Image.PreserveAspectFit
            asynchronous: true
        }
        Image {
            id: image
            objectName: "image"
            width: page.fitWidth * page.zoom; height: page.fitHeight * page.zoom
            x: (photo.contentWidth - width) / 2; y: (photo.contentHeight - height) / 2
            source: page.video ? "" : shell.pictureUrl(page.fileId, page.version)
            sourceSize: Qt.size(Math.max(page.width, page.height) * ui.dpr, Math.max(page.width, page.height) * ui.dpr)
            asynchronous: true
            cache: false
            smooth: true
            mipmap: true
        }
        // Inside the Flickable, or that would take the first finger of an enlarged picture for itself.
        PinchArea {
            id: stretch
            property real from: 1
            readonly property bool able: image.status === Image.Ready && !page.video
            width: photo.contentWidth; height: photo.contentHeight
            onPinchStarted: { glide.stop(); lone.stop(); from = page.zoom; page.pinching = true }
            onPinchUpdated: pinch => {
                if (!able) return
                const at = mapToItem(page, pinch.center.x, pinch.center.y)
                page.zoomTo(from * pinch.scale, at.x, at.y)
            }
            onPinchFinished: { page.pinching = false; if (page.zoom < 1.1) page.zoom = 1 }
            MouseArea {
                property point start
                property bool wandered: false
                anchors.fill: parent
                onPressed: mouse => { start = mapToItem(page, mouse.x, mouse.y); wandered = shell.settling }
                onPositionChanged: mouse => { const p = mapToItem(page, mouse.x, mouse.y); if (Math.hypot(p.x - start.x, p.y - start.y) > 10) wandered = true }
                onClicked: if (!wandered && !page.pinching) lone.restart()
                // Qt still calls it double when the first tap has done its work already.
                onDoubleClicked: {
                    if (wandered) return
                    if (!lone.running) { lone.restart(); return }
                    lone.stop()
                    if (stretch.able) glide.go(page.enlarged ? 1 : 2.5, start.x, start.y)
                }
                // One tap, once it is clear that no second follows.
                Timer { id: lone; interval: 260; onTriggered: page.tapped() }
            }
        }
    }

    Column {
        objectName: "standIn"
        anchors.centerIn: parent
        width: Math.min(parent.width - 64, 360)
        spacing: 16
        visible: page.video || image.status === Image.Error
        Icon { anchors.horizontalCenter: parent.horizontalCenter; size: page.height > 400 ? 72 : 48; name: page.video ? "video" : "alert"; color: ui.detail }
        Txt { visible: !page.video; width: parent.width; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.Wrap; color: ui.detail; text: qsTr("This picture cannot be shown here.") }
        PushButton {
            objectName: page.video ? "play" : "elsewhere"
            anchors.horizontalCenter: parent.horizontalCenter
            width: Math.min(parent.width, 200)
            primary: true
            text: page.video ? qsTr("Play") : qsTr("Open with")
            onTapped: page.video ? app.play(page.fileId) : shell.show("openWith", { id: page.fileId })
        }
    }
}
