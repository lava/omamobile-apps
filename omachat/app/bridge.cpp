// SPDX-License-Identifier: MIT
#include "bridge.h"
#include <QJsonDocument>
#include <QProcessEnvironment>
#include <QSettings>

Bridge::Bridge(const QString &backend, QObject *parent) : QObject(parent) {
    auto environment = QProcessEnvironment::systemEnvironment();
    environment.insert("PYTHONPATH", backend);
    environment.insert("PYTHONDONTWRITEBYTECODE", "1");
    m_process.setProcessEnvironment(environment);
    m_process.setProcessChannelMode(QProcess::ForwardedErrorChannel);
    connect(&m_process, &QProcess::readyReadStandardOutput, this, [this] {
        while (m_process.canReadLine()) {
            const auto message = QJsonDocument::fromJson(m_process.readLine());
            if (message.isObject()) emit received(message.object().toVariantMap());
        }
    });
    connect(&m_process, &QProcess::finished, this, [this] {
        emit received({{"event", "gone"}});
        if (m_starts < 5) m_again.start();
    });
    connect(&m_process, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart) emit received({{"event", "error"}, {"text", "Python did not start"}});
    });
    m_again.setSingleShot(true);
    m_again.setInterval(1000);
    connect(&m_again, &QTimer::timeout, this, &Bridge::start);
    QTimer::singleShot(0, this, &Bridge::start); // when the interface listens
}

Bridge::~Bridge() {
    m_process.disconnect(this);
    m_process.closeWriteChannel(); // it unloads the model and leaves
    if (m_process.state() != QProcess::NotRunning && !m_process.waitForFinished(4000)) m_process.kill();
    m_process.waitForFinished(1000);
}

void Bridge::start() {
    m_starts++;
    m_process.start("python3", {"-m", "omachat", "serve"});
}

void Bridge::send(const QVariantMap &command) {
    m_process.write(QJsonDocument(QJsonObject::fromVariantMap(command)).toJson(QJsonDocument::Compact) + '\n');
}

QString Bridge::remembered() const { return QSettings().value("model").toString(); }
void Bridge::remember(const QString &model) { QSettings().setValue("model", model); }
