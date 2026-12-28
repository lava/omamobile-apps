# SPDX-License-Identifier: MIT
# Everything an app needs of the kit, compiled into it: include(../omakit/omakit.pri)
QT += core gui qml quick quickcontrols2 svg dbus
CONFIG += c++20 warn_on no_include_pwd
INCLUDEPATH += $$PWD/src
HEADERS += $$files($$PWD/src/*.h)
SOURCES += $$files($$PWD/src/*.cpp)
RESOURCES += $$PWD/omakit.qrc
