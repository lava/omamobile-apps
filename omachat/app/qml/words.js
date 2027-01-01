// SPDX-License-Identifier: MIT
// What a tool did, in a line for people. The result is shown as the tool gave it, never as the model tells it.
.pragma library

const names = {
    timer_set: ["Timer set", "Timer not set"], alarm_set: ["Alarm set", "Alarm not set"],
    alarm_list: ["Looked at alarms", "Alarms not read"], alarm_cancel: ["Alarm removed", "Alarm not removed"],
    calendar_list: ["Looked at the calendar", "Calendar not read"], calendar_add: ["Event added", "Event not added"],
    calendar_edit: ["Event changed", "Event not changed"], calendar_delete: ["Event deleted", "Event not deleted"],
    note_create: ["Note created", "Note not created"], note_add: ["Added to note", "Note not changed"],
    note_edit: ["Note replaced", "Note not changed"], note_read: ["Read a note", "Note not read"],
    contact_find: ["Looked at contacts", "Contacts not read"],
    call_history: ["Looked at calls", "Calls not read"], call_start: ["Calling", "Not called"],
    now: ["Looked at the clock", "Clock not read"],
    note_search: ["Searched notes", "Notes not searched"], note_delete: ["Note deleted", "Note not deleted"]
}

function title(name, ok, result) {
    const refused = typeof result === "string" && result.startsWith("The user said no")
    return (names[name] || [name, name + " failed"])[ok && !refused ? 0 : 1]
}

function line(value) {
    if (typeof value !== "object" || value === null) return String(value)
    if (Array.isArray(value)) return value.map(line).join("\n")
    // The bridge gives the keys in alphabetical order. What it is about comes first.
    const first = ["who", "name", "title", "label"], keys = Object.keys(value)
    return first.filter(k => keys.includes(k)).concat(keys.filter(k => !first.includes(k)))
        .filter(k => k !== "id" && String(value[k]) !== "").map(k => String(value[k]).trim()).join(" · ")
}
