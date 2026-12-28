# SPDX-License-Identifier: MIT
# The kit's C++, with the example's interface. qmake6 SANITIZE=1 builds with ASan/UBSan.
# Omafiles compiles test_theme.cpp and test_images.cpp into its own tests too.
TEMPLATE = app
TARGET = app_tests
include(../../omakit.pri)
QT += testlib
CONFIG += debug
QMAKE_CXXFLAGS_DEBUG = -O1 -g1
HEADERS += tests.h
SOURCES += test_main.cpp test_theme.cpp test_images.cpp test_setup.cpp
RESOURCES += ../../example/qml/qml.qrc test_icons.qrc
!isEmpty(SANITIZE) {
    QMAKE_CXXFLAGS += -fsanitize=address,undefined -fno-omit-frame-pointer
    QMAKE_LFLAGS += -fsanitize=address,undefined
}
