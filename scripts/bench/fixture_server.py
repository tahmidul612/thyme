#!/usr/bin/env python3
"""Invented Todoist and ICS data on 127.0.0.1 for the resource bench.

usage: fixture_server.py [EVENTS] [TASKS]   (prints the port, then serves)
"""
import datetime as dt
import http.server
import json
import sys

events = int(sys.argv[1]) if len(sys.argv) > 1 else 2000
tasks = int(sys.argv[2]) if len(sys.argv) > 2 else 500
now = dt.datetime.now(dt.timezone.utc).replace(minute=0, second=0, microsecond=0)
TITLES = ["Planning call", "Fridge \U0001f9ca clean-out", "\u202eevil\u202c \u05e9\u05dc\u05d5\u05dd",
          "\u0645\u0648\u0639\u062f", "Long " + "title " * 60]


def ics():
    out = ["BEGIN:VCALENDAR", "VERSION:2.0"]
    for i in range(events):
        # Spread over the sync window (-7 to +9 days).
        s = now + dt.timedelta(minutes=-7 * 1440 + i * (16 * 1440 // max(events, 1)))
        e = s + dt.timedelta(minutes=30)
        out += ["BEGIN:VEVENT", f"UID:ev-{i}@example.invalid", f"DTSTART:{s:%Y%m%dT%H%M%SZ}",
                f"DTEND:{e:%Y%m%dT%H%M%SZ}", f"SUMMARY:{TITLES[i % len(TITLES)]} {i}",
                "DESCRIPTION:" + "notes " * 40, "END:VEVENT"]
    return ("\r\n".join(out + ["END:VCALENDAR", ""])).encode()


def items():
    out = []
    for i in range(tasks):
        due = None
        if i % 5:
            d = now + dt.timedelta(hours=(i * 7) % 240 - 48)
            due = {"date": f"{d:%Y-%m-%dT%H:00:00}" if i % 2 else f"{d:%Y-%m-%d}",
                   "string": "every day" if i % 7 == 0 else "x", "is_recurring": i % 7 == 0}
        out.append({"id": str(i), "content": f"{TITLES[(i + 1) % len(TITLES)]} task {i}", "project_id": "p",
                    "priority": i % 4 + 1, "due": due, "checked": False, "is_deleted": False})
    return out


ICS = ics()
FULL = json.dumps({"sync_token": "t", "full_sync": True, "projects": [{"id": "p", "name": "Home"}],
                   "items": items()}).encode()
PARTIAL = json.dumps({"sync_token": "t", "full_sync": False, "projects": [], "items": []}).encode()


class H(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def reply(self, body):
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.reply(ICS)

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        self.reply(FULL if b"sync_token=*" in body or b"sync_token=%2A" in body else PARTIAL)

    def log_message(self, *a):
        pass


s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
print(s.server_port, flush=True)
s.serve_forever()
