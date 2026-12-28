# SPDX-License-Identifier: MIT
TEMPLATE = app
TARGET = app_tests
include(../../app/app.pri)
QT += testlib
CONFIG += debug
QMAKE_CXXFLAGS_DEBUG = -O1 -g1
SOURCES += test_app.cpp
