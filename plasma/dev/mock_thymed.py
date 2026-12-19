#!/usr/bin/env python3
"""Development stand-in for `thymed`: serves the D-Bus contract v1 from fixtures.

Use it until `thymed --demo` lands. It is not the engine: it serves the
fixtures in `plasma/dev/fixtures/` with the clock patched to the real time.

    python3 -I plasma/dev/mock_thymed.py                     # day state
    python3 -I plasma/dev/mock_thymed.py --lock-state night  # night, off, morning
    python3 -I plasma/dev/mock_thymed.py --cycle 6           # rotate lock states every 6 s
    python3 -I plasma/dev/mock_thymed.py --no-titles         # titles: false snapshot
    python3 -I plasma/dev/mock_thymed.py --sync offline      # sync footer states

Complete and Snooze drop the task from the views and emit Changed.
"""

import argparse
import copy
import json
import os
import sys
import time

import dbus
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
STATES = ["day", "night", "off", "morning"]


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
        self.today = load("today.json")
        self.ahead = load("ahead.json")
        self.lock_state = args.lock_state
        self.lock_on = True
        self.calls = {}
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
            self.today["next"] = None
            self.today["drift_alerts"] = []

    def count(self, member):
        self.calls[member] = self.calls.get(member, 0) + 1
        if not self.args.quiet:
            log("call", member, self.calls[member])

    def bump(self):
        self.generation += 1
        self.Changed(dbus.UInt32(self.generation))
        self.LockChanged()

    def now(self):
        return time.strftime("%H:%M")

    # ── Agenda1 ──────────────────────────────────────────────
    @dbus.service.method(AGENDA, in_signature="", out_signature="s")
    def Today(self):
        self.count("Today")
        d = copy.deepcopy(self.today)
        d["generation"] = self.generation
        if not self.args.frozen:
            d["now"] = self.now()
        return json.dumps(d, ensure_ascii=False)

    @dbus.service.method(AGENDA, in_signature="u", out_signature="s")
    def Ahead(self, days):
        self.count("Ahead")
        d = copy.deepcopy(self.ahead)
        d["generation"] = self.generation
        d["days"] = d["days"][: max(1, min(7, int(days)))]
        return json.dumps(d, ensure_ascii=False)

    def _drop(self, task_id):
        before = len(self.today["ranked"])
        self.today["ranked"] = [t for t in self.today["ranked"] if t["task_id"] != task_id]
        for i, t in enumerate(self.today["ranked"]):
            t["rank"] = i + 1
        return len(self.today["ranked"]) < before

    @dbus.service.method(AGENDA, in_signature="s", out_signature="b")
    def Complete(self, task_id):
        self.count("Complete")
        ok = self._drop(str(task_id))
        GLib.timeout_add(300, lambda: (self.bump(), False)[1])
        return ok

    @dbus.service.method(AGENDA, in_signature="ss", out_signature="b")
    def Snooze(self, task_id, preset):
        self.count("Snooze")
        if str(preset) not in ("later_today", "tomorrow", "next_week"):
            raise dbus.exceptions.DBusException("bad preset", name=f"{SERVICE}.Error.InvalidArgs")
        ok = self._drop(str(task_id))
        GLib.timeout_add(300, lambda: (self.bump(), False)[1])
        return ok

    @dbus.service.method(AGENDA, in_signature="", out_signature="u")
    def CatchUp(self):
        self.count("CatchUp")
        r = self.today["routine"]
        moved = r.get("missed", 0)
        r["missed"] = 0
        r["items"] = [i for i in r["items"] if i["state"] != "missed"]
        self.today["drift_alerts"] = []
        GLib.timeout_add(300, lambda: (self.bump(), False)[1])
        return dbus.UInt32(moved)

    @dbus.service.method(AGENDA, in_signature="s", out_signature="b")
    def Join(self, event_id):
        self.count("Join")
        log("would open the meeting link for", event_id)
        return True

    @dbus.service.method(AGENDA, in_signature="", out_signature="")
    def Refresh(self):
        self.count("Refresh")
        self.today["sync"] = {"state": "ok", "updated_min_ago": 0, "message": None}
        GLib.timeout_add(500, lambda: (self.bump(), False)[1])

    @dbus.service.signal(AGENDA, signature="u")
    def Changed(self, generation):
        pass

    # ── LockView1 (read-only) ────────────────────────────────
    @dbus.service.method(LOCK, in_signature="", out_signature="s")
    def Snapshot(self):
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
        s = json.dumps(d, ensure_ascii=False)
        assert len(s.encode()) <= 16 * 1024
        return s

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
    p.add_argument("--drift", type=int, default=0, help="override layout.drift_every_s")
    p.add_argument("--swap", type=int, default=0, help="override layout.swap_every_s")
    p.add_argument("--fade", action="store_true", help="layout.move_style = fade")
    p.add_argument("--frozen", action="store_true", help="keep the fixture clock (13:42)")
    p.add_argument("--changed-every", type=int, default=0, help="emit Changed every N seconds")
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
