// Every Thyme identifier the QML front-ends use. Mirrors `thyme-model::ids`.
// `OWNER` is a literal placeholder until the GitHub owner is chosen; rename by script.
.pragma library

var SERVICE = "io.github.OWNER.Thyme"
var PATH = "/io/github/OWNER/Thyme"
var IFACE_AGENDA = "io.github.OWNER.Thyme.Agenda1"
var IFACE_LOCK = "io.github.OWNER.Thyme.LockView1"
var IFACE_CONTROL = "io.github.OWNER.Thyme.Control1"

var PLASMOID_ID = "io.github.OWNER.thyme.clock"
var LOCK_ID = "io.github.OWNER.thyme.lock"

var CONTRACT_VERSION = 1
var START_COMMAND = "systemctl --user start thymed"
