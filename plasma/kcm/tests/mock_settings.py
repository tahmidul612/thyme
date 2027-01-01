#!/usr/bin/env python3
"""Stand-in for thymed's Settings1 (docs/api/dbus.md) with invented data.

It keeps the "file" in memory and checks almost nothing; the daemon's own tests
cover that. `…Thyme.Mock1` lets the test play the user's editor.
"""

import copy
import json

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

SERVICE = "io.github.tahmidul612.Thyme"
PATH = "/io/github/tahmidul612/Thyme"
SETTINGS = f"{SERVICE}.Settings1"
AGENDA = f"{SERVICE}.Agenda1"
MOCK = f"{SERVICE}.Mock1"

DEFAULTS = {
    "general.show_others_tasks": False,
    "lock.titles": True, "lock.hidden_projects": [], "lock.night_start": None, "lock.night_end": None,
    "nudges.briefing": False, "nudges.briefing_from": "05:00", "nudges.briefing_until": "12:00", "nudges.drift": False,
    "nudges.heads_up": False, "nudges.heads_up_min": 10, "nudges.summary": False, "nudges.summary_at": "21:00",
    "nudges.dnd": False, "ranking.learn": True, "ranking.work_hours": None,
    "routine.todoist_recurring_with_time": True, "routine.projects": [], "routine.labels": [], "routine.grace_min": 15,
    "review.day": "sun",
}
VIEW = {
    "v": 1, "problem": None, "defaults": DEFAULTS,
    "settings": {
        **DEFAULTS, "lock.hidden_projects": ["Private", "Money"], "lock.night_start": "23:00", "lock.night_end": "06:45",
        "nudges.briefing": True, "nudges.heads_up": True, "routine.labels": ["routine"],
        "ranking.work_hours": {"enabled": True, "days": ["mon", "tue", "wed", "thu"], "start": "09:00", "end": "17:30",
                               "projects": ["Work"], "labels": []},
    },
    "accounts": [
        {"id": "todoist", "kind": "todoist", "name": "Todoist", "calendar_color": None, "lock_hidden": False,
         "disabled": False, "state": "ok"},
        {"id": "ics-family", "kind": "ics", "name": "Family", "calendar_color": "#87b188", "lock_hidden": True,
         "disabled": False, "state": "needs_signin"},
        {"id": "caldav-cloud", "kind": "caldav", "name": "Cloud", "calendar_color": "#5f8fc0", "lock_hidden": False,
         "disabled": False, "state": "ok"},
    ],
    "projects": ["<b>Loud</b> & co", "Garden", "Health", "Money", "Work"], "labels": ["errand", "routine"],
    "renamed_hidden_projects": [{"hidden_as": "Private", "name": "Health"}],
    "learning": {"enabled": True, "active": False, "events": 12},
}
CALENDARS = [
    {"id": "personal", "name": "Personal", "calendar_color": "#5f8fc0", "own": True, "lock_hidden": False, "disabled": False},
    {"id": "team", "name": "<b>Team</b> & friends", "calendar_color": "#ea8b60", "own": False, "lock_hidden": True,
     "disabled": False},
    {"id": "birthdays", "name": "Birthdays", "calendar_color": None, "own": True, "lock_hidden": False, "disabled": True},
]


def error(name, text):
    return dbus.exceptions.DBusException(text, name=f"{SERVICE}.Error.{name}")


class Mock(dbus.service.Object):
    def __init__(self, bus):
        super().__init__(bus, PATH)
        self.reset()

    def reset(self):
        self.view = copy.deepcopy(VIEW)
        self.revision = 1
        self.last = {}
        self.locked = False

    def answer(self):
        return json.dumps({**self.view, "revision": str(self.revision)})

    def check(self):
        if self.locked:
            raise error("ScreenLocked", "the screen is locked")

    @dbus.service.method(SETTINGS, in_signature="", out_signature="s")
    def Get(self):
        self.check()
        return self.answer()

    @dbus.service.method(SETTINGS, in_signature="ss", out_signature="s")
    def Apply(self, revision, changes):
        self.check()
        if str(revision) != str(self.revision):
            raise error("Conflict", "the config file was changed by another program")
        changes = json.loads(changes)
        if changes.get("settings", {}).get("review.day") == "never":
            raise error("InvalidValue", "review.day: expected mon, tue, wed, thu, fri, sat or sun")
        self.last = changes
        for key, value in changes.get("settings", {}).items():
            self.view["settings"][key] = DEFAULTS[key] if value is None else value
        for account in self.view["accounts"]:
            edits = dict(changes.get("accounts", {}).get(account["id"], {}))
            edits.pop("calendars", None)
            account.update(edits)
        self.revision += 1
        return self.answer()

    @dbus.service.method(SETTINGS, in_signature="s", out_signature="s")
    def Calendars(self, account):
        self.check()
        if account != "caldav-cloud":
            raise error("Unavailable", "not a CalDAV account")
        return json.dumps({"v": 1, "calendars": CALENDARS})

    @dbus.service.method(AGENDA, in_signature="", out_signature="b")
    def ResetLearning(self):
        self.view["learning"]["events"] = 0
        return True

    @dbus.service.method(MOCK, in_signature="", out_signature="")
    def Reset(self):
        self.reset()

    @dbus.service.method(MOCK, in_signature="", out_signature="s")
    def LastChanges(self):
        return json.dumps(self.last)

    @dbus.service.method(MOCK, in_signature="", out_signature="")
    def EditFile(self):
        self.view["settings"]["nudges.drift"] = True
        self.revision += 1

    @dbus.service.method(MOCK, in_signature="", out_signature="")
    def BreakFile(self):
        self.view["problem"] = "line 4: unknown field `headings`"
        self.revision += 1

    @dbus.service.method(MOCK, in_signature="b", out_signature="")
    def Lock(self, locked):
        self.locked = bool(locked)

    @dbus.service.method(MOCK, in_signature="", out_signature="")
    def Quit(self):
        GLib.timeout_add(50, loop.quit)


dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
loop = GLib.MainLoop()
connection = dbus.SessionBus()
name = dbus.service.BusName(SERVICE, connection, do_not_queue=True)
mock = Mock(connection)
print("ready", flush=True)
loop.run()
