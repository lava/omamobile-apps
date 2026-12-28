import QtQuick
import QtQuick.Window
import QtTest
import Omakit.Test
import "../../app/qml"

// Main.qml itself, on the same fakes.
Item {
    id: root
    width: 100; height: 100
    FakeTheme { id: theme }
    FakeFiles { id: files }
    FakeSelection { id: selection }
    FakeApp { id: app; atTop: true }
    Component { id: maker; Main {} }
    TestCase {
        name: "Window"
        when: windowShown
        function test_main() {
            // The "Invalid image provider" warnings are expected: only the C++ part has one.
            const w = createTemporaryObject(maker, null)
            verify(w)
            tryCompare(w, "visible", true)
            compare(w.title, "Home")
            app.title = "Documents"; compare(w.title, "Documents")
            verify(w.width <= Screen.width && w.height <= Screen.height)
            w.contentItem.children[0].back()
            tryCompare(w, "visible", false)
        }
    }
}
