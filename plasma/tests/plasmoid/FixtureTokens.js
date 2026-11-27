// Test helpers: the token set main.qml would build, and fixture loading.
.pragma library

function tokens(face, numFamily) {
    const t = Object.assign({}, face)
    t.uiFamily = "Noto Sans"
    t.numFamily = numFamily || "Noto Sans"
    t.s = 1
    t.quick = 150
    t.standard = 280
    t.slow = 450
    t.exit = 450
    t.exitDelay = 500
    t.breathe = 4000
    t.pillEvery = 8000
    return t
}

// Synchronous read of a fixture next to the repo (needs QML_XHR_ALLOW_FILE_READ=1).
function load(url) {
    const xhr = new XMLHttpRequest()
    xhr.open("GET", url, false)
    xhr.send()
    return JSON.parse(xhr.responseText)
}

function fill(s, args) {
    let out = String(s)
    for (let i = 0; i < args.length; ++i)
        out = out.split("%" + (i + 1)).join(String(args[i]))
    return out
}
