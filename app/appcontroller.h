// SPDX-License-Identifier: MIT
#pragma once
#include "core.h"
#include "filesmodel.h"
#include "selection.h"
#include <QThreadPool>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>

// `app` in QML (docs/CONTRACT.md, section 2): where we are, what is running
// and what may be done. Holds no file knowledge of its own.
//
// One file operation runs at a time. Asking for a second one while the first
// is busy is refused with a toast and changes nothing.
class AppController : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString dir READ dir NOTIFY dirChanged)
    Q_PROPERTY(QString title READ title NOTIFY dirChanged)
    Q_PROPERTY(QVariantList crumbs READ crumbs NOTIFY dirChanged)
    Q_PROPERTY(bool inTrash READ inTrash NOTIFY dirChanged)
    Q_PROPERTY(bool canGoUp READ canGoUp NOTIFY dirChanged)
    Q_PROPERTY(QVariantList places READ places NOTIFY placesChanged)
    Q_PROPERTY(bool loading READ loading NOTIFY loadingChanged)
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)
    Q_PROPERTY(bool searching READ searching NOTIFY searchingChanged)
    Q_PROPERTY(QVariantMap prefs READ prefs NOTIFY prefsChanged)
    Q_PROPERTY(QVariant clipboard READ clipboard NOTIFY clipboardChanged)
    Q_PROPERTY(QVariant job READ job NOTIFY jobChanged)
    Q_PROPERTY(QVariant ask READ ask NOTIFY askChanged)
    Q_PROPERTY(bool canShare READ canShare NOTIFY canShareChanged)
public:
    AppController(Core *core, FilesModel *files, Selection *selection, QObject *parent = nullptr);
    ~AppController() override;

    QString dir() const { return m_dir; }
    QString title() const { return m_title; }
    QVariantList crumbs() const { return m_crumbs; }
    bool inTrash() const { return isTrash(m_dir); }
    bool canGoUp() const { return !m_parent.isEmpty(); }
    QVariantList places() const { return m_places; }
    bool loading() const { return m_loading; }
    QString error() const { return m_error; }
    bool searching() const { return !m_query.isEmpty(); }
    QVariantMap prefs() const { return m_prefs.toVariantMap(); }
    QVariant clipboard() const;
    QVariant job() const;
    QVariant ask() const { return m_ask; }
    bool canShare() const { return !m_shareCommand.isEmpty(); }

    // Opens the home folder, a folder, or the folder of a file and shows it there.
    void openFirst(const QString &id);
    // For other programs (showitems.h): `form` is "items", "folders" or
    // "properties". Shows the folder and marks what was asked for, or says
    // why it cannot. All of it must lie in the first one's folder.
    void show(const QString &form, const QStringList &ids);
    // For a file dialog: from here on nothing can be deleted, moved, renamed,
    // opened or kept as a setting, only folders be made. There is no way back.
    void limitToPicking();

    Q_INVOKABLE void open(const QString &dirId);
    Q_INVOKABLE bool goUp();
    Q_INVOKABLE void reload();
    Q_INVOKABLE void search(const QString &text);
    Q_INVOKABLE void setPref(const QString &name, const QVariant &value);
    Q_INVOKABLE void activate(const QString &id);
    Q_INVOKABLE void openWith(const QString &id, const QString &appId, bool remember);
    Q_INVOKABLE QVariantMap appsFor(const QString &id);
    // Reads for the preview screen, `form` being "text" or "pdf". Answers with
    // one previewReady, which has the id and what Preview::read says.
    Q_INVOKABLE void preview(const QString &id, const QString &form);
    Q_INVOKABLE void copy(const QStringList &ids) { setClipboard(ids, false); }
    Q_INVOKABLE void cut(const QStringList &ids) { setClipboard(ids, true); }
    Q_INVOKABLE void clearClipboard();
    Q_INVOKABLE void paste();
    Q_INVOKABLE void trash(const QStringList &ids);
    Q_INVOKABLE void restore(const QStringList &ids);
    Q_INVOKABLE void deleteForever(const QStringList &ids);
    Q_INVOKABLE void emptyTrash();
    Q_INVOKABLE void rename(const QString &id, const QString &name);
    Q_INVOKABLE void mkdir(const QString &name) { create(QStringLiteral("mkdir"), name); }
    Q_INVOKABLE void mkfile(const QString &name) { create(QStringLiteral("mkfile"), name); }
    Q_INVOKABLE QString checkName(const QString &name);
    Q_INVOKABLE void undo();
    Q_INVOKABLE void cancelJob();
    Q_INVOKABLE void answer(const QString &action, bool all);
    // Measures in the background; every update is a propertiesChanged with
    // `done` false until the last. An empty list stops the measuring.
    Q_INVOKABLE void properties(const QStringList &ids);
    Q_INVOKABLE void share(const QStringList &ids);
    Q_INVOKABLE void addBookmark(const QString &id);
    Q_INVOKABLE void removeBookmark(const QString &id);

    void refreshPlaces();
    // Back in front: drives, LocalSend and the trash (which has no watch) may
    // have changed meanwhile.
    void returned();

    // What to tell the user about a finished operation. Says no more than the
    // core reported.
    static QString resultText(const QString &op, const QJsonObject &result);

signals:
    void dirChanged();
    void placesChanged();
    void loadingChanged();
    void errorChanged();
    void searchingChanged();
    void prefsChanged();
    void clipboardChanged();
    void jobChanged();
    void askChanged();
    void canShareChanged();
    void toast(const QString &text, bool canUndo);
    void chooseApp(const QString &id);
    void revealed(const QString &id);
    void showing(); // another program's request comes: whatever covers the list should go
    void marked(const QStringList &ids);
    void propertiesWanted(const QStringList &ids);
    void propertiesChanged(const QVariantMap &info);
    void previewReady(const QVariantMap &info);

private:
    enum class Fill { Fresh, Update }; // rows as they come, or a diff at the end
    static bool isTrash(const QString &id) { return id == QLatin1String("trash:"); }
    void markAsked();
    void startListing(Fill fill);
    void refresh(); // the shown list may be out of date
    void listed(const CoreEvent &event);
    void startWatch();
    void folderGone();
    void setLoading(bool on);
    void setError(const QString &text);
    void setClipboard(const QStringList &ids, bool move);
    void create(const QString &op, const QString &name);

    using Finished = std::function<void(const QJsonObject &result)>;
    // `label` empty: too quick to show as a running job.
    bool startOperation(const QJsonObject &request, const QString &label, Finished finished = {});
    void operationEvent(const CoreEvent &event);

    Core *m_core;
    FilesModel *m_files;
    Selection *m_selection;

    QString m_dir, m_title, m_parent, m_error, m_query, m_reveal;
    QVariantList m_crumbs, m_places;
    QJsonObject m_prefs;
    bool m_loading = false;

    Core::Token m_list = 0, m_watch = 0, m_op = 0, m_measure = 0;
    Fill m_fill = Fill::Fresh;
    bool m_stale = false;     // something changed since the running listing began
    bool m_firstBatch = true; // the rows still belong to an earlier search
    Entries m_incoming;
    QTimer m_refresh;

    QStringList m_clip;
    bool m_clipMove = false;
    QString m_opName;
    QVariantMap m_job;
    QVariant m_ask;
    Finished m_finished;
    QStringList m_shareCommand;
    QStringList m_marks; // asked for by show(), until the list is there
    bool m_marksProperties = false, m_picking = false;
    QThreadPool m_previews;
};
