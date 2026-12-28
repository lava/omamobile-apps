# SPDX-License-Identifier: MIT
# The Qt layer without main.cpp, for the app and for its tests.
include($$PWD/../../omakit/omakit.pri)
CONFIG += c++20 warn_on no_include_pwd
INCLUDEPATH += $$PWD $$PWD/../core
HEADERS += $$files($$PWD/*.h)
SOURCES += $$files($$PWD/*.cpp)
SOURCES -= $$PWD/main.cpp
RESOURCES += $$PWD/qml/qml.qrc
OMAGALLERY_VERSION = $$cat($$PWD/../packaging/version, lines)
isEmpty(OMAGALLERY_VERSION): error(Missing packaging/version)
DEFINES += OMAGALLERY_VERSION=\\\"$$OMAGALLERY_VERSION\\\"
isEmpty(OMAGALLERY_CORE): error(Say where libomagallery_core.a is: OMAGALLERY_CORE=...)
PRE_TARGETDEPS += $$OMAGALLERY_CORE
LIBS += $$OMAGALLERY_CORE -lpthread -ldl -lm
