// SPDX-License-Identifier: MIT
// Icons without the C++ image provider, which a QML test cannot have: set `ui.iconUrl` to `drawings.url`.
import QtQuick

QtObject {
    property list<url> folders       // the app's own icons, looked at before the kit's
    property var known: ({})
    function url(name, color) {
        if (!(name in known)) {
            known[name] = ""
            for (const folder of [...folders, Qt.resolvedUrl("../icons/")]) {
                const xhr = new XMLHttpRequest()
                xhr.open("GET", folder + name + ".svg", false)
                xhr.send()
                if (xhr.responseText) { known[name] = xhr.responseText; break }
            }
            if (!known[name]) console.warn("no drawing for icon " + name)
        }
        return "data:image/svg+xml," + encodeURIComponent(known[name].replace(/#000/g, "#" + String(color).slice(-6)))
    }
}
