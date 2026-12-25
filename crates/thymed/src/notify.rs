//! Sends nudges over `org.freedesktop.Notifications` and holds Do Not
//! Disturb during meetings.
//!
//! [`run`] is a task of its own, so a notification server that hangs never
//! holds up the engine. It connects on the first batch and lets go of the
//! server's signals once nothing is on screen; with every nudge off it costs
//! nothing.
//!
//! Calls go to the server's unique bus name. Notification ids and inhibition
//! cookies count from 1 again when Plasma restarts, so a stale one sent to
//! the well-known name could hit another application's.

use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::Duration;

use futures_util::{Stream, StreamExt, stream};
use std::sync::Arc;
use thyme_engine::Engine;
use thyme_engine::nudges::{Batch, Feedback, Nudge, Op, Slot};
use thyme_model::ids::APP_ID;
use tokio::sync::mpsc;
use zbus::{Connection, MatchRule, MessageStream, Variant, fdo, message, proxy};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// Shown as the sender, and as who asked for Do Not Disturb.
const APP_NAME: &str = "Thyme";
/// In every icon theme; used while our own icon isn't installed.
const FALLBACK_ICON: &str = "x-office-calendar";
/// The first call can start the server, or wait for Plasma to come up.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(90);
/// Any later call.
const CALL_TIMEOUT: Duration = Duration::from_secs(10);
/// Signals kept while a call is in flight. A full queue stops the whole
/// connection from reading, so it is well above what a desktop sends.
const SIGNAL_QUEUE: NonZeroUsize = NonZeroUsize::new(256).unwrap();
/// `NotificationClosed` reason: it timed out.
const EXPIRED: u32 = 1;

#[proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications"
)]
trait Notifications {
    fn get_capabilities(&self) -> zbus::Result<Vec<String>>;

    #[expect(clippy::too_many_arguments, reason = "the specification's signature")]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: &[&str],
        hints: HashMap<&str, Variant<'_>>,
        expire_timeout: i32,
    ) -> zbus::Result<u32>;

    fn close_notification(&self, id: u32) -> zbus::Result<()>;

    // Plasma's extension, announced by the `inhibitions` capability. Not in
    // the freedesktop.org specification (1.3).
    fn inhibit(
        &self,
        desktop_entry: &str,
        reason: &str,
        hints: HashMap<&str, Variant<'_>>,
    ) -> zbus::Result<u32>;

    fn un_inhibit(&self, cookie: u32) -> zbus::Result<()>;

    #[zbus(property(emits_changed_signal = "false"))]
    fn inhibited(&self) -> zbus::Result<bool>;
}

/// The icon to send: ours if a data directory has it, else a stock one.
pub fn icon(data_dirs: &[PathBuf]) -> String {
    let ours = format!("{APP_ID}-notification-symbolic");
    let installed = data_dirs.iter().any(|d| {
        ["symbolic", "scalable"].iter().any(|size| {
            ["apps", "status"].iter().any(|kind| {
                Path::new(d)
                    .join("icons/hicolor")
                    .join(size)
                    .join(kind)
                    .join(format!("{ours}.svg"))
                    .is_file()
            })
        })
    });
    if installed {
        ours
    } else {
        FALLBACK_ICON.to_owned()
    }
}

/// The XDG data directories.
pub fn data_dirs() -> Vec<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    let home = var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| var("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    let system = var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    home.into_iter()
        .chain(std::env::split_paths(&system))
        .collect()
}

/// Escape text for a server that reads markup in the body.
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn body(n: &Nudge, markup: bool) -> String {
    let text = n.lines.join("\n");
    if markup { escape(&text) } else { text }
}

#[derive(Debug, Clone, Copy)]
#[expect(clippy::struct_excessive_bools, reason = "independent capabilities")]
struct Caps {
    markup: bool,
    actions: bool,
    persistence: bool,
    inhibitions: bool,
}

/// A signal from the server.
#[derive(Debug)]
enum Event {
    Action(u32, String),
    Closed(u32, u32),
    PropertiesChanged,
    Gone,
}

struct Server {
    proxy: NotificationsProxy<'static>,
    caps: Caps,
    events: Pin<Box<dyn Stream<Item = Event> + Send + Sync>>,
}

fn parse(msg: &message::Message) -> Option<Event> {
    let header = msg.header();
    match header.member()?.as_str() {
        "ActionInvoked" => {
            let (id, key) = msg.body().deserialize::<(u32, String)>().ok()?;
            Some(Event::Action(id, key))
        }
        "NotificationClosed" => {
            let (id, reason) = msg.body().deserialize::<(u32, u32)>().ok()?;
            Some(Event::Closed(id, reason))
        }
        "PropertiesChanged" => Some(Event::PropertiesChanged),
        _ => None,
    }
}

async fn timed<T>(
    limit: Duration,
    call: impl Future<Output = zbus::Result<T>>,
) -> Result<T, CallError> {
    match tokio::time::timeout(limit, call).await {
        Ok(r) => r.map_err(CallError::Bus),
        Err(_) => Err(CallError::Timeout),
    }
}

#[derive(Debug)]
enum CallError {
    Bus(zbus::Error),
    Timeout,
}

impl CallError {
    /// Whether the call certainly reached nobody.
    fn nobody_there(&self) -> bool {
        use zbus::DBusError as _;
        let name = match self {
            Self::Bus(zbus::Error::FDO(e)) => e.name().to_string(),
            Self::Bus(zbus::Error::MethodError(name, _, _)) => name.to_string(),
            _ => return false,
        };
        matches!(
            name.as_str(),
            "org.freedesktop.DBus.Error.ServiceUnknown"
                | "org.freedesktop.DBus.Error.NameHasNoOwner"
        )
    }
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bus(e) => e.fmt(f),
            Self::Timeout => f.write_str("timed out"),
        }
    }
}

impl Server {
    async fn connect(conn: &Connection) -> zbus::Result<Self> {
        let bus = fdo::DBusProxy::new(conn).await?;
        let mut owners = bus
            .receive_name_owner_changed_with_args(&[(0, NAME)])
            .await?;
        // Starts the server if the bus can.
        let caps = NotificationsProxy::new(conn)
            .await?
            .get_capabilities()
            .await?;
        let owner = bus.get_name_owner(NAME.try_into()?).await?;

        // One stream for both signals keeps them in order: an action always
        // comes before the close it causes.
        let rule = |interface: &'static str| -> zbus::Result<MatchRule<'static>> {
            MatchRule::builder()
                .msg_type(message::Type::Signal)
                .sender(owner.to_string())
                .path(PATH)
                .interface(interface)
                .build()
        };
        let signals = MessageStream::for_match_rule(rule(NAME)?, conn, Some(SIGNAL_QUEUE)).await?;
        let props = MessageStream::for_match_rule(
            rule("org.freedesktop.DBus.Properties")?,
            conn,
            Some(SIGNAL_QUEUE),
        )
        .await?;
        let ours = owner.to_string();
        let gone = stream::once(async move {
            while let Some(change) = owners.next().await {
                let new = change
                    .args()
                    .ok()
                    .and_then(|a| a.new_owner.as_ref().map(ToString::to_string));
                if new.as_deref() != Some(ours.as_str()) {
                    break;
                }
            }
            Event::Gone
        });
        let events = stream::select(signals, props)
            .filter_map(|m| std::future::ready(m.ok().as_ref().and_then(parse)));

        let proxy = NotificationsProxy::builder(conn)
            .destination(owner.to_string())
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await?;
        // It may have left between the first call and the subscription.
        if bus.get_name_owner(NAME.try_into()?).await? != owner {
            return Err(fdo::Error::NameHasNoOwner(NAME.to_owned()).into());
        }
        let has = |c: &str| caps.iter().any(|x| x == c);
        Ok(Self {
            caps: Caps {
                markup: has("body-markup"),
                actions: has("actions"),
                persistence: has("persistence"),
                inhibitions: has("inhibitions"),
            },
            proxy,
            events: Box::pin(stream::select(events, gone)),
        })
    }

    async fn notify(&self, n: &Nudge, replaces: u32, icon: &str) -> Result<u32, CallError> {
        let actions: Vec<&str> = if self.caps.actions {
            n.actions
                .iter()
                .flat_map(|a| [a.key(), a.label()])
                .collect()
        } else {
            Vec::new()
        };
        let hints = HashMap::from([
            ("urgency", Variant::from(1u8)),
            ("desktop-entry", Variant::from(APP_ID)),
            ("suppress-sound", Variant::from(true)),
        ]);
        let body = body(n, self.caps.markup);
        let call = self.proxy.notify(
            APP_NAME, replaces, icon, &n.summary, &body, &actions, hints, -1,
        );
        timed(CALL_TIMEOUT, call).await
    }
}

type Inhibiting = Pin<Box<dyn Future<Output = zbus::Result<u32>> + Send>>;

/// Do Not Disturb. There is never more than one cookie: Plasma stops watching
/// for our death when *any* cookie of ours is released, so a second one would
/// outlive a crash.
#[derive(Default)]
struct Dnd {
    want: Option<String>,
    /// Asked for and not answered yet. It has no time limit: the server may
    /// still grant it, and only the cookie in the answer can end it.
    asked: Option<Inhibiting>,
    cookie: Option<u32>,
    /// The user turned Do Not Disturb off during this meeting.
    declined: Option<String>,
}

/// A notification of ours on the server.
#[derive(Debug, Clone, Copy)]
struct Shown {
    /// The server's id.
    id: u32,
    /// The engine's [`Nudge::serial`].
    serial: u64,
}

struct Notifier {
    conn: Connection,
    icon: String,
    server: Option<Server>,
    shown: HashMap<Slot, Shown>,
    dnd: Dnd,
    feedback: mpsc::UnboundedSender<Feedback>,
}

/// Carry out batches until `batches` closes, then close every notification
/// and end Do Not Disturb.
pub async fn run(
    conn: Connection,
    icon: String,
    mut batches: mpsc::UnboundedReceiver<Batch>,
    feedback: mpsc::UnboundedSender<Feedback>,
) {
    let mut n = Notifier {
        conn,
        icon,
        server: None,
        shown: HashMap::new(),
        dnd: Dnd::default(),
        feedback,
    };
    loop {
        tokio::select! {
            // The answer to `Inhibit` goes before signals that came after it.
            biased;
            answer = inhibited(&mut n.dnd.asked) => n.inhibited(answer).await,
            batch = batches.recv() => match batch {
                Some(b) => n.batch(b).await,
                None => break,
            },
            event = next_event(&mut n.server) => n.event(event).await,
        }
        n.rest();
    }
    n.shut_down().await;
}

/// Hand what the sender reports to the engine. An action runs on the side: it
/// may wait for the network, and the close that follows it must not.
pub async fn answer(engine: Arc<Engine>, mut feedback: mpsc::UnboundedReceiver<Feedback>) {
    while let Some(f) = feedback.recv().await {
        if let Some(action) = engine.nudge_feedback(&f) {
            let engine = engine.clone();
            tokio::spawn(async move { engine.nudge_action(action).await });
        }
    }
}

async fn next_event(server: &mut Option<Server>) -> Event {
    match server {
        // The stream ends with the connection.
        Some(s) => s.events.next().await.unwrap_or(Event::Gone),
        None => std::future::pending().await,
    }
}

async fn inhibited(asked: &mut Option<Inhibiting>) -> zbus::Result<u32> {
    match asked {
        Some(call) => call.await,
        None => std::future::pending().await,
    }
}

impl Notifier {
    fn tell(&self, f: Feedback) {
        // Nobody listens during shutdown.
        let _ = self.feedback.send(f);
    }

    fn find(&self, id: u32) -> Option<(Slot, u64)> {
        self.shown
            .iter()
            .find(|(_, n)| n.id == id)
            .map(|(slot, n)| (slot.clone(), n.serial))
    }

    /// Stop listening to the server when nothing of ours is there.
    fn rest(&mut self) {
        let dnd = self.dnd.cookie.is_some() || self.dnd.asked.is_some();
        if self.shown.is_empty() && !dnd {
            self.server = None;
        }
    }

    async fn connect(&mut self) -> Result<(), CallError> {
        if self.server.is_none() {
            self.server = Some(timed(CONNECT_TIMEOUT, Server::connect(&self.conn)).await?);
        }
        Ok(())
    }

    async fn batch(&mut self, b: Batch) {
        for op in b.ops {
            match op {
                Op::Show(n) => self.show(&n).await,
                Op::Update(n) => self.update(&n).await,
                Op::Close(slot) => self.close(&slot).await,
            }
        }
        self.dnd.want = b.dnd;
        self.hold_dnd().await;
    }

    async fn show(&mut self, n: &Nudge) {
        // A replacement stays silent, so take the old one down first.
        self.close(&n.slot).await;
        let sent = match self.connect().await {
            Ok(()) => match &self.server {
                Some(s) => s.notify(n, 0, &self.icon).await,
                None => return,
            },
            Err(e) => Err(e),
        };
        match sent {
            Ok(id) => {
                let serial = n.serial;
                self.shown.insert(n.slot.clone(), Shown { id, serial });
            }
            Err(e) => {
                tracing::warn!(error = %e, "notification not sent");
                // After any other failure it may have been shown.
                self.tell(if e.nobody_there() {
                    Feedback::Undelivered(n.serial)
                } else {
                    Feedback::Closed(n.serial)
                });
            }
        }
    }

    async fn update(&mut self, n: &Nudge) {
        let (Some(old), Some(s)) = (self.shown.get(&n.slot).copied(), &self.server) else {
            return;
        };
        match s.notify(n, old.id, &self.icon).await {
            Ok(id) => {
                self.shown.insert(n.slot.clone(), Shown { id, ..old });
            }
            Err(e) => tracing::warn!(error = %e, "notification not updated"),
        }
    }

    async fn close(&mut self, slot: &Slot) {
        let Some(Shown { id, .. }) = self.shown.remove(slot) else {
            return;
        };
        if let Some(s) = &self.server
            && let Err(e) = timed(CALL_TIMEOUT, s.proxy.close_notification(id)).await
        {
            // The user may have closed it a moment ago.
            tracing::debug!(error = %e, "notification not closed");
        }
    }

    /// Make the inhibition match what is wanted.
    async fn hold_dnd(&mut self) {
        if self.dnd.want.is_none() {
            self.dnd.declined = None;
            if let (Some(cookie), Some(s)) = (self.dnd.cookie.take(), &self.server)
                && let Err(e) = timed(CALL_TIMEOUT, s.proxy.un_inhibit(cookie)).await
            {
                tracing::warn!(error = %e, "Do Not Disturb not ended");
            }
            return;
        }
        let has = self.dnd.cookie.is_some() || self.dnd.asked.is_some();
        if has || self.dnd.declined == self.dnd.want {
            return;
        }
        if let Err(e) = self.connect().await {
            tracing::warn!(error = %e, "Do Not Disturb unavailable");
            return;
        }
        let Some(s) = self.server.as_ref().filter(|s| s.caps.inhibitions) else {
            return;
        };
        let proxy = s.proxy.clone();
        self.dnd.asked = Some(Box::pin(async move {
            proxy
                .inhibit(APP_NAME, "In a meeting", HashMap::new())
                .await
        }));
    }

    async fn inhibited(&mut self, answer: zbus::Result<u32>) {
        self.dnd.asked = None;
        match answer {
            Ok(cookie) => {
                self.dnd.cookie = Some(cookie);
                // The meeting may be over by now.
                if self.dnd.want.is_none() {
                    self.hold_dnd().await;
                }
            }
            Err(e) => tracing::warn!(error = %e, "Do Not Disturb not started"),
        }
    }

    async fn event(&mut self, e: Event) {
        match e {
            Event::Action(id, key) => {
                if let Some((_, serial)) = self.find(id) {
                    self.tell(Feedback::Action { serial, key });
                }
            }
            Event::Closed(id, reason) => {
                // With persistence an expired notification stays in the
                // history, where it can still be updated and closed.
                let kept =
                    reason == EXPIRED && self.server.as_ref().is_some_and(|s| s.caps.persistence);
                if !kept && let Some((slot, serial)) = self.find(id) {
                    self.shown.remove(&slot);
                    self.tell(Feedback::Closed(serial));
                }
            }
            Event::PropertiesChanged => {
                if self.dnd.cookie.is_none() {
                    return;
                }
                let Some(s) = &self.server else { return };
                // Ask, because the signal may be older than our inhibition.
                if let Ok(false) = timed(CALL_TIMEOUT, s.proxy.inhibited()).await {
                    tracing::info!("Do Not Disturb turned off by the user");
                    self.dnd.cookie = None;
                    self.dnd.declined.clone_from(&self.dnd.want);
                }
            }
            Event::Gone => {
                self.server = None;
                self.dnd.asked = None;
                self.dnd.cookie = None;
                // One by one: the engine may already have queued others for
                // the next server.
                for (_, n) in std::mem::take(&mut self.shown) {
                    self.tell(Feedback::Closed(n.serial));
                }
                // A new server doesn't know about the meeting. If none is
                // running yet, this waits for it (or fails until the next batch).
                if self.dnd.want.is_some() {
                    self.hold_dnd().await;
                }
            }
        }
    }

    async fn shut_down(&mut self) {
        let slots: Vec<Slot> = self.shown.keys().cloned().collect();
        for slot in slots {
            self.close(&slot).await;
        }
        self.dnd.want = None;
        self.hold_dnd().await;
        if let Some(call) = self.dnd.asked.take() {
            // Leaving the bus first may be too early for the server to notice.
            match timed(CALL_TIMEOUT, call).await {
                Ok(cookie) => self.inhibited(Ok(cookie)).await,
                Err(e) => tracing::warn!(error = %e, "Do Not Disturb may stay on"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_icon_is_used_only_when_installed() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = [PathBuf::from("/nonexistent"), dir.path().to_owned()];
        assert_eq!(icon(&dirs), "x-office-calendar");
        let apps = dir.path().join("icons/hicolor/symbolic/apps");
        std::fs::create_dir_all(&apps).unwrap();
        let name = "io.github.tahmidul612.thyme-notification-symbolic";
        std::fs::write(apps.join(format!("{name}.svg")), "<svg/>").unwrap();
        assert_eq!(icon(&dirs), name);
    }

    #[test]
    fn markup_is_escaped_once() {
        assert_eq!(escape("a & <b>"), "a &amp; &lt;b&gt;");
    }
}
