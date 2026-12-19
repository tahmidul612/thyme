# KDE Plasma integration and lock-screen security

Verified on 2026-11-27 against the installed packages (kscreenlocker, plasma-workspace and kwin 6.8.3, qt6-base 6.12.0) and the kscreenlocker source at tag `v6.8.3`. Each claim carries a verdict:

- **CONFIRMED**: checked against the source or the installed files.
- **PARTLY**: true with corrections, which follow.
- **REFUTED**: false.
- **UNVERIFIED**: inferred from reading the source and not yet run; the lock-screen spike settles it.

`B` stands for `https://invent.kde.org/plasma/kscreenlocker/-/raw/v6.8.3`. Line numbers point into those raw files.

## How the lock screen renders

- KWin runs `ksld` (in `libKScreenLocker.so.6`). ksld spawns `/usr/lib/kscreenlocker_greet` and hands it `WAYLAND_SOCKET` (`B/ksldapp.cpp:389-393`). The greeter draws a layer-shell `LayerTop` surface on each screen and takes exclusive keyboard focus (`B/greeter/greeterapp.cpp:405-409`).
- **CONFIRMED: the lock UI comes only from the Plasma *Shell* package.** The chain:
  1. `defaultShell()` reads `plasmashellrc [Shell] ShellPackage`, then `$PLASMA_DEFAULT_SHELL`, then falls back to `org.kde.plasma.desktop` (`B/settings/shell_integration.cpp:35-44`).
  2. The shell's `lockscreenmainscript` is `lockscreen/LockScreen.qml`, which loads `LockScreenUi.qml` (`greeterapp.cpp:83-98, 502-520`).
  3. Shell config is read from `kscreenlockerrc [Greeter][LnF]` through `lockscreen/config.xml`.

  Look-and-Feel `contents/lockscreen` folders, such as `/usr/share/plasma/look-and-feel/CachyOS-Nord/`, are **never loaded** in Plasma 6. A custom lock UI would mean shadowing the desktop shell, so we don't build one.
- **CONFIRMED: the wallpaper plugin.** The greeter loads the `Plasma/Wallpaper` package named by `kscreenlockerrc [Greeter] WallpaperPlugin`, with config under `[Greeter][Wallpaper][<id>][General]` (`greeterapp.cpp:196-197, 333-351`). It creates the package's mainscript in the **shared** `PlasmaQuick::globalEngine()`, passes `configuration` and `pluginName`, sets `z = -1000` and fills the parent (`greeterapp.cpp:238-265, 386-396`).
  - Plasmoids can't run here, because there is no containment.
  - The wallpaper can import any installed QML module, including compiled plugins.
- **CONFIRMED: the route onto the lock screen is a custom wallpaper plugin.** It gets its own `configuration` map from `contents/config/main.xml`, the same way `org.kde.image` binds `configuration.Image`, so it can draw any background plus our overlay. The greeter forces `ForceImageAnimation=true` only for `org.kde.image` (`greeterapp.cpp:353-358`).
- **CONFIRMED: WallpaperFader blurs the wallpaper.** The fader lives in `/usr/lib/qt6/qml/org/kde/breeze/components/WallpaperFader.qml`, with a compiled qrc copy preferred. It uses the wallpaper as its source (`hideSource: true`). While the password prompt shows, it applies FastBlur radius 50, contrast 0.8, saturation 1.5 and intensity 0.7 (dark) or 1.6 (light). Our overlay is blurred along with the background.
- **CONFIRMED: the stock clock keys.** The shell's `lockscreen/config.xml` defines `alwaysShowClock` (default true), `hideClockWhenIdle` (default false) and `showMediaControls`, stored under `[Greeter][LnF][General]`. In `LockScreenUi.qml` the clock is `visible: y > 0 && config.alwaysShowClock`. This machine already has `alwaysShowClock=false`.
- **CONFIRMED: testing mode.** `/usr/lib/kscreenlocker_greet --testing` runs the greeter without locking (`B/greeter/main.cpp:80`). `--shell` works only in testing mode.

## Security model

- **CONFIRMED: crash handling.** A non-regular exit increments `m_greeterCrashedCounter`. Below 4, ksld restarts the greeter with software rendering and `--immediateLock`. On the 4th crash it shows the `EmergencyWindow`, and the session **stays locked** (`ksldapp.cpp:199-210`). The counter resets in `doUnlock()` (line 361).
- **CONFIRMED: three paths unlock.**
  - **Exit code 0:** `regularExit = !exitCode && exitStatus == NormalExit` → `doUnlock()` (`ksldapp.cpp:182-196`). Native code in the greeter that calls `exit(0)` unlocks.
  - **The stdout line `Unlocked\n`:** ksld reads the greeter's stdout and unlocks on that exact line (`ksldapp.cpp:162-167, 288-296`).
  - **`QProcess::FailedToStart`:** `doUnlock()` (`ksldapp.cpp:212-216`).
  - Not unlock paths: QML `Qt.quit()` is gated on `m_authenticators->isUnlocked()` (`greeterapp.cpp:316-326`), and SIGTERM exits with code 1.
- **PARTLY: start failure.** Only a process that fails to start unlocks.
  - If the lock-screen QML fails to load, the greeter falls back to `qrc:/fallbacktheme/LockScreen.qml` and stays locked. If the fallback fails too, it calls `std::terminate()`, which counts as a crash (`greeterapp.cpp:363-384`).
- **CONFIRMED (spike): a broken wallpaper root crashes the greeter.** `loadWallpaperPlugin` never checks the component for errors. On a QML error, `beginCreate()` returns null and `obj->setParent()` dereferences it. In the spike the greeter segfaulted (exit 139, top frame `QObject::setParent`). In a real lock this goes down the restart path and then the emergency window, so it stays locked but breaks the lock screen. DrKonqi is disabled (`main.cpp:76`).
- **PARTLY: input.**
  - **Clicks:** `LockScreenUi`'s full-size `MouseArea` (`lockScreenRoot`) accepts presses above the wallpaper, so the wallpaper gets no clicks.
  - **Keys:** key handlers set `event.accepted = false`, so keys propagate. The wallpaper receives keys only if it takes focus, and taking focus would steal them from the password field.
  - **Hover:** whether a passive `HoverHandler` sees hover is untested.
- **CONFIRMED, with nuance: network.** The shared engine uses `NoAccessNetworkAccessManagerFactory`. It allows only schemes whose KIO protocol class is `:local`, which includes `file:`, and denies everything else (`B/greeter/noaccessnetworkaccessmanagerfactory.cpp`, `isLocalRequest`; `greeterapp.cpp:305-308, 402`).
- **PARTLY: file reads.** Qt 6 XHR refuses local reads unless `QML_XHR_ALLOW_FILE_READ=1` ([qqmlxmlhttprequest.cpp](https://code.qt.io/cgit/qt/qtdeclarative.git/plain/src/qml/qml/qqmlxmlhttprequest.cpp?h=dev)). Pure QML can still read files:
  - `XmlListModel` reads with `QFile`;
  - `import "file:///….js"` and `Loader` load code from disk;
  - the plasma5support `executable` engine runs shell commands.

  The greeter inherits KWin's environment (`ksldapp.cpp:513-519`).
- **CONFIRMED: D-Bus.** `/usr/lib/qt6/qml/org/kde/plasma/workspace/dbus/`, owned by plasma-workspace, exports `SessionBus`, `SystemBus`, `asyncCall`, `DBusServiceWatcher`, `SignalWatcher` and `Properties`, and the greeter is on the session bus. The module is not a documented stable API.
- **REFUTED: greeter sandboxing.** The greeter has no seccomp, namespaces or landlock. Its hardening:
  - `PR_SET_DUMPABLE=0` unless debug logging is on;
  - `PR_SET_PDEATHSIG` (`B/greeter/worker/prctls.h`);
  - `KDE_HOME_READONLY=1` and `QML_DISABLE_DISK_CACHE=1`;
  - the network factory;
  - PAM in a separate `kscreenlocker_worker`.

  Code that runs in the greeter can do anything the user can.
- **History:**
  - [CVE-2016-2312](https://kde.org/info/security/advisory-20160209-1.txt): a lock bypass when screens turned off.
  - [CVE-2015-1308](https://bugzilla.redhat.com/show_bug.cgi?id=1183710): X11 input sniffing.
  - No CVE involves wallpaper plugins.
- **Do not use `kde_lockscreen_overlay_v1`.** It lets surfaces sit above the lock and take input ([protocol](https://invent.kde.org/libraries/plasma-wayland-protocols/-/blob/master/src/protocols/kde-lockscreen-overlay-v1.xml)). KWin implements it (`lockscreen_overlay_v1.cpp`).

### Lock-screen spike results

The spike ran on 2026-11-27 with two monitors. Code is on branch `chore/spike-lockscreen-wallpaper`, under `spikes/lockscreen-wallpaper/`.

- **CONFIRMED: Loader containment.** The root imports only `QtQuick` and `org.kde.plasma.plasmoid` (for `WallpaperItem`, as every stock wallpaper does). A child `Loader` with a missing import reached `Loader.Error` and logged `module … is not installed`. The greeter kept running, and the gradient and clock stayed on screen.
- **CONFIRMED: D-Bus from a wallpaper.** Each screen instance received the reply to `SessionBus.asyncCall({service, path, iface, member})` as `reply.value`. A `SignalWatcher` called its `dbus<Member>()` handler on every signal from a dummy session-bus service; that service logged 18 `Snapshot` calls in 25 s across two screens.
- **CONFIRMED: logging goes to the journal.** QML `console.*` from the greeter lands in the user journal, not on stderr or stdout. The only stdout line was the greeter's own `Locked at <ts>`.
- **CONFIRMED: prompt detection.** A read-only walk up to the `QQuickRootItem`, then down through `children`, finds `lockScreenRoot`, the `MouseArea` whose `uiVisible` property drives `WallpaperFader`. In a second run with real mouse input, a `Connections { function onUiVisibleChanged() }` on it and a 500 ms poll both saw the prompt close and reopen (`uiVisible` false → true). The walk depends on Plasma's internal QML structure, so the prompt fade must be optional and degrade to doing nothing when `lockScreenRoot` isn't found.
- **Note: face unlock.** With Howdy (`pam_howdy`) installed, face authentication starts the moment the prompt appears. A recognised face unlocks about 3 s later ("Login approved", then greeter exit 0, a legitimate unlock). So the prompt state often lasts only seconds. The agenda's fade-out must be quick (≤ 300 ms), and it needs no fade-back choreography after an unlock.

### What follows for our lock-screen component

- Ship **pure QML**: no compiled plugin of ours, nothing written to stdout, no file reads, no focus, no input handlers.
- Read data only from the daemon's read-only D-Bus interface, through `org.kde.plasma.workspace.dbus`. Data arrives as a JSON string and never as code.
- Keep the root `main.qml` on the `QtQuick` and `org.kde.plasma.plasmoid` imports only: a gradient plus a clock. Put everything else behind a `Loader`, so a load error leaves the fallback on screen. The spike confirmed this; a broken root crashes the greeter.
- Make every failure degrade to the gradient, the clock or stale data. Keep memory bounded and the GUI thread free of blocking calls.

## Panel and desktop widgets

- **Plasmoid packaging:**
  - `metadata.json` with `KPackageStructure: "Plasma/Applet"` and `X-Plasma-API-Minimum-Version: "6.0"`;
  - `contents/ui/main.qml` with a `PlasmoidItem` root;
  - installed with `kpackagetool6`.

  Docs: [develop.kde.org/docs/plasma/widget](https://develop.kde.org/docs/plasma/widget/).
- One applet serves both the panel (compact representation) and the desktop containment (full representation).
- The stock Digital Clock is compiled C++ (`org.kde.plasma.digitalclock.so`). Avoid the `org.kde.plasma.private.*` modules.
- **Data paths from the Rust daemon to QML, best first:**
  1. A [cxx-qt](https://github.com/KDAB/cxx-qt) QML plugin exposing a `QAbstractListModel`, fed over D-Bus. cxx-qt 0.10.0 has stable QML-module support; Qt's [Qt Bridges for Rust](https://www.qt.io/blog/qt-bridge-for-rust-0.3-cxx-qt-compatibility-and-soundness) is in beta. This route is for the panel and desktop only, never the greeter.
  2. Pure QML through `org.kde.plasma.workspace.dbus`. This is the lock-screen route.
  3. The plasma5support `executable` engine polling a CLI: legacy, spawns a process per poll.
- **Optional extra:** a `CalendarEvents` plugin (`/usr/lib/qt6/plugins/plasmacalendarplugins/`) adds events to the stock clock's popup. **UNVERIFIED** whether headers are available.

## Rust-native rendering

- **Desktop:** KWin supports `zwlr_layer_shell_v1`, so a layer-shell surface is possible, but it loses theming and edit mode. Keep it as a fallback only.
- **Lock screen: REFUTED.** `libkwin.so.6.8.3` has no `ext_session_lock`, and only the greeter draws while the screen is locked.

## Prior art

- **Event Calendar** ([store](https://store.kde.org/p/998901), [Plasma 6 fork](https://alikestocode.github.io/plasma-applet-eventcalendar/)) does Google OAuth in QML, which shows the cost of doing auth in the UI layer.
- [plasmoid-calendar-with-agenda](https://github.com/interknighterrant/plasmoid-calendar-with-agenda).
- [Bug 481607](https://bugs.kde.org/show_bug.cgi?id=481607): external calendar integration in Plasma 6.
- Models for our wallpaper plugin: `/usr/share/plasma/wallpapers/org.kde.image`, `org.kde.potd` and `org.kde.slideshow`.
