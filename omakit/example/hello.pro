# SPDX-License-Identifier: MIT
TEMPLATE = app
TARGET = hello
CONFIG += release
include(../omakit.pri) # from an app next to the kit: ../omakit/omakit.pri
SOURCES += main.cpp
RESOURCES += qml/qml.qrc
