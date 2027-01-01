import QtQuick

// Words for an account's kind and state.
QtObject {
    function kind(account: var): string {
        switch (account.kind) {
        case "todoist":
            return "Todoist";
        case "ics":
            return i18nc("a calendar known by its web address", "Calendar address");
        case "caldav":
            return i18nc("CalDAV is a kind of calendar server", "CalDAV server");
        }
        return account.kind ?? "";
    }

    function needsUser(account: var): bool {
        return !account.disabled && (account.state === "needs_signin" || account.state === "secrets_locked");
    }

    function state(account: var): string {
        if (account.disabled)
            return i18nc("state of an account", "Off");
        switch (account.state) {
        case "ok":
            return i18nc("state of an account", "Up to date");
        case "stale":
            return i18nc("state of an account", "Not synced lately");
        case "offline":
            return i18nc("state of an account", "Can't be reached");
        case "secrets_locked":
            return i18nc("state of an account", "Waiting for the keyring");
        case "needs_signin":
            return i18nc("state of an account", "Needs you to sign in again");
        }
        return i18nc("state of an account", "Not connected yet");
    }

    function describe(account: var): string {
        const parts = [kind(account), state(account)];
        if (account.lock_hidden)
            parts.push(i18n("Not on the lock screen"));
        return parts.join(" · ");
    }
}
