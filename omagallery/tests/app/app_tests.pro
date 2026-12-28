# SPDX-License-Identifier: MIT
# The Qt layer with the real core and the real interface.
TEMPLATE = app
TARGET = app_tests
include(../../app/app.pri)
QT += testlib
CONFIG += release
SOURCES += app_tests.cpp
