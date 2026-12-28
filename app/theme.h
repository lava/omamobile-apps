// SPDX-License-Identifier: MIT
#pragma once
#include <QColor>
#include <QFileSystemWatcher>
#include <QHash>
#include <QObject>
#include <QProcess>
#include <QTimer>

// Omarchy's current theme, followed live. Colours come from colors.toml, the
// text size from shell.toml's [font] base-size, the corner radius from
// Hyprland, and the family is the system monospace (or OMARCHY_MENU_FONT),
// the same sources as Omamobile's Settings.
class Theme : public QObject {
    Q_OBJECT
#define THEME_COLOR(name) Q_PROPERTY(QColor name READ name NOTIFY changed) \
public: QColor name() const { return m_colors.name; }
    THEME_COLOR(background) THEME_COLOR(foreground) THEME_COLOR(accent) THEME_COLOR(muted)
    THEME_COLOR(error) THEME_COLOR(surface) THEME_COLOR(raised) THEME_COLOR(separator)
    THEME_COLOR(scrim) THEME_COLOR(selection) THEME_COLOR(pressed) THEME_COLOR(onAccent) THEME_COLOR(folder)
#undef THEME_COLOR
    Q_PROPERTY(QString fontFamily READ fontFamily CONSTANT)
    Q_PROPERTY(qreal fontScale READ fontScale NOTIFY changed)
    Q_PROPERTY(qreal radius READ radius NOTIFY changed)
public:
    struct Colors {
        QColor background, foreground, accent, muted, error, surface, raised, separator, scrim, selection,
            pressed, onAccent, folder;
        bool operator==(const Colors &) const = default;
    };
    explicit Theme(QObject *parent = nullptr);
    ~Theme() override;
    QString fontFamily() const { return m_family; }
    qreal fontScale() const { return m_fontScale; }
    qreal radius() const { return m_radius; }

    static Colors colorsFrom(const QByteArray &toml);
    static qreal fontScaleFrom(const QByteArray &shellToml);
    static qreal contrast(const QColor &a, const QColor &b);
signals:
    void changed();
private:
    void reload();
    void watch();
    void askRadius();
    QString m_root, m_dir; // .../omarchy/current and its theme/
    QString m_family;
    Colors m_colors;
    qreal m_fontScale = 1, m_radius = 0;
    QFileSystemWatcher m_watcher;
    QTimer m_settle;
    QProcess m_hyprctl;
};
