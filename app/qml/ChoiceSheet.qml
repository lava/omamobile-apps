// SPDX-License-Identifier: MIT
// One of a few values.
import QtQuick
import Omakit

ActionSheet {
    id: sheet
    property var values: []          // [{value, label}]
    property var current
    signal given(var value)
    actions: values.map((v, i) => ({ key: String(i), label: v.label, on: v.value === current, round: true }))
    onChosen: key => given(values[Number(key)].value)
}
