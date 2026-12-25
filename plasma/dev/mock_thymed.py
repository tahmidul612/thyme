#!/usr/bin/env python3
"""Development stand-in for `thymed`: serves the D-Bus contract v1 from fixtures.

Use it until `thymed --demo` lands. It is not the engine: it serves the
fixtures in `plasma/dev/fixtures/` with the clock patched to the real time.

    python3 -I plasma/dev/mock_thymed.py                     # day state
    python3 -I plasma/dev/mock_thymed.py --lock-state night  # night, off, morning
    python3 -I plasma/dev/mock_thymed.py --cycle 6           # rotate lock states every 6 s
    python3 -I plasma/dev/mock_thymed.py --no-titles         # titles: false snapshot
    python3 -I plasma/dev/mock_thymed.py --sync offline      # sync footer states

    python3 -I plasma/dev/mock_thymed.py --fault truncated   # misbehave (see FAULTS)

Complete and Snooze drop the task from the views and emit Changed. The tests
switch faults while it runs, through the mock-only interface `…Thyme.Mock1`.
"""

import argparse
import copy
import json
import os
import sys
import time

import dbus
import dbus.bus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

OWNER = "tahmidul612"
SERVICE = f"io.github.{OWNER}.Thyme"
PATH = f"/io/github/{OWNER}/Thyme"
AGENDA = f"{SERVICE}.Agenda1"
LOCK = f"{SERVICE}.LockView1"
CONTROL = f"{SERVICE}.Control1"

HERE = os.path.dirname(os.path.abspath(__file__))
FIX = os.path.join(HERE, "fixtures")
MOCK = f"{SERVICE}.Mock1"
STATES = ["day", "night", "off", "morning"]

# What a view call answers under each fault. Actions answer an error under
# "error", False (or 0) under "refuse", and nothing under "hang"; "partial" makes
# MoveOverdue leave two tasks behind.
FAULTS = ["none", "hang", "late", "error", "refuse", "malformed", "truncated", "empty", "wrongtypes", "null", "partial"]
REVIEW = {
    "range_label": "Mon 23 – Sun 29", "done": 24, "missed": 5, "logged_days": 4, "incomplete": True,
    "note": "Next week is heaviest on Tuesday (2 events · 6 h 24).", "unscheduled": 31,
    "next_week": {"range_label": "Mon 30 – Sun 6", "load_pct": 45,
                  "heaviest": {"date": "2026-12-01", "label": "Tuesday", "load_pct": 80, "load_label": "2 events · 6 h 24"}},
}
WRONG_TYPES = {
    "v": 1, "generation": "x", "now": 5, "now_epoch": "soon", "utc_offset_min": [], "date": "2026-11-27",
    "state": "day", "titles": True, "sync": "ok", "all_day": {"title": 1}, "next": [], "free_until": {}, "timeline": [None, 3, {"start": 9}, {"id": "ok", "kind": "event", "title": "Survivor", "start": "15:00", "end": None, "color": "javascript:1"}],
    "routine": {"done": "3", "total": None, "missed": -2, "items": [None, "x", {"title": None, "time": 8}]},
    "ranked": [None, "x", {"title": "No id"}, {"task_id": "t1", "title": 42, "overdue": "yes", "recurring": "no"}],
    "folded": "many", "overdue": "lots", "overdue_movable": [], "review": "x", "drift_alerts": 7, "drift_alert": {}, "month": {"busy": "all"}, "days": [None, {"items": "none", "load_pct": "x"}], "week": "x", "someday_pick": "x",
    "ahead": {"days": [None, 4, {"items": [None, {"title": None}]}]}, "night": 3, "morning": {"lines": "x", "top3": [None, 1]}, "layout": {"drift_every_s": "x"},
}


def load(name):
    with open(os.path.join(FIX, name), encoding="utf-8") as f:
        return json.load(f)


def log(*a):
    print("mock_thymed:", *a, file=sys.stderr, flush=True)


class Mock(dbus.service.Object):
    def __init__(self, bus, args):
        super().__init__(bus, PATH)
        self.args = args
        self.generation = 42
        self.today = self._fresh_day()
        self.ahead = load("ahead.json")
        if args.old_daemon:
            del self.ahead["review"]
        self.lock_state = args.lock_state
        self.lock_on = True
        self.calls = {}
        self.fault = args.fault
        self.move_seconds = args.move_seconds
        if args.review and not args.old_daemon:
            self.ahead["review"] = dict(REVIEW, triage=self.today["overdue"], overdue_movable=self.today["overdue_movable"])
        if args.sync != "ok":
            self.today["sync"] = {
                "state": args.sync,
                "updated_min_ago": 47,
                "message": {
                    "stale": "Last synced 47 min ago",
                    "offline": "Offline · showing the cached day",
                    "secrets_locked": "Unlock the keyring to sync",
                    "needs_signin": "Google needs you to sign in again",
                }.get(args.sync),
            }
        if args.empty:
            self.today["timeline"] = []
            self.today["ranked"] = []
            self.today["overdue"] = self.today["overdue_movable"] = 0
            self.today["next"] = None
            self.today["drift_alerts"] = []

    def _fresh_day(self):
        """The fixture day, as --overdue and --old-daemon shape it."""
        d = load("today.json")
        if self.args.overdue:
            d["overdue"], d["overdue_movable"] = 7, 5
        if self.args.old_daemon:
            del d["overdue"], d["overdue_movable"]
            for t in d["ranked"]:
                del t["recurring"]
        return d

    def count(self, member):
        self.calls[member] = self.calls.get(member, 0) + 1
        if not self.args.quiet:
            log("call", member, self.calls[member])

    def answer(self, payload, ok, err):
        """Reply to a view call with `payload`, or as the current fault says."""
        text = json.dumps(payload, ensure_ascii=False)
        f = self.fault
        if f == "hang":
            return
        if f == "error":
            err(dbus.exceptions.DBusException("mock failure", name=f"{SERVICE}.Error.Failed"))
        elif f == "late":
            GLib.timeout_add(1500, lambda: (ok(text), False)[1])
        else:
            ok({"malformed": "{oops", "truncated": text[: len(text) // 2], "empty": "", "null": "null",
                "wrongtypes": json.dumps(WRONG_TYPES)}.get(f, text))

    def act(self, run, refused, ok, err):
        """Run an action, or fail it as the current fault says."""
        if self.fault == "hang":
            return
        if self.fault == "error":
            err(dbus.exceptions.DBusException("mock failure", name=f"{SERVICE}.Error.Failed"))
        elif self.fault == "refuse":
            GLib.timeout_add(1200, lambda: (ok(refused), False)[1])  # slower than the row's exit
        else:
            ok(run())

    def bump(self):
        self.generation += 1
        self.Changed(dbus.UInt32(self.generation))
        self.LockChanged()

    def now(self):
        return time.strftime("%H:%M")

    # ── Agenda1 ──────────────────────────────────────────────
    @dbus.service.method(AGENDA, in_signature="", out_signature="s", async_callbacks=("ok", "err"))
    def Today(self, ok, err):
        self.count("Today")
        d = copy.deepcopy(self.today)
        d["generation"] = self.generation
        if not self.args.frozen:
            d["now"] = self.now()
        self.answer(d, ok, err)

    @dbus.service.method(AGENDA, in_signature="u", out_signature="s", async_callbacks=("ok", "err"))
    def Ahead(self, days, ok, err):
        self.count("Ahead")
        d = copy.deepcopy(self.ahead)
        d["generation"] = self.generation
        d["days"] = d["days"][: max(1, min(7, int(days)))]
        self.answer(d, ok, err)

    def _drop(self, task_id):
        before = len(self.today["ranked"])
        gone = [t for t in self.today["ranked"] if t["task_id"] == task_id]
        if "overdue" in self.today:
            self.today["overdue"] -= sum(1 for t in gone if t["overdue"])
            self.today["overdue_movable"] -= sum(1 for t in gone if t["overdue"] and not t["recurring"])
        self.today["ranked"] = [t for t in self.today["ranked"] if t["task_id"] != task_id]
        for i, t in enumerate(self.today["ranked"]):
            t["rank"] = i + 1
        return len(self.today["ranked"]) < before

    @dbus.service.method(AGENDA, in_signature="s", out_signature="b", async_callbacks=("ok", "err"))
    def Complete(self, task_id, ok, err):
        self.count("Complete")
        self.act(lambda: self._drop_and_tell(task_id), False, ok, err)

    def _drop_and_tell(self, task_id):
        dropped = self._drop(str(task_id))
        GLib.timeout_add(300, lambda: (self.bump(), False)[1])
        return dropped

    @dbus.service.method(AGENDA, in_signature="ss", out_signature="b", async_callbacks=("ok", "err"))
    def Snooze(self, task_id, preset, ok, err):
        self.count("Snooze")
        if str(preset) not in ("later_today", "tomorrow", "next_week"):
            err(dbus.exceptions.DBusException("bad preset", name=f"{SERVICE}.Error.InvalidArgs"))
            return
        if any(t["task_id"] == str(task_id) and t.get("recurring") for t in self.today["ranked"]):
            ok(False)  # like the daemon: repeating tasks keep their dates
            return
        self.act(lambda: self._drop_and_tell(task_id), False, ok, err)

    @dbus.service.method(AGENDA, in_signature="", out_signature="u", async_callbacks=("ok", "err"))
    def CatchUp(self, ok, err):
        self.count("CatchUp")
        self.act(self._catch_up, dbus.UInt32(0), ok, err)

    def _catch_up(self):
        r = self.today["routine"]
        moved = r.get("missed", 0)
        r["missed"] = 0
        r["items"] = [i for i in r["items"] if i["state"] != "missed"]
        self.today["drift_alerts"] = []
        GLib.timeout_add(300, lambda: (self.bump(), False)[1])
        return dbus.UInt32(moved)

    @dbus.service.method(AGENDA, in_signature="", out_signature="u", async_callbacks=("ok", "err"))
    def MoveOverdue(self, ok, err):
        self.count("MoveOverdue")
        if self.move_seconds:
            self._move_slowly(ok)
        else:
            self.act(self._move_overdue, dbus.UInt32(0), ok, err)

    def _move_some(self, n):
        self.today["overdue"] -= n
        self.today["overdue_movable"] -= n
        if self.today["overdue_movable"] == 0:
            for t in self.today["ranked"]:
                if t["overdue"] and not t["recurring"]:
                    t["overdue"], t["meta"] = False, "Today"

    def _move_overdue(self):
        n = max(0, self.today["overdue_movable"] - (2 if self.fault == "partial" else 0))
        self._move_some(n)
        GLib.timeout_add(300, lambda: (self.bump(), False)[1])
        return dbus.UInt32(n)

    def _move_slowly(self, ok):
        """One task at a time over `move_seconds`, and the reply at the end."""
        total = self.today["overdue_movable"]

        def step():
            self._move_some(1)
            if self.today["overdue_movable"] > 0:
                return True
            self.bump()
            ok(dbus.UInt32(total))
            return False

        GLib.timeout_add(int(self.move_seconds * 1000 / max(1, total)), step)

    @dbus.service.method(AGENDA, in_signature="s", out_signature="b", async_callbacks=("ok", "err"))
    def Join(self, event_id, ok, err):
        self.count("Join")
        log("would open the meeting link for", event_id)
        self.act(lambda: True, False, ok, err)

    @dbus.service.method(AGENDA, in_signature="", out_signature="")
    def Refresh(self):
        self.count("Refresh")
        self.today["sync"] = {"state": "ok", "updated_min_ago": 0, "message": None}
        GLib.timeout_add(500, lambda: (self.bump(), False)[1])

    @dbus.service.signal(AGENDA, signature="u")
    def Changed(self, generation):
        pass

    # ── LockView1 (read-only) ────────────────────────────────
    @dbus.service.method(LOCK, in_signature="", out_signature="s", async_callbacks=("ok", "err"))
    def Snapshot(self, ok, err):
        self.count("Snapshot")
        name = "lock-notitles.json" if self.args.no_titles else "lock-day.json"
        d = load(name)
        st = self.lock_state if self.lock_on else "off"
        if st != "day" and not self.args.no_titles:
            d = load(f"lock-{st}.json")
        d["state"] = st
        d["generation"] = self.generation
        if not self.args.frozen:
            d["now"] = self.now()
        if self.args.drift:
            d["layout"]["drift_every_s"] = self.args.drift
        if self.args.swap:
            d["layout"]["swap_every_s"] = self.args.swap
        if self.args.fade:
            d["layout"]["move_style"] = "fade"
        d["stale"] = self.args.sync != "ok"
        assert len(json.dumps(d, ensure_ascii=False).encode()) <= 16 * 1024
        self.answer(d, ok, err)

    # dbus-python keys signals by Python name, and Agenda1 already has
    # `Changed`, so LockView1.Changed() is sent by hand (see add_lock_signal).
    def LockChanged(self):
        self._lock_changed_signal()

    # ── Control1 ─────────────────────────────────────────────
    @dbus.service.method(CONTROL, in_signature="s", out_signature="")
    def SetLockscreen(self, state):
        self.count("SetLockscreen")
        self.lock_on = str(state) == "on"
        self.bump()

    @dbus.service.method(CONTROL, in_signature="ss", out_signature="")
    def SetLockscreenAt(self, state, at):
        self.count("SetLockscreenAt")
        log("one-shot", state, "at", at)

    @dbus.service.method(CONTROL, in_signature="", out_signature="s")
    def Status(self):
        self.count("Status")
        return json.dumps({"v": 1, "lock_state": self.lock_state, "pending": [],
                           "sync": self.today["sync"], "accounts": []})

    # ── Mock1 (tests only; the daemon has nothing like it) ───
    @dbus.service.method(MOCK, in_signature="s", out_signature="")
    def Fault(self, name):
        if str(name) not in FAULTS:
            raise dbus.exceptions.DBusException("no such fault", name=f"{SERVICE}.Error.InvalidArgs")
        self.fault = str(name)

    @dbus.service.method(MOCK, in_signature="u", out_signature="")
    def Restart(self, away_ms):
        """Leave the bus name for a while, as a stopped and restarted daemon does."""
        bus = self.connection

        def leave():
            bus.release_name(SERVICE)
            GLib.timeout_add(int(away_ms), back)
            return False

        def back():
            self.generation = 1
            self.today = self._fresh_day()
            self.fault = "none"
            bus.request_name(SERVICE, dbus.bus.NAME_FLAG_DO_NOT_QUEUE)
            return False

        GLib.timeout_add(50, leave)

    def cycle(self):
        i = (STATES.index(self.lock_state) + 1) % len(STATES)
        self.lock_state = STATES[i]
        log("lock state ->", self.lock_state)
        self.bump()
        return True


def add_lock_signal(obj, bus):
    """Emit LockView1.Changed() by hand (dbus-python keys signals by Python name)."""

    def emit():
        msg = dbus.lowlevel.SignalMessage(PATH, LOCK, "Changed")
        bus.send_message(msg)

    obj._lock_changed_signal = emit


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--lock-state", choices=STATES, default="day")
    p.add_argument("--cycle", type=int, default=0, help="rotate lock states every N seconds")
    p.add_argument("--no-titles", action="store_true")
    p.add_argument("--sync", choices=["ok", "stale", "offline", "secrets_locked", "needs_signin"], default="ok")
    p.add_argument("--empty", action="store_true", help="an empty day")
    p.add_argument("--overdue", action="store_true", help="7 overdue tasks, 5 of them movable")
    p.add_argument("--review", action="store_true", help="the weekly review, with 4 of 7 days logged")
    p.add_argument("--move-seconds", type=float, default=0, help="how long MoveOverdue takes")
    p.add_argument("--old-daemon", action="store_true", help="leave out the fields added in v0.2")
    p.add_argument("--drift", type=int, default=0, help="override layout.drift_every_s")
    p.add_argument("--swap", type=int, default=0, help="override layout.swap_every_s")
    p.add_argument("--fade", action="store_true", help="layout.move_style = fade")
    p.add_argument("--frozen", action="store_true", help="keep the fixture clock (13:42)")
    p.add_argument("--changed-every", type=int, default=0, help="emit Changed every N seconds")
    p.add_argument("--fault", choices=FAULTS, default="none", help="misbehave from the start")
    p.add_argument("--quiet", action="store_true")
    args = p.parse_args()

    dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
    bus = dbus.SessionBus()
    name = dbus.service.BusName(SERVICE, bus, do_not_queue=True)  # noqa: F841 (keeps the name)
    obj = Mock(bus, args)
    add_lock_signal(obj, bus)
    log("serving", SERVICE, "at", PATH)
    if args.cycle:
        GLib.timeout_add_seconds(args.cycle, obj.cycle)
    if args.changed_every:
        GLib.timeout_add_seconds(args.changed_every, lambda: (obj.bump(), True)[1])
    GLib.MainLoop().run()


if __name__ == "__main__":
    main()
