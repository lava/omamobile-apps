# SPDX-License-Identifier: MIT
TEMPLATE = app
TARGET = omachat
CONFIG += release
include(../omakit/omakit.pri)
HEADERS += app/bridge.h
SOURCES += app/main.cpp app/bridge.cpp
RESOURCES += app/qml/qml.qrc
