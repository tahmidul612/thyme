// Loads the built module offscreen, as System Settings does, against a daemon
// on the current (private) bus. See run.sh.
#include <KPluginMetaData>
#include <KQuickConfigModule>
#include <KQuickConfigModuleLoader>

#include <QApplication>
#include <QDBusConnection>
#include <QDBusMessage>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;

static QStringList s_warnings;
static QtMessageHandler s_previous;

static void note(QtMsgType type, const QMessageLogContext &context, const QString &text)
{
    // Only what our own QML causes.
    if (type != QtDebugMsg && type != QtInfoMsg && text.contains("kcm/kcm_thyme"_L1)) {
        s_warnings << text;
    }
    s_previous(type, context, text);
}

class KcmTest : public QObject
{
    Q_OBJECT

    std::unique_ptr<KQuickConfigModule> m_kcm;
    std::unique_ptr<QQuickWindow> m_window;

    QJsonObject values() const
    {
        return m_kcm->property("values").toJsonObject();
    }
    QJsonObject account(int i) const
    {
        return m_kcm->property("accounts").toJsonArray()[i].toObject();
    }
    void set(const char *key, const QJsonValue &value)
    {
        QVERIFY(QMetaObject::invokeMethod(m_kcm.get(), "set", Q_ARG(QString, QLatin1StringView(key)), Q_ARG(QJsonValue, value)));
    }
    /// Calls the mock's own interface.
    QString mock(const char *method, const QVariantList &arguments = {})
    {
        auto m = QDBusMessage::createMethodCall(u"io.github.tahmidul612.Thyme"_s, u"/io/github/tahmidul612/Thyme"_s,
                                                u"io.github.tahmidul612.Thyme.Mock1"_s, QLatin1StringView(method));
        m.setArguments(arguments);
        const auto reply = QDBusConnection::sessionBus().call(m);
        return reply.arguments().value(0).toString();
    }
    QJsonObject lastChanges()
    {
        return QJsonDocument::fromJson(mock("LastChanges").toUtf8()).object();
    }
    void show(QQuickItem *item)
    {
        item->setParentItem(m_window->contentItem());
        item->setSize(m_window->size());
        item->setVisible(true);
    }
    QQuickItem *find(const QString &type, const QString &text, QQuickItem *in = nullptr)
    {
        const auto children = (in ? in : m_window->contentItem())->childItems();
        for (auto child : children) {
            if (!child->isVisible()) {
                continue;
            }
            if (QLatin1StringView(child->metaObject()->className()).startsWith(type) && child->property("text").toString().remove(u'&') == text) {
                return child;
            }
            if (auto found = find(type, text, child)) {
                return found;
            }
        }
        return nullptr;
    }
    void click(QQuickItem *item)
    {
        QVERIFY(item);
        QTest::mouseClick(m_window.get(), Qt::LeftButton, {}, item->mapToScene({item->height() / 2, item->height() / 2}).toPoint());
    }
    /// KDE's shell takes every save for a success: it clears the flag that
    /// enables its Apply button when `save` returns.
    void saveLikeTheShell()
    {
        m_kcm->save();
        m_kcm->setNeedsSave(false);
    }
    void render(const QString &name)
    {
        const auto dir = qEnvironmentVariable("KCM_RENDERS");
        if (!dir.isEmpty()) {
            QTest::qWait(400); // animations of the style
            QVERIFY(m_window->grabWindow().save(dir + u'/' + name + u".png"_s));
        }
    }

private Q_SLOTS:
    void init()
    {
        s_warnings.clear();
        mock("Reset");
        const auto result = KQuickConfigModuleLoader::loadModule(KPluginMetaData(qEnvironmentVariable("KCM_PLUGIN")));
        QVERIFY2(result, qPrintable(result.errorString));
        m_kcm.reset(result.plugin);
        m_window = std::make_unique<QQuickWindow>();
        m_window->resize(900, 760);
        m_window->setColor(QApplication::palette().window().color());
        QVERIFY2(m_kcm->mainUi(), qPrintable(m_kcm->errorString()));
        connect(m_kcm.get(), &KQuickConfigModule::pagePushed, this, [this](QQuickItem *page) {
            m_kcm->mainUi()->setVisible(false);
            show(page);
        });
        show(m_kcm->mainUi());
        m_window->show();
        m_kcm->load();
    }

    void cleanup()
    {
        m_window.reset();
        m_kcm.reset();
        QCOMPARE(s_warnings, QStringList());
    }

    void showsEveryGroup()
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        QVERIFY(!m_kcm->needsSave());
        render(u"accounts"_s);
        const QStringList tabs{u"Lock Screen"_s, u"Notifications"_s, u"Ranking and Routine"_s};
        for (const auto &tab : tabs) {
            click(find(u"TabButton"_s, tab));
            QTest::qWait(50);
            render(tab.toLower().replace(u' ', u'-'));
        }
        QVERIFY(!m_kcm->needsSave());
    }

    void savesOnlyWhatChanged()
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        click(find(u"TabButton"_s, u"Lock Screen"_s));
        QTRY_VERIFY(find(u"CheckBox"_s, u"Show titles of events and tasks"_s));
        auto titles = find(u"CheckBox"_s, u"Show titles of events and tasks"_s);
        QVERIFY(titles->property("checked").toBool());
        click(titles);
        QVERIFY(m_kcm->needsSave());
        click(titles);
        QVERIFY2(!m_kcm->needsSave(), "back to the saved value");
        click(titles);
        // The renamed project, with one click. The old name stays for other projects.
        click(find(QString(), u"Add the New Name"_s));
        QCOMPARE(m_kcm->property("renamedProjects").toJsonArray().size(), 0);
        m_kcm->save();
        QVERIFY(!m_kcm->needsSave());
        const QJsonObject expected{{u"settings"_s,
                                    QJsonObject{{u"lock.titles"_s, false}, {u"lock.hidden_projects"_s, QJsonArray{u"Private"_s, u"Money"_s, u"Health"_s}}}}};
        QCOMPARE(lastChanges(), expected);
        QCOMPARE(values()[u"lock.titles"_s].toBool(true), false);
    }

    void keepsEditsWhenTheFileChanged()
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        set("review.day", u"sat"_s);
        mock("EditFile"); // turns nudges.drift on
        saveLikeTheShell();
        QTRY_VERIFY2(m_kcm->needsSave(), "the user can press Apply again");
        QVERIFY(m_kcm->property("message").toString().contains(u"changed by another program"_s));
        QCOMPARE(values()[u"nudges.drift"_s].toBool(), true);
        QCOMPARE(values()[u"review.day"_s].toString(), u"sat"_s);
        render(u"conflict"_s);
        m_kcm->save();
        QVERIFY(!m_kcm->needsSave());
        QCOMPARE(m_kcm->property("message").toString(), QString());
    }

    void asksForNothingWhenTheFileAlreadySaysIt()
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        set("nudges.drift", true);
        mock("EditFile"); // turns nudges.drift on
        m_kcm->save();
        QVERIFY(!m_kcm->needsSave());
        const auto message = m_kcm->property("message").toString();
        QVERIFY(message.contains(u"changed by another program"_s));
        QVERIFY2(!message.contains(u"Apply again"_s), "there is nothing to apply");
    }

    void aRefusedValueStaysOnThePage()
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        set("review.day", u"never"_s);
        saveLikeTheShell();
        QTRY_VERIFY2(m_kcm->needsSave(), "the user can press Apply again");
        QVERIFY(m_kcm->property("message").toString().contains(u"review.day: "_s));
        QVERIFY(m_kcm->property("ready").toBool());
    }

    void aBrokenFileCanOnlyBeRead()
    {
        mock("BreakFile");
        m_kcm->load();
        QTRY_VERIFY(m_kcm->property("readOnly").toBool());
        QVERIFY(m_kcm->property("message").toString().contains(u"line 4"_s));
        set("review.day", u"sat"_s);
        QVERIFY(!m_kcm->needsSave());
        render(u"broken-file"_s);
    }

    void restoresDefaultsButNotAccounts()
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        QVERIFY(!m_kcm->representsDefaults());
        m_kcm->defaults();
        QVERIFY(m_kcm->representsDefaults());
        const auto hours = values()[u"ranking.work_hours"_s].toObject();
        QCOMPARE(hours[u"enabled"_s].toBool(true), false);
        QCOMPARE(hours[u"projects"_s].toArray(), QJsonArray{u"Work"_s});
        m_kcm->save();
        QVERIFY(!lastChanges().contains(u"accounts"_s));
        QVERIFY(!m_kcm->needsSave());
    }

    void editsAnAccountAndItsCalendars()
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        m_kcm->push(u"AccountPage.qml"_s, {{u"accountId"_s, u"caldav-cloud"_s}});
        // As it was sent: no markup. (`find` drops the ampersand.)
        QTRY_VERIFY(find(QString(), u"<b>Team</b>  friends"_s));
        render(u"account-caldav"_s);
        const auto edit = [this](const char *key, const QJsonValue &value) {
            QMetaObject::invokeMethod(m_kcm.get(), "setCalendar", Q_ARG(QString, u"caldav-cloud"_s), Q_ARG(QString, u"team"_s),
                                      Q_ARG(QString, QLatin1StringView(key)), Q_ARG(QJsonValue, value));
        };
        edit("lock_hidden", false);
        edit("disabled", true);
        edit("disabled", false);
        click(find(u"CheckBox"_s, u"Sync this account"_s));
        m_kcm->save();
        const QJsonObject calendars{{u"team"_s, QJsonObject{{u"lock_hidden"_s, false}}}};
        const QJsonObject changes{{u"calendars"_s, calendars}, {u"disabled"_s, true}};
        QCOMPARE(lastChanges(), (QJsonObject{{u"accounts"_s, QJsonObject{{u"caldav-cloud"_s, changes}}}}));
        QVERIFY(!m_kcm->needsSave());
        QCOMPARE(account(2)[u"disabled"_s].toBool(), true);
    }

    void showsAnAccountWithoutCalendars()
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        m_kcm->push(u"AccountPage.qml"_s, {{u"accountId"_s, u"ics-family"_s}});
        QTRY_VERIFY(find(u"CheckBox"_s, u"Show on the lock screen"_s));
        render(u"account-ics"_s);
    }

    void aClearedNameGoesBackToTheSavedOne()
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        m_kcm->push(u"AccountPage.qml"_s, {{u"accountId"_s, u"ics-family"_s}});
        QTRY_VERIFY(find(u"TextField"_s, u"Family"_s));
        auto field = find(u"TextField"_s, u"Family"_s);
        click(field);
        QTRY_VERIFY(field->hasActiveFocus());
        QTest::keyClick(m_window.get(), Qt::Key_End);
        for (int i = 0; i < 6; ++i) {
            QTest::keyClick(m_window.get(), Qt::Key_Backspace);
        }
        QCOMPARE(field->property("text").toString(), QString());
        QTest::keyClick(m_window.get(), Qt::Key_Tab);
        QCOMPARE(field->property("text").toString(), u"Family"_s);
        QVERIFY(!m_kcm->needsSave());
    }

    void nightHoursOffAndOnAreAsBefore()
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        click(find(u"TabButton"_s, u"Lock Screen"_s));
        const auto night = u"Dim the screen to a clock at night"_s;
        QTRY_VERIFY(find(u"CheckBox"_s, night));
        click(find(u"CheckBox"_s, night));
        QVERIFY(m_kcm->needsSave());
        QVERIFY(values()[u"lock.night_start"_s].isNull());
        click(find(u"CheckBox"_s, night));
        QCOMPARE(values()[u"lock.night_start"_s].toString(), u"23:00"_s);
        QVERIFY(!m_kcm->needsSave());
    }

    void offersNamesOfOthersAsPlainText()
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        click(find(u"TabButton"_s, u"Lock Screen"_s));
        QTRY_VERIFY(find(u"ComboBox"_s, QString()));
        auto box = find(u"ComboBox"_s, QString());
        QMetaObject::invokeMethod(box->property("popup").value<QObject *>(), "open");
        // `find` drops the ampersand.
        QTRY_VERIFY(find(u"Label"_s, u"<b>Loud</b>  co"_s));
        render(u"pick-a-project"_s);
        QCOMPARE(find(u"Label"_s, u"<b>Loud</b>  co"_s)->property("textFormat").toInt(), int(Qt::PlainText));
    }

    void saysWhenWorkHoursMatchNothing()
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        click(find(u"TabButton"_s, u"Ranking and Routine"_s));
        QTRY_VERIFY(find(u"CheckBox"_s, u"Put work tasks first during work hours"_s));
        const auto text = u"Work hours change nothing until you add a project or a label."_s;
        auto hours = values()[u"ranking.work_hours"_s].toObject();
        const auto shows = [&](bool enabled, const QJsonArray &projects, const QJsonArray &labels) {
            hours[u"enabled"_s] = enabled;
            hours[u"projects"_s] = projects;
            hours[u"labels"_s] = labels;
            set("ranking.work_hours", hours);
            return find(QString(), text) != nullptr;
        };
        QVERIFY(shows(true, {}, {}));
        render(u"work-hours-unused"_s);
        QVERIFY(!shows(true, {u"Work"_s}, {}));
        QVERIFY(!shows(true, {}, {u"work"_s}));
        QVERIFY(!shows(false, {}, {}));
    }

    void explainsWhatForgettingMeans()
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        click(find(u"TabButton"_s, u"Ranking and Routine"_s));
        const auto button = u"Forget What Was Learned…"_s;
        QTRY_VERIFY(find(u"Button"_s, button));
        QTest::qWait(50); // the form's layout
        click(find(u"Button"_s, button));
        const auto warning = u"Thyme goes back to its plain rules and starts learning again. This happens at once and can't be undone."_s;
        QTRY_VERIFY(find(QString(), warning));
        QTest::qWait(400); // the dialog's animation
        render(u"forget"_s);
        const auto text = find(QString(), warning);
        const auto area = text->mapRectToScene(text->boundingRect());
        QVERIFY2(area.width() > 200 && area.height() >= text->implicitHeight(), "there is room to read it");
        const auto window = QRectF(QPointF(), m_window->size());
        QVERIFY(window.contains(area));
        QVERIFY2(qAbs(area.center().x() - window.center().x()) < 60, "in the middle of the page");
    }

    void listsTheCalendarsOfAnAccountThatIsTurnedOn()
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        const auto off = [this](bool disabled) {
            QMetaObject::invokeMethod(m_kcm.get(), "setAccount", Q_ARG(QString, u"caldav-cloud"_s), Q_ARG(QString, u"disabled"_s),
                                      Q_ARG(QJsonValue, disabled));
        };
        off(true);
        m_kcm->save();
        m_kcm->push(u"AccountPage.qml"_s, {{u"accountId"_s, u"caldav-cloud"_s}});
        const auto hint = u"Turn the account on and apply to see its calendars."_s;
        QTRY_VERIFY(find(u"Label"_s, hint));
        off(false);
        QVERIFY2(find(u"Label"_s, hint), "not applied yet");
        m_kcm->save();
        QTRY_VERIFY(find(u"Label"_s, u"Personal"_s));
    }

    void waitsForTheUnlock()
    {
        mock("Lock", {true});
        m_kcm->load();
        QTRY_VERIFY(m_kcm->property("message").toString().contains(u"locked"_s));
        mock("Lock", {false});
        QTRY_COMPARE_WITH_TIMEOUT(m_kcm->property("message").toString(), QString(), 8000);
        QVERIFY(m_kcm->property("ready").toBool());
    }

    /// run.sh runs this one against the real thymed instead of the mock.
    void worksWithTheRealDaemon()
    {
        const auto path = qEnvironmentVariable("KCM_REAL_CONFIG");
        if (path.isEmpty()) {
            QSKIP("no real daemon in this run");
        }
        const auto read = [&path] {
            QFile file(path);
            return file.open(QIODevice::ReadOnly) ? QString::fromUtf8(file.readAll()) : QString();
        };
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        QCOMPARE(account(0)[u"name"_s].toString(), u"Family"_s);
        const auto before = read();
        set("lock.titles", false);
        m_kcm->save();
        QVERIFY2(!m_kcm->needsSave(), qPrintable(m_kcm->property("message").toString()));
        QCOMPARE(read(), QString(before).replace(u"titles = true"_s, u"titles = false"_s));
        // Everything the page can send, in the daemon's own words.
        m_kcm->defaults();
        set("lock.night_start", u"22:30"_s);
        m_kcm->save();
        QVERIFY(m_kcm->property("message").toString().contains(u"lock.night_end"_s));
        set("lock.night_end", u"06:30"_s);
        m_kcm->save();
        QVERIFY2(!m_kcm->needsSave(), qPrintable(m_kcm->property("message").toString()));
        QVERIFY(read().contains(u"# mine"_s));
        QVERIFY(QFile::remove(path));
        QVERIFY(QFile(path).open(QIODevice::WriteOnly | QIODevice::NewOnly));
        set("review.day", u"sat"_s);
        m_kcm->save();
        QVERIFY(m_kcm->needsSave());
        QVERIFY(m_kcm->property("message").toString().contains(u"changed by another program"_s));
        QCOMPARE(read(), QString());
    }

    void saysWhenNothingIsRunning() // last: it stops the mock
    {
        QTRY_VERIFY(m_kcm->property("ready").toBool());
        mock("Quit");
        QTest::qWait(300);
        m_kcm->load();
        QTRY_VERIFY(!m_kcm->property("running").toBool());
        QVERIFY(!m_kcm->property("ready").toBool());
        render(u"not-running"_s);
    }
};

int main(int argc, char **argv)
{
    QApplication app(argc, argv);
    QApplication::setApplicationName(u"kcm_thyme_test"_s);
    s_previous = qInstallMessageHandler(note);
    KcmTest test;
    return QTest::qExec(&test, argc, argv);
}

#include "kcmtest.moc"
