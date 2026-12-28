# SPDX-License-Identifier: MIT
# Needs the Rust core built first; bin/build does both. Another place for it:
#   qmake6 OMAGALLERY_CORE=/path/to/libomagallery_core.a
TEMPLATE = app
TARGET = omagallery
CONFIG += release
isEmpty(OMAGALLERY_CORE): OMAGALLERY_CORE = $$PWD/core/target/release/libomagallery_core.a
include(app/app.pri)
SOURCES += app/main.cpp
