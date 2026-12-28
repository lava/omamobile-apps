// SPDX-License-Identifier: MIT
#include "robot.h"
#include <QPointingDevice>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTimer>
#include <QtTest>
#include <csignal>

namespace {
QQuickItem *seek(QQuickItem *from, const std::function<bool(QQuickItem *)> &wanted) {
    if (!from || !from->isVisible()) return nullptr;
    const auto children = from->childItems();
    for (auto it = children.crbegin(); it != children.crend(); ++it) // the topmost first
        if (auto *found = seek(*it, wanted)) return found;
    return wanted(from) ? from : nullptr;
}
QQuickItem *named(QQuickWindow *window, const QString &name) {
    return seek(window->contentItem(), [&](QQuickItem *item) { return item->objectName() == name && item->isEnabled(); });
}
bool tap(QQuickWindow *window, QQuickItem *item) {
    static QPointingDevice *const finger = QTest::createTouchDevice();
    if (!item || item->height() <= 0) return false;
    const auto at = item->mapToScene({item->width() / 3, item->height() / 2}).toPoint();
    QTest::touchEvent(window, finger).press(1, at, window);
    QTest::qWait(30);
    QTest::touchEvent(window, finger).release(1, at, window);
    return true;
}
bool act(QQuickWindow *window, const QString &word) {
    const auto what = word.section(':', 0, 0), about = word.section(':', 1);
    if (what == "tap")
        return tap(window, seek(window->contentItem(), [&](QQuickItem *item) {
            return item->objectName() == "fileRow" && item->property("index").toString() == about;
        }));
    if (what == "accept") return tap(window, named(window, "acceptButton"));
    if (what == "replace") { // the button of the question, not of the bar below it
        auto *panel = named(window, "panel");
        return tap(window, seek(panel, [](QQuickItem *item) { return item->objectName() == "acceptButton"; }));
    }
    if (what == "cancel") return tap(window, named(window, "cancelButton"));
    if (what == "filter") {
        if (!named(window, "panel")) { tap(window, named(window, "filterButton")); return false; }
        return tap(window, named(window, "action-" + about));
    }
    if (what == "choice") {
        if (!named(window, "panel")) { tap(window, named(window, "choicesButton")); return false; }
        auto *id = named(window, "action-" + about.section(':', 1));
        if (about.contains(':') && id) return tap(window, id);
        tap(window, named(window, "action-" + about.section(':', 0, 0)));
        return !about.contains(':');
    }
    if (what == "name") {
        auto *field = named(window, "nameField");
        if (!field) return false;
        field->setProperty("text", about);
        return true;
    }
    if (what == "back") { QTest::keyClick(window, Qt::Key_Escape); return true; }
    if (what == "close") { window->close(); return true; }
    if (what == "crash") { ::raise(SIGKILL); return true; }
    return what != "wait";
}
}

void letRobotAt(QQuickWindow *window) {
    auto *words = new QStringList(window->title().split(' ', Qt::SkipEmptyParts));
    auto *beat = new QTimer(window);
    beat->setInterval(450); // past the guards against double taps
    QObject::connect(beat, &QTimer::timeout, window, [=] {
        beat->stop();
        if (act(window, words->first())) words->removeFirst();
        if (!words->isEmpty()) beat->start();
    });
    if (!words->isEmpty()) beat->start();
}
