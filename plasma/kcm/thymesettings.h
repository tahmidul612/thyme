// The settings page's link to thymed: Settings1 over the session bus.
#pragma once

#include <KQuickConfigModule>

#include <QJsonArray>
#include <QJsonObject>
#include <QTimer>

class QDBusError;

/// Shows what `Settings1.Get` returned with the user's unsaved changes on
/// top, and sends only those changes. The daemon checks and writes them; this
/// class never touches the config file and never sees a secret.
class ThymeSettings : public KQuickConfigModule
{
    Q_OBJECT

    /// Whether there are settings to show.
    Q_PROPERTY(bool ready READ ready NOTIFY stateChanged)
    Q_PROPERTY(bool loading READ loading NOTIFY stateChanged)
    /// False when no daemon is there and none could be started.
    Q_PROPERTY(bool running READ running NOTIFY stateChanged)
    /// One line about what is wrong, or empty.
    Q_PROPERTY(QString message READ message NOTIFY stateChanged)
    /// Whether the file has a mistake, so nothing can be saved.
    Q_PROPERTY(bool readOnly READ readOnly NOTIFY changed)
    /// `section.key` → value.
    Q_PROPERTY(QJsonObject values READ values NOTIFY changed)
    Q_PROPERTY(QJsonArray accounts READ accounts NOTIFY changed)
    Q_PROPERTY(QJsonArray projects READ projects NOTIFY changed)
    Q_PROPERTY(QJsonArray labels READ labels NOTIFY changed)
    Q_PROPERTY(QJsonArray renamedProjects READ renamedProjects NOTIFY changed)
    Q_PROPERTY(QJsonObject learning READ learning NOTIFY changed)
    /// Account id → `{"loading": bool, "error": string, "calendars": [...]}`.
    Q_PROPERTY(QJsonObject calendars READ calendars NOTIFY calendarsChanged)

public:
    ThymeSettings(QObject *parent, const KPluginMetaData &metaData);

    bool ready() const;
    bool loading() const;
    bool running() const;
    QString message() const;
    bool readOnly() const;
    QJsonObject values() const;
    QJsonArray accounts() const;
    QJsonArray projects() const;
    QJsonArray labels() const;
    QJsonArray renamedProjects() const;
    QJsonObject learning() const;
    QJsonObject calendars() const;

    Q_INVOKABLE void set(const QString &key, const QJsonValue &value);
    Q_INVOKABLE void setAccount(const QString &id, const QString &key, const QJsonValue &value);
    /// Drops the unsaved change of one key.
    Q_INVOKABLE void resetAccount(const QString &id, const QString &key);
    Q_INVOKABLE void setCalendar(const QString &account, const QString &id, const QString &key, const QJsonValue &value);
    Q_INVOKABLE void loadCalendars(const QString &account);
    /// Takes effect at once, not on Apply.
    Q_INVOKABLE void resetLearning();
    Q_INVOKABLE void copyText(const QString &text);

public Q_SLOTS:
    void load() override;
    void save() override;
    void defaults() override;

Q_SIGNALS:
    void stateChanged();
    void changed();
    void calendarsChanged();
    void learningReset(bool forGood);

private:
    enum State {
        Loading,
        Ready,
        NotRunning,
        Unavailable,
    };

    void fetch(bool keepEdits);
    void accept(const QString &json);
    void setState(State state, const QString &message);
    void failed(const QDBusError &error);
    void edited();
    bool isDefault() const;

    State m_state = Loading;
    QString m_message;
    // The view as the daemon sent it.
    QJsonObject m_view;
    // What the user changed since, in the shape of Apply's `changes`.
    QJsonObject m_settings;
    QJsonObject m_accounts;
    QJsonObject m_calendars;
    // Replies to an earlier request are dropped.
    int m_request = 0;
    QTimer m_retry;
};
