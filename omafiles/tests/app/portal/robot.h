// SPDX-License-Identifier: MIT
#pragma once
class QQuickWindow;
// A finger for the dialogs of test_portal.cpp. What it does is in the dialog's
// title, which a test gives with its request: words with blanks between them.
//   tap:N row N        name:TEXT         accept, cancel, replace   the buttons
//   filter:N           choice:N[:ID]     back                      Escape
//   close the window   crash             wait for ever
void letRobotAt(QQuickWindow *window);
