# Omafiles: how the parts fit

A phone file manager in the spirit of Material Files (design only: that
project is GPL-3.0, take no code, strings or icons from it).

    app/qml/*.qml      the interface            (QML, no file access of its own)
    app/*.cpp, *.h     thin Qt layer            (list model, clipboard, previews)
    ../omakit/         shared with other apps   (controls, icons, theme, thumbnails)
    core/              all file work            (Rust staticlib, no Qt)

## 1. Core C ABI (core/omafiles_core.h)

    typedef void (*omf_event_cb)(uint64_t job, const char *json, void *user);
    char    *omf_call(const char *json);                       /* quick, any thread */
    uint64_t omf_start(const char *json, omf_event_cb, void*); /* async, returns job id > 0 */
    bool     omf_answer(uint64_t job, const char *json);       /* reply to an "ask" event */
    void     omf_cancel(uint64_t job);
    void     omf_free(char *);

UTF-8 JSON. Events come from worker threads; the string is valid only during
the callback. Each job ends with exactly one event `{"type":"done",...}`,
also when cancelled or failed; no event follows it. A panic never crosses the
ABI: it becomes an error. `omf_start` never calls back before it returns.

**Paths are ids.** A file name need not be UTF-8. Every path that crosses the
ABI is an `id`: the absolute path with every byte outside
`A-Z a-z 0-9 / . _ ~ -` percent-encoded. Interface code treats ids as opaque
and shows `name` / `label` (lossy UTF-8) instead. Never use a label as a path.

Errors: `{"error":{"code":"...","message":"..."}}`, code one of `not_found
permission exists not_empty no_space invalid_name read_only cancelled
unsupported io`. message is one plain English sentence for the user.

### omf_call requests -> replies (`op` selects)

| op | in | out |
| --- | --- | --- |
| `places` | | `{places:[{id,label,kind}]}` kind: home, documents, downloads, music, pictures, videos, projects, drive, bookmark, root, trash. The trash's id is `trash:`. Only folders that exist; mounted removable drives as `drive` with `free`,`total` |
| `crumbs` | id | `{crumbs:[{id,label}]}` from the nearest place (Home, a drive, else `/`) down to id |
| `parent` | id | `{id}` or `{id:null}` at the top |
| `check_name` | dir,name | `{ok:true}` or an error (`invalid_name`, `exists`) |
| `exists` | id | `{exists,is_dir}` |
| `bookmark_add` / `bookmark_remove` | id | `{}` (GTK bookmarks file) |
| `apps` | id | `{mime,default:appid|null,apps:[{id,name,icon}]}` best first |
| `open` | id, app? , remember? | launches with the app or the default; `{}`. No handler: error `unsupported` |
| `prefs_get` / `prefs_set` | prefs? | `{prefs:{sort:"name|size|date|type",ascending,folders_first,show_hidden,view:"list|grid",ask_open}}`, in `$XDG_CONFIG_HOME/omafiles/prefs.json`, written atomically |
| `undo_info` | | `{available,label}` for the last undoable operation in this process |

### omf_start jobs

| op | in | events before done | done |
| --- | --- | --- | --- |
| `list` | dir id or `trash:`, sort, ascending, folders_first, show_hidden | `{type:"entries",entries:[Entry]}` in batches, already sorted overall | `{type:"done",count}` |
| `watch` | dir id | `{type:"changed"}` coalesced to at most 4 a second; `{type:"gone"}` | when cancelled |
| `search` | dir id, text, show_hidden | `entries` batches, `Entry.where` = folder label | `{count,truncated}` max 2000 |
| `properties` | ids | `{type:"progress",bytes,files,folders}` | `{name,where,kind,mime,bytes,files,folders,modified,created?,mode,owner,group,link_target?}` |
| `copy` / `move` | ids, dest | `progress`, `ask` | Result |
| `trash` | ids | `progress` | Result |
| `restore` | ids (trash entries) | `progress`,`ask` | Result |
| `delete` | ids, confirmed:true | `progress` | Result. Permanent. Refused without confirmed |
| `empty_trash` | confirmed:true | `progress` | Result |
| `rename` | id, name | | Result + `id` |
| `mkdir` / `mkfile` | dir, name | | Result + `id` |
| `undo` | | `progress` | Result + `label` |

Entry: `{id,name,is_dir,is_link,broken,size,modified,items?,kind,mime,hidden,
writable,where?}`; `modified` is unix seconds; `items` a folder's visible child
count (absent when unreadable); kind: folder image video audio text code pdf
document archive app other. Trash entries add `origin` (label) and `deleted`.

progress: `{type:"progress",bytes,total_bytes,files,total_files,name}`, at most 10 a second.

ask: `{type:"ask",name,src:{size,modified,is_dir},dst:{size,modified,is_dir}}`.
The job waits for omf_answer `{action:"replace|keep_both|skip|merge|cancel",all:bool}`.
merge only when both are folders. Cancelling the job also ends the wait.

Result: `{type:"done",ok:n,skipped:n,failed:[{name,code,message}],cancelled:bool,undoable:bool}`
or `{type:"done",error:{...}}` when nothing could start.

### Rules for file safety

1. Never overwrite without an answer of `replace`. Creation and rename use
   no-replace primitives (renameat2 RENAME_NOREPLACE, O_EXCL), not check-then-act.
2. A cross-filesystem move deletes a source only after its copy is complete
   and synced. Cancel or failure leaves each source whole; a half-written
   destination file is removed (write to a temporary name, then rename).
3. `replace` keeps the old one until the new one is in place, then moves it to
   the trash. Where that is not possible (a drive without a trash, no space
   left) it is deleted. "Replace all" never replaces what the same job put
   there: those are kept both.
4. Never follow a symlink when deleting, trashing or recursing; copy links as links.
5. Refuse: a folder into itself, `/`, home itself, a mount point, `trash:` as a destination.
6. Undo never destroys data made since: undoing a copy trashes the copies;
   undoing a move or rename uses no-replace. What was replaced comes back from
   the trash; a copy whose predecessor is gone for good stays where it is.
7. delete and empty_trash exist only behind `confirmed`, and are not undoable.

## 2. What C++ gives QML

Context properties; every id is an opaque string.

`app`:
- props: `string dir`, `string title`, `var crumbs`, `var places`, `bool loading`,
  `string error`, `bool inTrash`, `bool searching`, `bool canGoUp`,
  `var prefs`, `var clipboard` ({count, move} or null), `var job` (null or
  {op,label,fraction (-1 unknown),name,cancellable}), `var ask` (null or the ask event)
- `open(dirId)`, `goUp() -> bool`, `reload()`, `search(text)` ("" ends it), `setPref(name, value)`
- `preview(id, "text"|"pdf")`, answered by `previewReady({id, lines, cut} | {id, pages, ratio} | {id, error})`; pictures are
  `image://picture/<id>` and pages `image://page/<id>?n=1`
- `activate(id)` (folder: open; file: default app, or emits chooseApp), `openWith(id, appId, remember)`,
  `appsFor(id) -> var`
- `copy(ids)`, `cut(ids)`, `clearClipboard()`, `paste()`
- `trash(ids)`, `restore(ids)`, `deleteForever(ids)`, `emptyTrash()`: the last two are
  called only after the interface's own confirm dialog
- `rename(id, name)`, `mkdir(name)`, `mkfile(name)`, `checkName(name) -> string` ("" fine, else the reason)
- `undo()`, `cancelJob()`, `answer(action, all)`
- `properties(ids)` -> signal `propertiesChanged(var info)`; `share(ids)`; `addBookmark(id)`, `removeBookmark(id)`
- signals: `toast(string text, bool canUndo)`, `chooseApp(string id)`, `revealed(string id)`

`files`: QAbstractListModel. Roles: `fileId name isDir isLink broken sizeText dateText
detail kind iconSource thumbSource hidden where selected`. `int count`,
`ids(rows) -> list`. Updates keep the scroll position (row changes, no reset, when
the same folder reloads).

`selection`: `int count`, `bool active`, `toggle(id)`, `set(id, bool)`, `clear()`,
`selectAll()`, `var ids`. Survives reloads; ids that are gone drop out.
Cleared when the folder changes.

`theme`: colours background foreground accent muted error surface raised separator scrim
selection pressed onAccent; `string fontFamily`, `real fontScale`, `real radius`; follows
`~/.local/state/omarchy/current/theme/colors.toml` live, with built-in fallbacks.

Images: `image://icon/<name>?color=<#rrggbb>` tinted app icons,
`image://thumb/<id>` thumbnails (async, cancellable, bounded size).

## 3. Interface rules (what this app is for)

1. A swipe only ever scrolls. It never selects, drags or highlights. Press
   feedback appears after a short delay and goes as soon as a scroll starts.
2. One tap opens. There is no double click for that anywhere. With `ask_open`, the default, a file is looked at first:
   pictures, PDFs and text on the preview screen, anything else as "Open with", and Back leaves either untouched.
3. Long press selects and starts selection mode; then taps toggle. Never on a swipe.
4. Every touch target is at least 48x48 logical px; list rows 64 or more.
5. Works from 320 px wide, upright and on its side; no horizontal overflow at font scale 1.3.
6. Back (Escape and the Back key; the shell sends Escape for the edge swipe): closes the
   top dialog, sheet or drawer, then the selection, then the search, then goes up a
   folder, then leaves the app.
7. No window buttons. Nothing that needs hover, right click or a keyboard.
8. Every destructive act has either Undo (trash) or a confirm dialog (delete for ever).
9. File names are plain text always (textFormat: Text.PlainText), elided in the middle
   in lists and shown whole in properties.

## 4. Test safety

No test, script or trial run touches real user files. Tests make their own
mktemp directory and set HOME, XDG_CONFIG_HOME, XDG_DATA_HOME, XDG_STATE_HOME
and XDG_CACHE_HOME inside it.

## 5. The file dialog

`PickerUi.qml` is a second interface from the same parts, in a process of its
own (docs/PORTAL.md). `app` is limited to picking there: only `mkdir` changes
anything, `setPref` is for this dialog only, there is no trash, and nothing is
opened. Besides section 2 it has `picker`:

- constant: `string mode` ("open", "folder", "save", "saveMany"), `bool multiple`, `string title`,
  `string appName` ("" unknown), `string acceptLabel` ("" none given), `list filters` (names), `int fileCount`
- `int filter` (-1 none; may be set), `var choices` [{id, label, options: [{id, label}], value}] (no options: "true" or "false"),
  `string suggestedName`, `bool canWrite` (into the folder shown)
- `accepts(id) -> bool`, `setChoice(id, value)`, `takeName(id)`, `nameProblem(name) -> string`, `replaces(name) -> bool`,
  `renamedHere() -> int`
- the answer, once: `choose(ids)`, `chooseFolder()`, `save(name)`, `saveAll()` (each false if it cannot be), `cancel()`

The parts used by both ask their `shell`: `picking`, `dimmed(entry)`, `markedIds`, and while picking `canLook(entry)`.

One tap selects a file (a toggle with `multiple`) and opens a folder; a long press or the eye looks at it.
Files the filter leaves out are dimmed and do nothing. Back: dialog or sheet, preview, search, name field, the
selection of several, then back through the folders one came by, and at the first it cancels.
"Save" over a file asks first, and never touches the file: the calling app writes it.

For "show in folder", `app` has the signals `showing()` (close what covers the list), `marked(ids)` and
`propertiesWanted(ids)`.
