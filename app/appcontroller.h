// SPDX-License-Identifier: MIT
#pragma once
#include "core.h"
#include "photolist.h"
#include <QSettings>
#include <QThreadPool>
#include <QVariantList>
#include <QVariantMap>

// `app` in QML (docs/CONTRACT.md, section 2): the library, its albums, and
// what can be done with a photo. One file operation runs at a time.
class AppController : public QObject {
    Q_OBJECT
    Q_PROPERTY(PhotoList *photos READ photos CONSTANT)     // all
    Q_PROPERTY(PhotoList *album READ album CONSTANT)       // those of the open album
    Q_PROPERTY(PhotoList *given READ given CONSTANT)       // the file the app was started with
    Q_PROPERTY(QVariantList albums READ albums NOTIFY albumsChanged)
    Q_PROPERTY(QString albumId READ albumId NOTIFY albumIdChanged)
    Q_PROPERTY(QString albumLabel READ albumLabel NOTIFY albumIdChanged)
    Q_PROPERTY(bool complete READ complete NOTIFY stateChanged)
    Q_PROPERTY(int waiting READ waiting NOTIFY stateChanged)
    Q_PROPERTY(bool hasPlaces READ hasPlaces NOTIFY stateChanged)
    Q_PROPERTY(bool months READ months NOTIFY monthsChanged)
    Q_PROPERTY(bool canShare READ canShare NOTIFY canShareChanged)
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
    Q_PROPERTY(QString undoLabel READ undoLabel NOTIFY busyChanged) // "" when there is nothing to undo
public:
    explicit AppController(Core *core, QObject *parent = nullptr);
    ~AppController() override;

    PhotoList *photos() { return &m_photos; }
    PhotoList *album() { return &m_album; }
    PhotoList *given() { return &m_given; }
    QVariantList albums() const { return m_albums; }
    QString albumId() const { return m_albumId; }
    QString albumLabel() const;
    bool complete() const { return m_library.complete; }
    int waiting() const { return m_library.waiting; }
    bool hasPlaces() const { return m_library.roots > 0; }
    bool months() const { return m_photos.rowsConst().months(); }
    bool canShare() const { return m_canShare; }
    bool busy() const { return m_op != 0; }
    QString undoLabel() const { return m_undoLabel; }

    Q_INVOKABLE void openAlbum(const QString &id);
    Q_INVOKABLE void closeAlbum() { openAlbum({}); }
    Q_INVOKABLE void setMonths(bool on);
    Q_INVOKABLE void trash(const QStringList &ids);
    Q_INVOKABLE void undo();
    Q_INVOKABLE void share(const QStringList &ids);
    Q_INVOKABLE void play(const QString &id); // in its default app
    Q_INVOKABLE void openWith(const QString &id, const QString &appId, bool remember);
    Q_INVOKABLE QVariantMap appsFor(const QString &id);
    // Answers with detailsReady: {id, name, where, taken, dated, bytes, width, height, format, video}
    Q_INVOKABLE void details(const QString &id);

    // A file from the command line; "" for none.
    void show(const QString &id);
    // Back in front: things may have changed meanwhile.
    void returned();

    static QString resultText(const QString &op, const QJsonObject &result);

signals:
    void albumsChanged();
    void albumIdChanged();
    void stateChanged();
    void monthsChanged();
    void canShareChanged();
    void busyChanged();
    void toast(const QString &text, bool canUndo);
    void chooseApp(const QString &id);
    void shown(const QString &id);          // look at this one now, in `given`
    void restored(const QStringList &ids);  // back from the trash
    void detailsReady(const QVariantMap &info);

private:
    void take(const Library &library);
    void fillAlbum();
    void start(const QJsonObject &request);
    const Shot *find(const QString &id) const;

    Core *m_core;
    PhotoList m_photos, m_album, m_given;
    Library m_library;
    QVariantList m_albums;
    QString m_albumId;
    QSettings m_prefs;
    Core::Token m_watch = 0, m_op = 0;
    QStringList m_trashed; // what undo would bring back, as far as we know
    QString m_undoLabel;
    QDate m_today;
    bool m_canShare = false;
    QThreadPool m_readers;
};
