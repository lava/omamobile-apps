# SPDX-License-Identifier: MIT
# The Qt layer without main.cpp, for the app and for its tests.
QT += core gui qml quick quickcontrols2 svg dbus
CONFIG += c++20 warn_on no_include_pwd
INCLUDEPATH += $$PWD $$PWD/../core
HEADERS += $$files($$PWD/*.h)
SOURCES += $$files($$PWD/*.cpp)
SOURCES -= $$PWD/main.cpp
RESOURCES += $$PWD/qml/qml.qrc
OMAFILES_VERSION = $$cat($$PWD/../packaging/version, lines)
isEmpty(OMAFILES_VERSION): error(Missing packaging/version)
DEFINES += OMAFILES_VERSION=\\\"$$OMAFILES_VERSION\\\"
