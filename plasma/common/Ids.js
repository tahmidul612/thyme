// Every Thyme identifier the QML front-ends use. Mirrors `thyme-model::ids`.
// The owner segment is the GitHub account that hosts the repo (tahmidul612).
.pragma library

var SERVICE = "io.github.tahmidul612.Thyme"
var PATH = "/io/github/tahmidul612/Thyme"
var IFACE_AGENDA = "io.github.tahmidul612.Thyme.Agenda1"
var IFACE_LOCK = "io.github.tahmidul612.Thyme.LockView1"
var IFACE_CONTROL = "io.github.tahmidul612.Thyme.Control1"

var PLASMOID_ID = "io.github.tahmidul612.thyme.clock"
var LOCK_ID = "io.github.tahmidul612.thyme.lock"

var CONTRACT_VERSION = 1
var START_COMMAND = "systemctl --user start thymed"
