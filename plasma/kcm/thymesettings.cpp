#include "thymesettings.h"

#include <KLocalizedString>
#include <KPluginFactory>

#include <QClipboard>
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QDBusReply>
#include <QDBusServiceWatcher>
#include <QGuiApplication>
#include <QJsonDocument>

using namespace Qt::StringLiterals;

K_PLUGIN_CLASS_WITH_JSON(ThymeSettings, "kcm_thyme.json")

namespace
{
// These mirror thyme-model::ids. They are not in plasma/common/Ids.js, because
// that file goes into the lock-screen package too, which must not know them.
constexpr auto SERVICE = "io.github.tahmidul612.Thyme"_L1;
constexpr auto OBJECT = "/io/github/tahmidul612/Thyme"_L1;
constexpr auto SETTINGS = "io.github.tahmidul612.Thyme.Settings1"_L1;
constexpr auto AGENDA = "io.github.tahmidul612.Thyme.Agenda1"_L1;
constexpr auto ERRORS = "io.github.tahmidul612.Thyme.Error."_L1;

constexpr auto WORK_HOURS = "ranking.work_hours"_L1;

// Apply only edits a file, so an answer that takes longer is not coming.
constexpr int APPLY_TIMEOUT_MS = 5000;
constexpr int LOCKED_RETRY_MS = 3000;

QDBusMessage call(QLatin1StringView interface, const char *method, const QVariantList &arguments = {})
{
    auto m = QDBusMessage::createMethodCall(SERVICE, OBJECT, interface, QLatin1StringView(method));
    m.setArguments(arguments);
    return m;
}

QJsonObject parse(const QString &json)
{
    return QJsonDocument::fromJson(json.toUtf8()).object();
}

/// `edits` with one more change, or one less if the value is the saved one.
void put(QJsonObject &edits, const QString &key, const QJsonValue &value, const QJsonValue &saved)
{
    if (value == saved) {
        edits.remove(key);
    } else {
        edits.insert(key, value);
    }
}

void overlay(QJsonObject &onto, const QJsonObject &edits)
{
    for (auto it = edits.begin(); it != edits.end(); ++it) {
        onto.insert(it.key(), it.value());
    }
}

QJsonObject byId(const QJsonArray &list, const QString &id)
{
    for (const auto &v : list) {
        if (v["id"_L1].toString() == id) {
            return v.toObject();
        }
    }
    return {};
}
}

ThymeSettings::ThymeSettings(QObject *parent, const KPluginMetaData &metaData)
    : KQuickConfigModule(parent, metaData)
{
    setButtons(Apply | Default);
    m_retry.setSingleShot(true);
    m_retry.setInterval(LOCKED_RETRY_MS);
    connect(&m_retry, &QTimer::timeout, this, [this] {
        fetch(true);
    });
    // A daemon that starts or restarts while the page is open.
    auto watcher = new QDBusServiceWatcher(SERVICE, QDBusConnection::sessionBus(), QDBusServiceWatcher::WatchForRegistration, this);
    connect(watcher, &QDBusServiceWatcher::serviceRegistered, this, [this] {
        fetch(true);
    });
}

bool ThymeSettings::ready() const
{
    return m_state == Ready;
}

bool ThymeSettings::loading() const
{
    return m_state == Loading;
}

bool ThymeSettings::running() const
{
    return m_state != NotRunning;
}

QString ThymeSettings::message() const
{
    return m_message;
}

bool ThymeSettings::readOnly() const
{
    return m_view["problem"_L1].isString();
}

QJsonObject ThymeSettings::values() const
{
    auto all = m_view["settings"_L1].toObject();
    overlay(all, m_settings);
    return all;
}

QJsonArray ThymeSettings::accounts() const
{
    QJsonArray out;
    for (const auto &v : m_view["accounts"_L1].toArray()) {
        auto account = v.toObject();
        auto edits = m_accounts[account["id"_L1].toString()].toObject();
        edits.remove("calendars"_L1);
        overlay(account, edits);
        out.append(account);
    }
    return out;
}

QJsonArray ThymeSettings::projects() const
{
    return m_view["projects"_L1].toArray();
}

QJsonArray ThymeSettings::labels() const
{
    return m_view["labels"_L1].toArray();
}

QJsonArray ThymeSettings::renamedProjects() const
{
    // Without those that an unsaved change settles.
    const auto hidden = values()["lock.hidden_projects"_L1].toArray();
    QJsonArray out;
    for (const auto &v : m_view["renamed_hidden_projects"_L1].toArray()) {
        if (hidden.contains(v["hidden_as"_L1]) && !hidden.contains(v["name"_L1])) {
            out.append(v);
        }
    }
    return out;
}

QJsonObject ThymeSettings::learning() const
{
    return m_view["learning"_L1].toObject();
}

QJsonObject ThymeSettings::calendars() const
{
    auto all = m_calendars;
    for (auto it = all.begin(); it != all.end(); ++it) {
        const auto edits = m_accounts[it.key()]["calendars"_L1].toObject();
        auto entry = it.value().toObject();
        QJsonArray list;
        for (const auto &v : entry["calendars"_L1].toArray()) {
            auto calendar = v.toObject();
            overlay(calendar, edits[calendar["id"_L1].toString()].toObject());
            list.append(calendar);
        }
        entry.insert("calendars"_L1, list);
        it.value() = entry;
    }
    return all;
}

void ThymeSettings::set(const QString &key, const QJsonValue &value)
{
    put(m_settings, key, value, m_view["settings"_L1][key]);
    edited();
}

void ThymeSettings::setAccount(const QString &id, const QString &key, const QJsonValue &value)
{
    auto edits = m_accounts[id].toObject();
    put(edits, key, value, byId(m_view["accounts"_L1].toArray(), id)[key]);
    put(m_accounts, id, edits, QJsonObject());
    edited();
}

void ThymeSettings::resetAccount(const QString &id, const QString &key)
{
    setAccount(id, key, byId(m_view["accounts"_L1].toArray(), id)[key]);
}

void ThymeSettings::setCalendar(const QString &account, const QString &id, const QString &key, const QJsonValue &value)
{
    auto edits = m_accounts[account].toObject();
    auto all = edits["calendars"_L1].toObject();
    auto one = all[id].toObject();
    put(one, key, value, byId(m_calendars[account]["calendars"_L1].toArray(), id)[key]);
    put(all, id, one, QJsonObject());
    put(edits, u"calendars"_s, all, QJsonObject());
    put(m_accounts, account, edits, QJsonObject());
    edited();
    Q_EMIT calendarsChanged();
}

void ThymeSettings::edited()
{
    setNeedsSave(!readOnly() && !(m_settings.isEmpty() && m_accounts.isEmpty()));
    setRepresentsDefaults(isDefault());
    Q_EMIT changed();
}

bool ThymeSettings::isDefault() const
{
    const auto now = values();
    const auto defaults = m_view["defaults"_L1].toObject();
    for (auto it = defaults.begin(); it != defaults.end(); ++it) {
        const QJsonValue value = now[it.key()];
        const bool same = it.key() == WORK_HOURS ? !value["enabled"_L1].toBool() : value == it.value();
        if (!same) {
            return false;
        }
    }
    return true;
}

void ThymeSettings::load()
{
    KQuickConfigModule::load();
    fetch(false);
}

void ThymeSettings::fetch(bool keepEdits)
{
    if (!keepEdits) {
        m_settings = {};
        m_accounts = {};
        edited();
        Q_EMIT calendarsChanged();
    }
    const int request = ++m_request;
    auto watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(call(SETTINGS, "Get")), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, request](QDBusPendingCallWatcher *w) {
        w->deleteLater();
        if (request != m_request) {
            return;
        }
        const QDBusPendingReply<QString> reply = *w;
        if (reply.isError()) {
            failed(reply.error());
        } else {
            accept(reply.value());
        }
    });
}

void ThymeSettings::accept(const QString &json)
{
    const auto view = parse(json);
    if (view["v"_L1].toInt() != 1) {
        setState(Unavailable, i18n("Thyme's answer can't be read. Its service and this page may be from different versions."));
        return;
    }
    m_view = view;
    // What was changed here may be what the file says by now.
    const auto edits = m_settings;
    for (auto it = edits.begin(); it != edits.end(); ++it) {
        put(m_settings, it.key(), it.value(), view["settings"_L1][it.key()]);
    }
    // An account that is gone can't be changed any more.
    const auto accounts = m_accounts.keys();
    for (const auto &id : accounts) {
        if (byId(view["accounts"_L1].toArray(), id).isEmpty()) {
            m_accounts.remove(id);
        }
    }
    const auto problem = view["problem"_L1].toString();
    setState(Ready, problem.isEmpty() ? QString() : i18n("The config file has a mistake, so nothing can be saved here until it is fixed: %1", problem));
    edited();
}

void ThymeSettings::setState(State state, const QString &message)
{
    m_state = state;
    m_message = message;
    Q_EMIT stateChanged();
}

void ThymeSettings::failed(const QDBusError &error)
{
    // With settings on show, an error is a message above them.
    const State state = m_view.isEmpty() ? Unavailable : Ready;
    const auto name = error.name();
    switch (error.type()) {
    case QDBusError::ServiceUnknown:
    case QDBusError::NoServer:
    case QDBusError::Disconnected:
        m_view = {};
        setState(NotRunning, i18n("Thyme's background service isn't running."));
        edited();
        return;
    case QDBusError::UnknownInterface:
    case QDBusError::UnknownMethod:
    case QDBusError::UnknownObject:
        setState(state, i18n("Thyme's background service is an older version without settings. Update it, or restart it if you just did."));
        return;
    case QDBusError::NoReply:
    case QDBusError::Timeout:
        setState(state, i18n("Thyme's background service doesn't answer."));
        return;
    default:
        break;
    }
    if (name == ERRORS + "ScreenLocked"_L1) {
        setState(state, i18n("The settings are closed while the screen is locked."));
        m_retry.start();
    } else if (name == ERRORS + "NotSaved"_L1) {
        setState(state, i18n("The settings could not be saved: %1", error.message()));
    } else if (name == ERRORS + "InvalidValue"_L1) {
        setState(state, i18n("Nothing was saved, because one setting is not possible: %1", error.message()));
    } else {
        setState(state, i18n("Something went wrong: %1", error.message()));
    }
}

void ThymeSettings::save()
{
    // Not the base class: it would say "saved" whatever happens.
    QJsonObject changes;
    if (!m_settings.isEmpty()) {
        changes.insert("settings"_L1, m_settings);
    }
    if (!m_accounts.isEmpty()) {
        changes.insert("accounts"_L1, m_accounts);
    }
    if (changes.isEmpty()) {
        return;
    }
    const auto json = QString::fromUtf8(QJsonDocument(changes).toJson(QJsonDocument::Compact));
    // Waits for the answer: after OK the window, and this process, may go away.
    const QDBusReply<QString> reply =
        QDBusConnection::sessionBus().call(call(SETTINGS, "Apply", {m_view["revision"_L1].toString(), json}), QDBus::Block, APPLY_TIMEOUT_MS);
    if (reply.isValid()) {
        // A calendar's saved state is what was just sent.
        m_calendars = calendars();
        m_settings = {};
        m_accounts = {};
        ++m_request;
        accept(reply.value());
        Q_EMIT calendarsChanged();
        return;
    }
    // The shell clears `needsSave` when this returns, whatever happened. Set it
    // again after that, or its Apply button would stay off.
    QTimer::singleShot(0, this, &ThymeSettings::edited);
    const auto name = reply.error().name();
    if (name == ERRORS + "Conflict"_L1 || name == ERRORS + "ConfigInvalid"_L1) {
        // Show the file as it is now, with the user's changes still on top.
        const QDBusReply<QString> now = QDBusConnection::sessionBus().call(call(SETTINGS, "Get"), QDBus::Block, APPLY_TIMEOUT_MS);
        if (now.isValid()) {
            ++m_request;
            accept(now.value());
            if (!readOnly()) {
                setState(m_state,
                         needsSave()
                             ? i18n("The config file was changed by another program, so nothing was saved. This page now shows the new file with your changes still on top. Apply again to save them.")
                             : i18n("The config file was changed by another program and already has your changes. This page now shows the new file."));
            }
            return;
        }
    }
    failed(reply.error());
}

void ThymeSettings::defaults()
{
    KQuickConfigModule::defaults();
    const auto defaults = m_view["defaults"_L1].toObject();
    const auto saved = m_view["settings"_L1].toObject();
    for (auto it = defaults.begin(); it != defaults.end(); ++it) {
        QJsonValue value = it.value();
        if (it.key() == WORK_HOURS && saved[WORK_HOURS].isObject()) {
            // Off, and otherwise as the user set them up.
            auto hours = saved[WORK_HOURS].toObject();
            hours.insert("enabled"_L1, false);
            value = hours;
        }
        put(m_settings, it.key(), value, saved[it.key()]);
    }
    edited();
}

void ThymeSettings::loadCalendars(const QString &account)
{
    auto entry = m_calendars[account].toObject();
    entry.insert("loading"_L1, true);
    entry.insert("error"_L1, QString());
    m_calendars.insert(account, entry);
    Q_EMIT calendarsChanged();
    auto watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(call(SETTINGS, "Calendars", {account})), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, account](QDBusPendingCallWatcher *w) {
        w->deleteLater();
        const QDBusPendingReply<QString> reply = *w;
        auto entry = m_calendars[account].toObject();
        entry.insert("loading"_L1, false);
        if (reply.isError()) {
            entry.insert("error"_L1, i18n("The calendars can't be listed now: %1", reply.error().message()));
        } else {
            entry.insert("calendars"_L1, parse(reply.value())["calendars"_L1].toArray());
        }
        m_calendars.insert(account, entry);
        Q_EMIT calendarsChanged();
    });
}

void ThymeSettings::resetLearning()
{
    auto watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(call(AGENDA, "ResetLearning")), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher *w) {
        w->deleteLater();
        const QDBusPendingReply<bool> reply = *w;
        if (reply.isError()) {
            failed(reply.error());
            return;
        }
        Q_EMIT learningReset(reply.value());
        fetch(true);
    });
}

void ThymeSettings::copyText(const QString &text)
{
    QGuiApplication::clipboard()->setText(text);
}

#include "moc_thymesettings.cpp"
#include "thymesettings.moc"
