// SPDX-License-Identifier: MIT
import QtQuick

QtObject {
    property bool running: false
    property var laps: []
    property real at: 0
    signal changed
    function elapsed() { return at }
    function start() { running = true; changed() }
    function stop() { running = false; changed() }
    function lap() { laps = [...laps, at]; changed() }
    function reset() { running = false; at = 0; laps = []; changed() }
}
