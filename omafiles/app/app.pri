# SPDX-License-Identifier: MIT
# The Qt layer without main.cpp, for the app and for its tests.
# Omakit, the shared toolkit, is expected next to this checkout.
isEmpty(OMAKIT): OMAKIT = $$PWD/../../omakit
!exists($$OMAKIT/omakit.pri): error(Omakit is not at $$OMAKIT. Say where: OMAKIT=...)
include($$OMAKIT/omakit.pri)
INCLUDEPATH += $$PWD $$PWD/../core
HEADERS += $$files($$PWD/*.h)
SOURCES += $$files($$PWD/*.cpp)
SOURCES -= $$PWD/main.cpp
RESOURCES += $$PWD/qml/qml.qrc
OMAFILES_VERSION = $$cat($$PWD/../packaging/version, lines)
isEmpty(OMAFILES_VERSION): error(Missing packaging/version)
DEFINES += OMAFILES_VERSION=\\\"$$OMAFILES_VERSION\\\"
