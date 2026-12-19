# Product

## Register

product

## Users

The user is a person who lives in KDE Plasma all day and plans their day in Todoist and Google Calendar (plus ICS and CalDAV calendars). They glance at Thyme dozens of times a day:

- at the panel clock between tasks;
- at the desktop widget when a window is moved aside;
- at the lock screen from across the room, or in the morning before unlocking.

Each glance asks one of a few questions: what is happening now, what is next, how much time do I have, and what should I do first. Most glances last a second or two. A few turn into actions in the panel popup or the desktop widget: complete a task, snooze it, or join a meeting.

## Product Purpose

Thyme is a personal day system for people whose plans live in apps they forget to open. It reads tasks, calendars and routines, decides what matters now, and puts that wherever the user already looks. The first front-ends are the KDE panel, popup, desktop and lock screen; later ones are a desktop planning app, a phone companion and a CLI. It ranks tasks so the right one is on top, keeps routines from drifting, and stays calm and out of the way.

Success looks like this:

- the user stops opening the Todoist and Calendar apps just to check what is next;
- the lock screen is useful from across the room;
- nothing about Thyme ever feels noisy, slow or untrustworthy.

## Brand Personality

**Calm, precise, alive.**

- **Calm:** quiet by default, with nothing nagging.
- **Precise:** exact about time, with numerals you can trust at a glance.
- **Alive:** small, purposeful motion shows that time is passing: the now line glides and the lock view drifts.

The voice is plain and brief ("Free until 14:00", "Nothing left today"). It never sounds cheerful for the sake of it.

**Anchor references:**

- **Apple Watch faces and iOS StandBy:** huge glanceable time, faces as a concept, and a night mode that dims to a quiet clock.
- **Teenage Engineering and Braun:** industrial precision, confident numerals, one accent, tactile restraint.
- **Things 3:** gentle task completion, generous space, calm type.

## Anti-references

- **A generic Plasma widget:** default list spacing, no point of view, indistinguishable from the agenda widgets on the KDE Store.
- **A SaaS dashboard:** card grids, KPI tiles, badges everywhere.
- **Glassy neon "rice":** heavy blur, glow, gradient text, screenshot bait that tires the eye.
- **Gamified productivity:** streaks, points, confetti, nagging red badges.

## Design Principles

1. **Glance first.** Every surface answers "now / next / how long" in under a second. Everything else is secondary and quieter.
2. **Time is the material.** Layout, motion and colour come from the day itself: the timeline, the now line, the day's progress and the tide of the background.
3. **Quiet until it matters.** Elements appear when they become relevant, such as the next-event pill 30 minutes before a meeting or the Join button, and recede afterwards.
4. **Native, not generic.** Follow the Plasma colour scheme and fonts so Thyme belongs on the desktop, while carrying its own type and motion character.
5. **Trustworthy at rest.** Stale data says so, nothing pretends to be live, and the lock screen never looks interactive.

## Accessibility & Inclusion

- WCAG 2.2 AA contrast on all text in both themes. That includes lock-screen text on the moving gradient and at night-dim levels.
- Never use colour alone for state. Overdue, now and busy also differ by icon, weight or position, and calendar colours are softened and labelled.
- Reduced motion follows Plasma's animation speed plus Thyme's own toggle. At zero, movement becomes crossfades.
- All sizes scale with the Plasma font size. Layouts handle long titles and translated strings, since everything is i18n-ready.
