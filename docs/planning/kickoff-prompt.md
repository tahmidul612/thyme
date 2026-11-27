# Planning kickoff prompt

> History: written when the project used the working title `plasma-agenda`, then `tideglass`; it is now **Thyme**.

Start a fresh Claude Code session in the repo root, then paste everything below the line, or run `claude "$(sed '1,/^---$/d' docs/planning/kickoff-prompt.md)"`.

---

You are leading the planning phase for this repository. Work in Plan Mode. The phase ends with the project renamed, UI mockups approved, and an approved written plan. Write no product code yet; throwaway spikes on a `chore/spike-…` branch are fine when a question can only be settled by running something. Use subagents for the independent research checks in Phase 1 to keep the main context clean.

## What we are building

A calm, animated **clock + agenda** for KDE Plasma 6 that shows the user's Todoist tasks and calendar events (Google first). It is a personal dashboard for "what's my day", not a burn-in tool. It appears in three surfaces:

1. **Panel.** Replaces the stock Digital Clock (time and date in the centre of a top panel).
2. **Desktop.** A widget placed on top of the wallpaper; it does not replace the wallpaper.
3. **Lock screen / screensaver.** A display-only view. It stays put, then *moves to a new position* at a set interval (a short transition, not continuous drift), so static pixels do not burn into LCD or OLED panels.

Fixed requirements:

- The always-on core is Rust, built to run 24/7 with flat memory use and no leaks.
- The project will be published, so it is modular, documented and easy to maintain.
- Users connect their own Todoist and Google accounts through those services' official auth (OAuth, or tokens where that is simpler).
- The UI is fun, elegant and modern: minimal but not bland, with purposeful animation.
- The lock-screen surface can never be used to bypass the lock.

Environment: KDE Plasma 6.8.3 on Wayland, Qt 6.12, Rust 1.97, Arch-based (CachyOS).

## Read first

- @AGENTS.md: conventions and the user-stated security invariants (binding).
- @docs/research/kde-integration.md and @docs/research/accounts-and-apis.md: prior research, with sources.

Proposed invariants: confirm each in Phase 1 or Phase 2, then write the adopted ones into `AGENTS.md`:

- Every lock-screen failure degrades to blank or stale content and never exits or crashes the greeter. Reported: greeter exit code 0 unlocks.
- The lock screen makes no network calls and reads only a sanitized, read-only snapshot.
- The lock screen hides task and event titles by default, and showing them is an opt-in.
- Tokens and ICS URLs live in the Secret Service keyring, with a defined fallback when none is running.
- A rotated refresh token is persisted atomically before it is used (Todoist revokes everything on a late replay).

## Phase 1: Verify the research

The research notes are leads, not facts. Before you plan on top of them, confirm these against primary sources (KDE source on invent.kde.org, the files on this machine, official API docs), and record each verdict with its source in the research file:

- What third-party code `kscreenlocker_greet` loads (the wallpaper-plugin route), what happens on greeter crash, failure to start, and exit code 0, and whether a wallpaper plugin can draw the user's own background image plus our overlay.
- Whether Todoist accepts an `http://127.0.0.1` loopback redirect for a public client (DCR or Client ID Metadata Document) in production.
- Google's current verification rules, the 7-day Testing expiry and the 100-user cap for the chosen scopes.

Done when every item has a confirmed or refuted verdict with a link or file path.

## Phase 2: Interview the user

Interview the user extensively with `AskUserQuestion`: several rounds of up to 4 questions, each option carrying a short description, with your recommended option first. Bring ideas the user has not thought of: each round should propose at least one feature or design option they did not mention. Ask about what they want to *see and do*, then dig into specifics. Cover at least:

- **Content per surface:** which tasks (today, overdue, priority, labels, projects, filters), which calendars, "now / next" focus, countdowns, all-day events, empty states, and extras such as weather or a day-progress ring.
- **Interaction:** panel and desktop only (the lock screen is display-only). Options: complete or snooze a task, open in app, join a meeting link, quick-add, click-through to a full agenda popup.
- **Lock screen:** privacy level (counts and times only by default; titles opt-in?), the move interval and placement pattern, dimming over time, multi-monitor behaviour, interplay with the stock lock clock and password prompt. The likely route is a lock-screen *wallpaper plugin*, which takes over the lock-screen wallpaper slot. Ask how the user's background image should be chosen and drawn under the overlay.
- **Look and motion:** clock style, typography, following the Plasma colour scheme and accent vs its own theme, light/dark handling, animation personality, reduced-motion support.
- **Accounts:** Todoist OAuth vs personal token. Google: a verified shared client ID vs bring-your-own, and ICS / CalDAV as no-OAuth options. Multiple accounts, offline behaviour, sync interval.
- **Distribution:** AUR, KDE Store, a settings UI (plasmoid config vs a small app), i18n, licence.

Keep a running decision log in `docs/planning/interview.md` (question, answer, rationale). Done when every bullet above has a recorded answer, and the user confirms the feature list and the MVP cut.

## Phase 3: Name and rename

`plasma-agenda` is a working title. From the interview, propose 3–5 names that reflect what the product *is* (a calm, living view of your day across clock, desktop and lock screen), not a single feature. For each, check that it is free on crates.io, the AUR and GitHub, and that it is not a KDE trademark. Let the user choose. Then rename everything inside the repo:

- the crate and package names;
- README, AGENTS.md, docs and identifiers;
- the future D-Bus and plugin IDs, which use reverse-DNS based on the eventual GitHub owner. Use a placeholder until it is known.

Run `git grep --untracked -i plasma-agenda`; it must return nothing except deliberate history notes, and all hooks must pass.

Rename the folder `../plasma-agenda` **last**, as the final step of the session, because the session's file paths break once it moves. Then tell the user to restart Claude Code in the new path.

## Phase 4: Design mockups

Dial in the UI with the user before any UI code exists. Use `impeccable` (shape, then craft) for layout, type and colour, and `motion-design` for timing and easing.

- Build interactive HTML mockups of every surface and state:
  - the panel clock (compact, hover, the open agenda popup);
  - the desktop widget (empty day, busy day, overdue tasks, offline or stale data);
  - the lock screen: idle, the move between positions, the password prompt over it, privacy on and off, two monitors.
- Show each mockup on top of a real KDE-style panel and wallpaper, in light and dark, with the animations running.
- Publish the mockups as an artifact so the user can view them. Offer 2–3 distinct directions first, then refine the chosen one in rounds of feedback.
- Keep every visual translatable to QML. Use tokens (colour, type scale, spacing, durations, easings) that map one-to-one to QML, and avoid web-only effects that Qt Quick cannot reproduce cheaply. `qt-qml` confirms what is feasible.
- Save the approved mockups and a `docs/design/tokens.md` in the repo.

Done when the user approves a mockup for every surface and state listed above.

## Phase 5: Write the plan

Write `docs/plan.md`, covering:

- **Architecture:** process boundaries, data flow and the IPC between the daemon and the QML front-ends. Show the lock-screen data path explicitly and how it stays read-only.
- **Crates and modules:** a provider trait, one module per provider, and a separate crate for auth/keyring.
- **Threat model** for the lock screen and for token storage.
- **Resource budget** for the daemon (target RSS, wakeups per hour) and how to measure it.
- **UI and motion spec** for each surface, taken from the approved Phase 4 mockups and `docs/design/tokens.md`.
- **Testing strategy:** unit, integration with recorded API fixtures, and soak tests for leaks.
- **Milestones**, each with acceptance criteria and the command or screenshot that proves it.
- **Open questions.**

Done when the user approves the plan. Commit each phase's docs with `docs(…)` commits on a `chore/…` branch; open a PR only when the user asks.

## Skills to use

- `impeccable` (and its sub-commands such as shape, craft, animate, delight, critique) for all UI/UX direction.
- `motion-design` for timing, easing and choreography.
- `qt-qml` for any QML.
- `rust-skills`, `rust-best-practices` and `rust-testing` for Rust design and tests.
- `writing-for-agents` and `agents-md` whenever you edit AGENTS.md or docs that agents read.
