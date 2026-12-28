# SPDX-License-Identifier: MIT
# The app without main.cpp, for the app and for its tests.
include(../../omakit/omakit.pri)
INCLUDEPATH += $$PWD
HEADERS += $$PWD/alarms.h $$PWD/stopwatch.h
SOURCES += $$PWD/alarms.cpp $$PWD/stopwatch.cpp
RESOURCES += $$PWD/qml/qml.qrc
OMALARM_VERSION = $$cat($$PWD/../packaging/version, lines)
isEmpty(OMALARM_VERSION): error(Missing packaging/version)
DEFINES += OMALARM_VERSION=\\\"$$OMALARM_VERSION\\\"
