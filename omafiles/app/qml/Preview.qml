// SPDX-License-Identifier: MIT
// A picture, a PDF or a text, shown without leaving. Two fingers or a double tap make pictures and pages larger.
import QtQuick
import Omakit

Rectangle {
    id: preview
    required property string fileId
    required property string name
    required property string kind
    readonly property string form: kind === "image" || kind === "pdf" ? kind : "text"
    property var info: null          // the answer to app.preview
    readonly property string problem: info && info.error || ""
    property real zoom: 1
    readonly property Flickable flick: form === "pdf" ? pages : photo
    color: theme.background

    // Keeps the place under the fingers where it is.
    function zoomTo(wanted, x, y) {
        const next = Math.max(1, Math.min(form === "pdf" ? 4 : 6, wanted)), by = next / zoom
        if (by === 1) return
        const left = (flick.contentX + x) * by - x, top = (flick.contentY - flick.originY + y) * by - y
        zoom = next
        if (form === "pdf") pages.forceLayout()
        flick.contentX = Math.max(0, Math.min(left, flick.contentWidth - flick.width))
        flick.contentY = flick.originY + Math.max(0, Math.min(top, flick.contentHeight - flick.height))
    }
    function flip(x, y) { zoomTo(zoom > 1.05 ? 1 : 2.5, x, y) }

    Component.onCompleted: if (form !== "image") app.preview(fileId, form)
    Connections { target: app; function onPreviewReady(info) { if (info.id === preview.fileId) preview.info = info } }

    MouseArea { anchors.fill: parent }   // nothing falls through to the files below

    Item {
        id: bar
        width: parent.width; height: ui.barHeight
        IconButton {
            id: end
            objectName: "previewBack"
            x: 6; anchors.verticalCenter: parent.verticalCenter
            glyph: "back"; text: qsTr("Back")
            onTapped: shell.back()
        }
        Txt {
            objectName: "previewName"
            anchors { left: end.right; leftMargin: 8; right: other.left; rightMargin: 4; verticalCenter: parent.verticalCenter }
            text: preview.name; size: 17; font.weight: Font.DemiBold; elide: Text.ElideMiddle
        }
        IconButton {
            id: other
            objectName: "previewOpenWith"
            anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
            visible: !shell.picking
            glyph: "open-with"; text: qsTr("Open with")
            onTapped: shell.show("openWith", { fileId: preview.fileId, name: preview.name, isDir: false })
        }
    }
    Line { id: rule; y: bar.height }

    PinchArea {
        id: stretch
        property real from: 1
        anchors { left: parent.left; right: parent.right; top: rule.bottom; bottom: parent.bottom }
        enabled: preview.form !== "text" && !message.visible
        onPinchStarted: { from = preview.zoom; preview.flick.interactive = false }
        onPinchUpdated: pinch => preview.zoomTo(from * pinch.scale, pinch.center.x, pinch.center.y)
        onPinchFinished: preview.flick.interactive = true

        Flickable {
            id: photo
            objectName: "photo"
            anchors.fill: parent
            visible: preview.form === "image" && !message.visible
            clip: true
            contentWidth: width * preview.zoom; contentHeight: height * preview.zoom
            boundsBehavior: Flickable.StopAtBounds
            Image {
                id: image
                objectName: "previewImage"
                width: photo.contentWidth; height: photo.contentHeight
                source: preview.form === "image" ? ui.pictureUrl(preview.fileId) : ""
                sourceSize: Qt.size(photo.width * ui.dpr, photo.height * ui.dpr)
                fillMode: Image.PreserveAspectFit
                // Small pictures are not blown up before one asks for it.
                asynchronous: true
                cache: false
                smooth: true
            }
            MouseArea { width: photo.contentWidth; height: photo.contentHeight; onDoubleClicked: mouse => preview.flip(mouse.x - photo.contentX, mouse.y - photo.contentY) }
        }
        ListView {
            id: pages
            objectName: "pages"
            anchors.fill: parent
            visible: preview.form === "pdf" && !message.visible
            clip: true
            contentWidth: width * preview.zoom
            flickableDirection: Flickable.HorizontalAndVerticalFlick
            boundsBehavior: Flickable.StopAtBounds
            maximumFlickVelocity: 7000
            cacheBuffer: Math.max(0, height)
            spacing: 8
            model: preview.info && preview.info.pages || 0
            // Drawn anew at the new size once the fingers are off.
            property real sharp: 1
            Timer { interval: 250; running: pages.sharp !== preview.zoom; onTriggered: pages.sharp = preview.zoom }
            delegate: Rectangle {
                required property int index
                width: pages.contentWidth
                height: Math.round(width * (preview.info && preview.info.ratio || 1.414))
                color: "white"
                Image {
                    anchors.fill: parent
                    source: ui.pageUrl(preview.fileId, parent.index + 1)
                    sourceSize.width: Math.min(2400, Math.round(pages.width * pages.sharp * ui.dpr))
                    fillMode: Image.PreserveAspectFit
                    asynchronous: true
                    cache: false
                    retainWhileLoading: true
                }
                MouseArea {
                    anchors.fill: parent
                    onDoubleClicked: mouse => { const at = mapToItem(pages, mouse.x, mouse.y); preview.flip(at.x, at.y) }
                }
            }
        }
    }
    // The bare contents, set into the screen like a sheet of paper.
    Txt {
        id: caption
        objectName: "previewCaption"
        anchors { left: stretch.left; leftMargin: 20; right: stretch.right; rightMargin: 20; top: stretch.top; topMargin: 14 }
        visible: preview.form === "text" && !message.visible
        text: qsTr("File contents, read-only"); color: ui.detail; size: 12.5; elide: Text.ElideRight
    }
    Rectangle {
        id: paper
        objectName: "paper"
        anchors { left: stretch.left; right: stretch.right; top: caption.bottom; bottom: stretch.bottom; margins: 12; topMargin: 10 }
        visible: caption.visible
        color: theme.surface
        border.color: theme.separator
        radius: ui.radius(width, height)
    }
    ListView {
        id: lines
        objectName: "lines"
        anchors { fill: paper; margins: 1 }
        visible: caption.visible
        clip: true
        topMargin: 14; bottomMargin: 24
        boundsBehavior: Flickable.StopAtBounds
        maximumFlickVelocity: 7000
        model: preview.info && preview.info.lines || []
        delegate: Txt {
            required property string modelData
            x: 14; width: lines.width - 28
            text: modelData || " "
            textFormat: Text.PlainText
            size: 14; wrapMode: Text.Wrap
        }
        footer: Txt {
            x: 14; width: lines.width - 28
            topPadding: text ? 16 : 0
            text: preview.info && preview.info.cut ? qsTr("Only the beginning is shown. Open it with an app to see all of it.") : ""
            color: ui.detail; size: 12.5; wrapMode: Text.Wrap
        }
    }
    Rectangle {
        readonly property Flickable of: preview.form === "text" ? lines : pages
        readonly property Item area: preview.form === "text" ? paper : stretch
        anchors { right: area.right; rightMargin: 2 }
        visible: preview.form !== "image" && of.visible && of.moving && of.visibleArea.heightRatio < 1
        width: 3
        height: Math.max(32, area.height * of.visibleArea.heightRatio)
        y: area.y + Math.max(0, Math.min(1, of.visibleArea.yPosition / Math.max(.0001, 1 - of.visibleArea.heightRatio))) * (area.height - height)
        color: theme.accent
    }
    Timer { id: patience; interval: 250; running: true }
    Busy {
        y: rule.y
        width: parent.width
        visible: !patience.running && !message.visible && (preview.form === "image" ? image.status === Image.Loading : !preview.info)
    }
    Column {
        id: message
        objectName: "previewMessage"
        anchors.centerIn: stretch
        width: Math.min(parent.width - 64, 360)
        spacing: 16
        visible: preview.form === "image" ? image.status === Image.Error : preview.problem !== ""
        Icon { anchors.horizontalCenter: parent.horizontalCenter; size: 48; name: "alert"; color: ui.detail }
        Txt { width: parent.width; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.Wrap; color: ui.detail; text: preview.problem || qsTr("This picture cannot be shown here.") }
        PushButton {
            objectName: "previewElsewhere"
            visible: !shell.picking
            anchors.horizontalCenter: parent.horizontalCenter; width: Math.min(parent.width, 200)
            text: qsTr("Open with"); primary: true
            onTapped: other.tapped()
        }
    }
}
