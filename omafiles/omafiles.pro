# SPDX-License-Identifier: MIT
# Needs the Rust core built first; bin/build does both. Another place for it:
#   qmake6 OMAFILES_CORE=/path/to/libomafiles_core.a
TEMPLATE = app
TARGET = omafiles
CONFIG += release
include(app/app.pri)
SOURCES += app/main.cpp
isEmpty(OMAFILES_CORE): OMAFILES_CORE = $$PWD/core/target/release/libomafiles_core.a
PRE_TARGETDEPS += $$OMAFILES_CORE
LIBS += $$OMAFILES_CORE -lpthread -ldl -lm
