// SPDX-License-Identifier: MIT
#include "theme.h"
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QRegularExpression>
#include <algorithm>
#include <cmath>

namespace {
// Flat `key = value` lines, keys prefixed with their [section]. Values keep
// neither quotes nor comments; anything else is ignored.
QHash<QString, QString> scalars(const QByteArray &toml) {
    static const QRegularExpression section(QStringLiteral(R"(^\s*\[([\w.-]+)\]\s*(?:#.*)?$)"));
    static const QRegularExpression pair(
        QStringLiteral(R"re(^\s*([\w-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s#"']+))\s*(?:#.*)?$)re"));
    QHash<QString, QString> out;
    QString prefix;
    for (const auto &line : QString::fromUtf8(toml).split('\n')) {
        if (const auto s = section.match(line); s.hasMatch()) prefix = s.captured(1) + '.';
        else if (const auto p = pair.match(line); p.hasMatch())
            out.insert(prefix + p.captured(1), p.captured(2) + p.captured(3) + p.captured(4));
    }
    return out;
}
QByteArray readSmall(const QString &path) {
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? file.read(262144) : QByteArray();
}
QColor mix(const QColor &a, const QColor &b, qreal share) {
    return QColor::fromRgbF(float(a.redF() * share + b.redF() * (1 - share)),
                            float(a.greenF() * share + b.greenF() * (1 - share)),
                            float(a.blueF() * share + b.blueF() * (1 - share))).toRgb();
}
QColor faded(QColor c, qreal alpha) { c.setAlphaF(float(alpha)); return c; }
qreal luminance(const QColor &c) {
    const auto linear = [](qreal v) { return v <= .04045 ? v / 12.92 : std::pow((v + .055) / 1.055, 2.4); };
    return .2126 * linear(c.redF()) + .7152 * linear(c.greenF()) + .0722 * linear(c.blueF());
}
}

qreal Theme::contrast(const QColor &a, const QColor &b) {
    const qreal x = luminance(a), y = luminance(b);
    return (std::max(x, y) + .05) / (std::min(x, y) + .05);
}

Theme::Colors Theme::colorsFrom(const QByteArray &toml) {
    const auto values = scalars(toml);
    const auto pick = [&](std::initializer_list<const char *> keys, const QColor &fallback) {
        static const QRegularExpression hex(QStringLiteral("^#[0-9a-fA-F]{6}$"));
        for (const char *key : keys)
            if (const auto text = values.value(QLatin1String(key)); hex.match(text).hasMatch()) return QColor(text);
        return fallback;
    };
    const bool light = values.value(QStringLiteral("mode")) == QLatin1String("light");
    Colors c;
    c.background = pick({"background"}, light ? QColor("#f5f5f5") : QColor("#101315"));
    c.foreground = pick({"foreground"}, light ? QColor("#24282b") : QColor("#cacccc"));
    // Purple for what can be touched and yellow for folders, in the shades of
    // the theme. Where one of them can't be told from the background, and
    // where a theme has none, its accent does.
    const auto main = pick({"accent", "blue"}, c.foreground);
    const auto visible = [&](const QColor &wanted, qreal enough) { return contrast(wanted, c.background) >= enough ? wanted : main; };
    c.accent = visible(pick({"magenta", "color5"}, main), 3);
    c.folder = visible(pick({"yellow", "color3"}, main), 2.2);
    c.muted = pick({"muted", "color8"}, mix(c.foreground, c.background, .64));
    c.error = pick({"red", "color1"}, light ? QColor("#a83232") : QColor("#e06c75"));
    c.surface = pick({"lighter_background"}, mix(c.foreground, c.background, .06));
    c.raised = mix(c.foreground, c.surface, .05);
    c.separator = faded(c.foreground, .10);
    c.scrim = faded(Qt::black, light ? .35 : .55);
    c.selection = pick({"selection"}, mix(c.accent, c.background, .28));
    c.pressed = faded(c.foreground, .12);
    // The theme's own colours when they read well on the accent, else black or white.
    c.onAccent = contrast(c.background, c.accent) >= contrast(c.foreground, c.accent) ? c.background : c.foreground;
    if (contrast(c.onAccent, c.accent) < 4.5)
        c.onAccent = contrast(Qt::black, c.accent) >= contrast(Qt::white, c.accent) ? QColor(Qt::black) : QColor(Qt::white);
    return c;
}

qreal Theme::fontScaleFrom(const QByteArray &shellToml) {
    bool ok = false;
    const qreal base = scalars(shellToml).value(QStringLiteral("font.base-size")).toDouble(&ok);
    return ok && std::isfinite(base) && base >= 6 && base <= 36 ? base / 12.0 : 1.0;
}

Theme::Theme(QObject *parent)
    : QObject(parent), m_root(QDir::homePath() + QStringLiteral("/.local/state/omarchy/current")),
      m_dir(m_root + QStringLiteral("/theme")), m_family(qEnvironmentVariable("OMARCHY_MENU_FONT").trimmed()),
      m_colors(colorsFrom({})) {
    if (m_family.isEmpty()) m_family = QStringLiteral("monospace");
    // A theme switch is a burst of changes; look once it has settled.
    m_settle.setSingleShot(true);
    m_settle.setInterval(80);
    connect(&m_settle, &QTimer::timeout, this, &Theme::reload);
    const auto stir = [this] { m_settle.start(); };
    connect(&m_watcher, &QFileSystemWatcher::fileChanged, this, stir);
    connect(&m_watcher, &QFileSystemWatcher::directoryChanged, this, stir);
    connect(&m_hyprctl, &QProcess::finished, this, [this](int code) {
        const auto value = QJsonDocument::fromJson(m_hyprctl.readAllStandardOutput()).object()["int"];
        if (code != 0 || !value.isDouble()) return;
        const qreal radius = qBound(0, value.toInt(), 64);
        if (radius == m_radius) return;
        m_radius = radius;
        emit changed();
    });
    reload();
}

Theme::~Theme() {
    m_hyprctl.disconnect(this);
    if (m_hyprctl.state() == QProcess::NotRunning) return;
    m_hyprctl.kill();
    m_hyprctl.waitForFinished(500);
}

void Theme::reload() {
    watch(); // first, so a change while reading is noticed
    const auto toml = readSmall(m_dir + QStringLiteral("/colors.toml"));
    if (!toml.isEmpty()) { // in the middle of a swap there may be nothing: keep what we have
        const auto colors = colorsFrom(toml);
        const auto scale = fontScaleFrom(readSmall(m_dir + QStringLiteral("/shell.toml")));
        if (!(colors == m_colors) || scale != m_fontScale) {
            m_colors = colors;
            m_fontScale = scale;
            emit changed();
        }
    }
    askRadius();
}

void Theme::watch() {
    // Start over each time: after a rename or a symlink swap the old watches
    // still follow the old directory under the same name.
    if (const auto old = m_watcher.files() + m_watcher.directories(); !old.isEmpty()) m_watcher.removePaths(old);
    QStringList paths;
    for (const auto &path : {m_dir + QStringLiteral("/colors.toml"), m_dir + QStringLiteral("/shell.toml"), m_dir, m_root})
        if (QFileInfo::exists(path)) paths.append(path);
    if (!QFileInfo::exists(m_root)) {
        // No theme yet: wait for the nearest folder that will hold it.
        QString above = m_root;
        while (!QFileInfo::exists(above) && above.size() > QDir::homePath().size()) above = QFileInfo(above).path();
        if (QFileInfo::exists(above)) paths.append(above);
    }
    if (!paths.isEmpty()) m_watcher.addPaths(paths);
}

void Theme::askRadius() {
    if (!qEnvironmentVariableIsSet("HYPRLAND_INSTANCE_SIGNATURE") || m_hyprctl.state() != QProcess::NotRunning) return;
    m_hyprctl.start(QStringLiteral("hyprctl"), {"-j", "getoption", "decoration:rounding"});
    QTimer::singleShot(1500, &m_hyprctl, [this] { if (m_hyprctl.state() != QProcess::NotRunning) m_hyprctl.kill(); });
}
