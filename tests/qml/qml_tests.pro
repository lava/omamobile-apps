# SPDX-License-Identifier: MIT
# The interface on the real lists, with a pretend app around them.
TEMPLATE = app
TARGET = qml_tests
include(../../app/app.pri)
QT += qmltest
CONFIG += release
SOURCES += main.cpp
