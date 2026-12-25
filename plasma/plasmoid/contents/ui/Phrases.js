// Short time phrases shared by the views. Not a `.pragma library`: i18n() comes
// from the importing component's context.

function duration(min) {
    const m = Math.max(0, Math.round(min))
    if (m < 60)
        return i18n("%1 min", m)
    if (m < 48 * 60)
        return m % 60 === 0 || m >= 600 ? i18n("%1 h", Math.floor(m / 60)) : i18n("%1 h %2", Math.floor(m / 60), m % 60 < 10 ? "0" + m % 60 : m % 60)
    return i18np("%1 day", "%1 days", Math.floor(m / 1440))
}

// "in 18 min", "in 5 h 20", "now"; "" when unknown.
function until(min) {
    if (isNaN(min))
        return ""
    return min > 0 ? i18n("in %1", duration(min)) : i18n("now")
}

// "updated 42 min ago"; "" when the daemon has never synced.
function updated(min) {
    if (min === null || min === undefined)
        return ""
    return min < 1 ? i18n("updated just now") : i18n("updated %1 ago", duration(min))
}

// "Not answering · updated 3 min ago" for any sync object.
function syncLabel(sync) {
    if (!sync)
        return ""
    const names = {
        offline: i18n("Offline"), stale: i18n("Stale"), secrets_locked: i18n("Keyring locked"),
        needs_signin: i18n("Sign-in needed"), silent: i18n("Not answering")
    }
    const when = updated(sync.updated_min_ago)
    const parts = [names[sync.state] || "", when].filter(p => p !== "")
    const s = parts.join(" · ")
    return s.charAt(0).toUpperCase() + s.slice(1)
}
