# SPDX-License-Identifier: MIT
# The whole app against the real core. tests/app/e2e.sh runs it.
TEMPLATE = app
TARGET = e2e
include(../../../app/app.pri)
QT += testlib
SOURCES += e2e.cpp
isEmpty(OMAFILES_CORE): error(Say where libomafiles_core.a is: OMAFILES_CORE=...)
PRE_TARGETDEPS += $$OMAFILES_CORE
LIBS += $$OMAFILES_CORE -lpthread -ldl -lm
!isEmpty(SANITIZE) {
    QMAKE_CXXFLAGS += -fsanitize=address,undefined -fno-omit-frame-pointer
    QMAKE_LFLAGS += -fsanitize=address,undefined
}
