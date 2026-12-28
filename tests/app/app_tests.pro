# SPDX-License-Identifier: MIT
# The Qt layer against fakecore.cpp, and the tests of the kit it is built on. qmake6 SANITIZE=1 builds with ASan/UBSan.
TEMPLATE = app
TARGET = app_tests
include(../../app/app.pri)
QT += testlib
CONFIG += debug
QMAKE_CXXFLAGS_DEBUG = -O1 -g1
HEADERS += fakecore.h tests.h
SOURCES += fakecore.cpp test_main.cpp test_core.cpp test_model.cpp test_preview.cpp $$OMAKIT/tests/app/test_theme.cpp $$OMAKIT/tests/app/test_images.cpp test_app.cpp
!isEmpty(SANITIZE) {
    QMAKE_CXXFLAGS += -fsanitize=address,undefined -fno-omit-frame-pointer
    QMAKE_LFLAGS += -fsanitize=address,undefined
}
