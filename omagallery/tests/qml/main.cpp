// SPDX-License-Identifier: MIT
#include "iconprovider.h"
#include "imagejobs.h"
#include "photolist.h"
#include "thumbprovider.h"
#include <QDate>
#include <QPainter>
#include <QPainterPath>
#include <QQmlEngine>
#include <QRandomGenerator>
#include <QtQuickTest>

// Pictures drawn from the photo's id: the same one always looks the same.
class Drawn : public ImageJobs {
public:
    explicit Drawn(bool square) : m_square(square) {}
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requested) override {
        return start([id, requested, square = m_square](const auto &) { return draw(id, requested, square); });
    }
private:
    static QImage draw(const QString &id, const QSize &requested, bool square) {
        if (id.contains("broken")) return {};
        QRandomGenerator dice(quint32(qHash(QString::fromUtf8(ThumbProvider::pathOf(id)), 7)));
        const bool upright = dice.bounded(3) == 0;
        QSizeF size = square ? QSizeF(320, 320) : upright ? QSizeF(3, 4) : QSizeF(4, 3);
        if (!square) size.scale(QSizeF(requested), Qt::KeepAspectRatio);
        QImage image(size.toSize().expandedTo({1, 1}), QImage::Format_RGB32);
        QPainter p(&image);
        p.setRenderHint(QPainter::Antialiasing);
        const double w = image.width(), h = image.height();
        const int hue = dice.bounded(360);
        QLinearGradient sky(0, 0, 0, h);
        sky.setColorAt(0, QColor::fromHsv(hue, 120, 200));
        sky.setColorAt(1, QColor::fromHsv((hue + 40) % 360, 70, 245));
        p.fillRect(image.rect(), sky);
        p.setPen(Qt::NoPen);
        p.setBrush(QColor(255, 244, 214));
        p.drawEllipse(QPointF(w * (.2 + dice.generateDouble() * .6), h * .3), w * .07, w * .07);
        for (int layer = 0; layer < 3; ++layer) {
            QPainterPath hill(QPointF(0, h));
            double y = h * (.55 + layer * .14);
            for (int i = 0; i <= 8; ++i) hill.lineTo(w * i / 8, y + (dice.generateDouble() - .5) * h * .2);
            hill.lineTo(w, h);
            p.setBrush(QColor::fromHsv((hue + 150) % 360, 90 + layer * 20, 170 - layer * 45));
            p.drawPath(hill);
        }
        return image;
    }
    bool m_square;
};

// Fills lists with photos that are not there.
class Maker : public QObject {
    Q_OBJECT
public:
    Q_INVOKABLE QString shots() const { return qEnvironmentVariable("OMAGALLERY_SHOTS", "/w/shots"); }
    // `count` photos, `perDay` on each day going back from today at noon.
    Q_INVOKABLE void fill(PhotoList *list, int count, int perDay) {
        Shots all;
        const qint64 noon = QDate(1970, 1, 1).daysTo(QDate::currentDate()) * 86400 + 43200;
        for (int i = 0; i < count; ++i) all.append(shot(i, noon - qint64(i / perDay) * 86400 - i % perDay));
        list->set(all);
    }
    Q_INVOKABLE void remove(PhotoList *list, const QStringList &ids) {
        Shots left;
        for (const auto &s : list->shots()) if (!ids.contains(s->id)) left.append(s);
        list->set(left);
    }
    Q_INVOKABLE void copy(PhotoList *from, PhotoList *to, int first, int count) { to->set(from->shots().mid(first, count)); }
    // A new photo at a place in the list, dated like its neighbour.
    Q_INVOKABLE void insert(PhotoList *list, int at, const QString &name, bool video) {
        auto all = list->shots();
        auto s = std::make_shared<Shot>(*shot(0, all.isEmpty() ? 0 : all[qMin(at, int(all.size()) - 1)]->taken));
        s->name = name; s->id = "/home/u/Pictures/" + QString::fromUtf8(name.toUtf8().toPercentEncoding()); s->video = video;
        all.insert(at, s);
        list->set(all);
    }
private:
    static ShotPtr shot(int i, qint64 taken) {
        auto s = std::make_shared<Shot>();
        s->name = QStringLiteral("IMG_%1.jpg").arg(i, 5, 10, QLatin1Char('0'));
        s->folder = "/home/u/Pictures";
        s->id = s->folder + '/' + s->name;
        s->taken = taken; s->modified = taken; s->size = 2'400'000 + i; s->dated = true;
        return s;
    }
};

class Setup : public QObject {
    Q_OBJECT
public slots:
    void qmlEngineAvailable(QQmlEngine *engine) {
        qmlRegisterType<PhotoList>("Gallery.Test", 1, 0, "PhotoList");
        qmlRegisterType<Selection>("Gallery.Test", 1, 0, "Selection");
        qmlRegisterType<Maker>("Gallery.Test", 1, 0, "Maker");
        qmlRegisterUncreatableType<Timeline>("Gallery.Test", 1, 0, "Timeline", "belongs to a PhotoList");
        engine->addImageProvider("icon", new IconProvider);
        engine->addImageProvider("appicon", new AppIconProvider);
        engine->addImageProvider("shot", new Drawn(true));
        engine->addImageProvider("picture", new Drawn(false));
    }
};

QUICK_TEST_MAIN_WITH_SETUP(gallery, Setup)
#include "main.moc"
