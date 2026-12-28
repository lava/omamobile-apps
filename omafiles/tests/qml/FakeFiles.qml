import QtQuick

// `files` as in the contract: the same roles, count and ids(rows).
ListModel {
    dynamicRoles: false
    function ids(rows) { return Array.from(rows).map(r => get(r).fileId) }
}
