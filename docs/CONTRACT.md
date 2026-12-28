# Omagallery: how the parts fit

    app/qml/*.qml      the interface            (QML, no file access of its own)
    app/*.cpp, *.h     thin Qt layer            (lists, thumbnails)
    core/              finding photos           (Rust staticlib, no Qt)
    ../omafiles/core   trash, undo, "open with" (the file manager's, unchanged)
    ../omakit          look, touch, theme       (the shared toolkit)

## 1. Core C ABI (core/omagallery_core.h)

The shape of Omafiles': UTF-8 JSON, quick calls and jobs. Paths cross it as
Omafiles' **ids**: the absolute path with every byte outside
`A-Z a-z 0-9 / . _ ~ -` percent-encoded. Errors are
`{"error":{"code","message"}}`, message being one sentence for the user.

`omg_call`:

| op | in | out |
| --- | --- | --- |
| `look` | ids | an `items` event for files from anywhere |
| `apps` | id | `{mime,default,apps:[{id,name,icon}]}`, without this app |
| `play` | id | opens it in the default app, or the next best if that is us |
| `open` | id, app, remember? | opens it with that app |
| `can_share` | | `{possible}`: whether LocalSend is there |
| `share` | ids | `{left_out}`: how many LocalSend cannot take |
| `undo_info` | | `{available,label}` |

`omg_start`:

| op | events | done |
| --- | --- | --- |
| `library` | `items`, at the start and after every change | when cancelled |
| `trash` (ids), `undo` | Omafiles' | Omafiles' Result |

No other operation of the file core can be reached: this app moves to the
trash and back, and never deletes, renames or writes to a photo.

`{"type":"items","complete":bool,"waiting":n,"roots":n,
"folders":[{id,label,where}],
"items":[[folder,name,taken,modified,size,video,dated],...]}`, always all of
them, newest first. `name` is encoded like an id. `complete` is false while
the folders are still being looked at, `waiting` counts the files whose date
is not read yet; those are not in it.

**Dates.** `taken` is wall clock time: what the clock showed where the photo
was taken, in seconds as if that had been UTC. From Exif DateTimeOriginal,
else DateTimeDigitized, else DateTime (`dated` = 1), else the time the file
was changed, in the time zone of now (`dated` = 0; videos always).

**What is found.** Files with the name of a picture or video, not empty, in
the Pictures and Videos folders of `user-dirs.dirs`, down to 32 levels and up
to 200,000 files. Not: links of any kind (the two folders themselves may be
links), hidden files and folders, folders with a `.nomedia` in them, sockets,
pipes. A folder set to `$HOME` counts as switched off. What cannot be read is
left out without a word.

**How.** Each look lists every folder and asks for size and time of every
file. Only new and changed files (by inode, size and time) are opened, and
only their headers, up to a limit per format. The result is kept in
`$XDG_CACHE_HOME/omagallery/index.json`; a damaged one is made again. inotify
says when to look again, at most a few times a second; `omg_poke` makes it do
so at once, and the app does that whenever it comes to the front, so that
nothing is missed where inotify has run out of watches.

## 2. What C++ gives QML

`app`: lists `photos`, `album`, `given` (a file from the command line);
`albums` ([{id,label,where,count,cover,version,video}], newest first);
`albumId`, `albumLabel`, `complete`, `waiting`, `hasPlaces`, `months`,
`canShare`, `busy`, `undoLabel`; `openAlbum(id)`, `closeAlbum()`,
`setMonths(on)`, `trash(ids)`, `undo()`, `share(ids)`, `play(id)`,
`openWith(id, app, remember)`, `appsFor(id)`, `details(id)`; signals
`toast(text, canUndo)`, `chooseApp(id)`, `shown(id)`, `restored(ids)`,
`detailsReady(info)`.

A `PhotoList` is a model of photos (`fileId name version video`) with `count`,
`revision`, `idAt(i)`, `indexOf(id)`, `at(i)`. Its `rows` are the same photos
as rows of a page: headings and rows of tiles, with exact heights.

`selection`: `count`, `active`, `ids`, `has(id)`, `toggle(id)`,
`beginDrag(i)`, `dragTo(i)`, `clear()`, `selectAll()`, `setList(list)`.

Images: `image://shot/<id>?v=<version>`, square thumbnails of 320 pixels, kept
in `$XDG_CACHE_HOME/omagallery/thumbs` (at most about 400 MB);
`image://picture/<id>`, the kit's, for the whole screen.

## 3. Interface rules

1. A swipe only ever scrolls. It never selects, opens or highlights.
2. One tap opens. In a selection it toggles.
3. A long press selects. The finger that stays down after it then selects all
   it passes, and scrolls near the upper and lower edge.
4. While a picture is enlarged, no swipe changes to another photo.
5. Every touch target is at least 48x48 logical px.
6. Back (Escape and the Back key) closes one thing at a time: sheet, viewer,
   selection, album, the Albums page, the app.
7. Trash always offers Undo, in the message and then in the menu until the app
   is closed. There is no permanent delete.
8. File names are plain text always.

## 4. Test safety

No test touches real user files. Each makes its own folder in /tmp, sets HOME
and the XDG folders inside it, and OMAFILES_SANDBOX, which keeps the file core
inside as well.
