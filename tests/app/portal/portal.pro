# SPDX-License-Identifier: MIT
# Show in folder and the file dialogs, over a private D-Bus with the real core. run.sh runs it.
TEMPLATE = app
TARGET = portal_tests
include(../../../app/app.pri)
QT += testlib
HEADERS += robot.h
SOURCES += test_portal.cpp robot.cpp
isEmpty(OMAFILES_CORE): error(Say where libomafiles_core.a is: OMAFILES_CORE=...)
PRE_TARGETDEPS += $$OMAFILES_CORE
LIBS += $$OMAFILES_CORE -lpthread -ldl -lm
