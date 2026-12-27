//! The notification sender against a fake server on a private bus.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::missing_panics_doc)]
// D-Bus method arguments arrive owned.
#![allow(clippy::needless_pass_by_value, clippy::used_underscore_binding)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use thyme_engine::nudges::{Batch, Feedback, Nudge, NudgeAction, Op, Slot};
use thymed::notify::run;
use tokio::sync::mpsc;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, OwnedVariant, interface};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

/// A private session bus, killed on drop.
struct PrivateBus {
    child: Child,
    address: String,
}

impl PrivateBus {
    fn start() -> Self {
        let mut child = Command::new("dbus-daemon")
            // No service activation, so nothing real can answer.
            .arg(concat!(
                "--config-file=",
                env!("CARGO_MANIFEST_DIR"),
                "/../../scripts/test-bus.conf"
            ))
            .args(["--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon must be installed");
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        Self {
            child,
            address: line.trim().to_owned(),
        }
    }

    async fn connect(&self) -> Connection {
        zbus::connection::Builder::address(self.address.as_str())
            .build()
            .await
            .unwrap()
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Call {
    Notify {
        id: u32,
        replaces: u32,
        icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
    },
    Close(u32),
    Inhibit(u32),
    UnInhibit(u32),
}

#[derive(Default)]
struct Shared {
    calls: Vec<Call>,
    next: u32,
    inhibited: bool,
    /// Hold back the answer to `Inhibit` until notified.
    stall: Option<Arc<tokio::sync::Notify>>,
}

struct Fake {
    shared: Arc<Mutex<Shared>>,
    caps: Vec<&'static str>,
}

const PLASMA: &[&str] = &[
    "body",
    "body-markup",
    "actions",
    "persistence",
    "inhibitions",
];

#[interface(name = "org.freedesktop.Notifications")]
impl Fake {
    fn get_capabilities(&self) -> Vec<String> {
        self.caps.iter().map(|c| (*c).to_owned()).collect()
    }

    #[expect(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
        expire_timeout: i32,
    ) -> u32 {
        assert_eq!((app_name.as_str(), expire_timeout), ("Thyme", -1));
        assert!(hints.contains_key("urgency"));
        // Plasma finds the application's settings by this name.
        assert_eq!(
            hints
                .get("desktop-entry")
                .and_then(|v| v.downcast_ref::<&str>().ok()),
            Some("io.github.tahmidul612.thyme")
        );
        let mut s = self.shared.lock().unwrap();
        let id = if replaces_id == 0 {
            s.next += 1;
            s.next
        } else {
            replaces_id
        };
        s.calls.push(Call::Notify {
            id,
            replaces: replaces_id,
            icon: app_icon,
            summary,
            body,
            actions,
        });
        id
    }

    fn close_notification(&self, id: u32) {
        self.shared.lock().unwrap().calls.push(Call::Close(id));
    }

    async fn inhibit(
        &self,
        app: String,
        reason: String,
        _hints: HashMap<String, OwnedVariant>,
    ) -> u32 {
        let stall = self.shared.lock().unwrap().stall.clone();
        if let Some(s) = stall {
            s.notified().await;
        }
        assert_eq!((app.as_str(), reason.as_str()), ("Thyme", "In a meeting"));
        let mut s = self.shared.lock().unwrap();
        s.next += 1;
        s.inhibited = true;
        let c = s.next;
        s.calls.push(Call::Inhibit(c));
        c
    }

    fn un_inhibit(&self, cookie: u32) {
        let mut s = self.shared.lock().unwrap();
        s.inhibited = false;
        s.calls.push(Call::UnInhibit(cookie));
    }

    #[zbus(property)]
    fn inhibited(&self) -> bool {
        self.shared.lock().unwrap().inhibited
    }

    #[zbus(signal)]
    async fn action_invoked(e: &SignalEmitter<'_>, id: u32, action_key: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn notification_closed(e: &SignalEmitter<'_>, id: u32, reason: u32) -> zbus::Result<()>;
}

struct Server {
    conn: Connection,
    shared: Arc<Mutex<Shared>>,
}

impl Server {
    async fn start(bus: &PrivateBus, caps: &[&'static str]) -> Self {
        let conn = bus.connect().await;
        let shared = Arc::new(Mutex::new(Shared::default()));
        let fake = Fake {
            shared: shared.clone(),
            caps: caps.to_vec(),
        };
        conn.object_server().at(PATH, fake).await.unwrap();
        conn.request_name(NAME).await.unwrap();
        Self { conn, shared }
    }

    fn calls(&self) -> Vec<Call> {
        self.shared.lock().unwrap().calls.clone()
    }

    async fn wait_calls(&self, n: usize) -> Vec<Call> {
        for _ in 0..500 {
            if self.calls().len() >= n {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let calls = self.calls();
        assert_eq!(calls.len(), n, "{calls:?}");
        calls
    }

    fn emitter(&self) -> SignalEmitter<'_> {
        SignalEmitter::new(&self.conn, PATH).unwrap()
    }

    async fn user_turns_dnd_off(&self) {
        self.shared.lock().unwrap().inhibited = false;
        let iface = self
            .conn
            .object_server()
            .interface::<_, Fake>(PATH)
            .await
            .unwrap();
        iface
            .get()
            .await
            .inhibited_changed(iface.signal_emitter())
            .await
            .unwrap();
    }

    async fn stop(self) {
        self.conn.close().await.unwrap();
    }
}

struct Sender {
    batches: mpsc::UnboundedSender<Batch>,
    feedback: mpsc::UnboundedReceiver<Feedback>,
    task: tokio::task::JoinHandle<()>,
    conn: Connection,
}

impl Sender {
    async fn start(bus: &PrivateBus) -> Self {
        let conn = bus.connect().await;
        let (batches, rx) = mpsc::unbounded_channel();
        let (tx, feedback) = mpsc::unbounded_channel();
        let task = tokio::spawn(run(conn.clone(), "test-icon".into(), rx, tx));
        Self {
            batches,
            feedback,
            task,
            conn,
        }
    }

    fn ops(&self, ops: Vec<Op>) {
        self.batches.send(Batch { ops, dnd: None }).unwrap();
    }

    fn dnd(&self, meeting: Option<&str>) {
        let dnd = meeting.map(str::to_owned);
        self.batches.send(Batch { ops: vec![], dnd }).unwrap();
    }

    async fn feedback(&mut self) -> Feedback {
        tokio::time::timeout(Duration::from_secs(5), self.feedback.recv())
            .await
            .expect("feedback in time")
            .unwrap()
    }
}

fn nudge(summary: &str) -> Nudge {
    Nudge {
        slot: Slot::Drift,
        serial: 1,
        summary: summary.into(),
        lines: vec!["Salt & pepper".into(), "1 < 2".into()],
        actions: vec![NudgeAction::Done {
            task_id: "a:1".into(),
            due: jiff_epoch(),
        }],
        private: false,
    }
}

fn jiff_epoch() -> jiff::Timestamp {
    jiff::Timestamp::UNIX_EPOCH
}

fn notify(id: u32, replaces: u32, summary: &str) -> Call {
    Call::Notify {
        id,
        replaces,
        icon: "test-icon".into(),
        summary: summary.into(),
        body: "Salt &amp; pepper\n1 &lt; 2".into(),
        actions: vec!["done".into(), "Done".into()],
    }
}

#[tokio::test(flavor = "current_thread")]
async fn shows_updates_replaces_and_closes() {
    let bus = PrivateBus::start();
    let server = Server::start(&bus, PLASMA).await;
    let s = Sender::start(&bus).await;
    s.ops(vec![Op::Show(nudge("one"))]);
    s.ops(vec![Op::Update(nudge("two"))]);
    s.ops(vec![Op::Show(nudge("three"))]);
    s.ops(vec![Op::Close(Slot::Drift), Op::Close(Slot::Summary)]);
    s.ops(vec![Op::Update(nudge("gone"))]);
    assert_eq!(
        server.wait_calls(5).await,
        [
            notify(1, 0, "one"),
            notify(1, 1, "two"),
            // A new alert is a new notification: a replacement stays silent.
            Call::Close(1),
            notify(2, 0, "three"),
            Call::Close(2),
        ]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_plain_server_gets_plain_text_and_no_buttons() {
    let bus = PrivateBus::start();
    let server = Server::start(&bus, &["body"]).await;
    let s = Sender::start(&bus).await;
    s.dnd(Some("m"));
    s.ops(vec![Op::Show(nudge("one"))]);
    let calls = server.wait_calls(1).await;
    assert!(matches!(&calls[0], Call::Notify { body, actions, .. }
        if body == "Salt & pepper\n1 < 2" && actions.is_empty()));
}

#[tokio::test(flavor = "current_thread")]
async fn reports_buttons_before_closes_and_ignores_other_apps() {
    let bus = PrivateBus::start();
    let server = Server::start(&bus, PLASMA).await;
    let mut s = Sender::start(&bus).await;
    s.ops(vec![Op::Show(nudge("one"))]);
    server.wait_calls(1).await;
    // Someone else's notification.
    Fake::action_invoked(&server.emitter(), 77, "done")
        .await
        .unwrap();
    // Not from the server.
    let other = bus.connect().await;
    let forged = SignalEmitter::new(&other, PATH).unwrap();
    Fake::action_invoked(&forged, 1, "done").await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    Fake::action_invoked(&server.emitter(), 1, "done")
        .await
        .unwrap();
    Fake::notification_closed(&server.emitter(), 1, 2)
        .await
        .unwrap();
    assert_eq!(
        s.feedback().await,
        Feedback::Action {
            serial: 1,
            key: "done".into()
        }
    );
    assert_eq!(s.feedback().await, Feedback::Closed(1));
}

/// Two alerts can have the same slot, and the engine may be ahead.
#[tokio::test(flavor = "current_thread")]
async fn reports_say_which_alert_of_a_slot_they_mean() {
    let bus = PrivateBus::start();
    let server = Server::start(&bus, PLASMA).await;
    let mut s = Sender::start(&bus).await;
    let second = |summary| Nudge {
        serial: 2,
        ..nudge(summary)
    };
    s.ops(vec![Op::Show(nudge("one"))]);
    s.ops(vec![Op::Show(second("two"))]);
    s.ops(vec![Op::Update(second("three"))]);
    server.wait_calls(4).await;
    // The first alert's id means nothing any more.
    for id in [1, 2] {
        Fake::action_invoked(&server.emitter(), id, "done")
            .await
            .unwrap();
        Fake::notification_closed(&server.emitter(), id, 2)
            .await
            .unwrap();
    }
    let key = "done".to_owned();
    assert_eq!(s.feedback().await, Feedback::Action { serial: 2, key });
    assert_eq!(s.feedback().await, Feedback::Closed(2));
}

#[tokio::test(flavor = "current_thread")]
async fn an_expired_notification_in_the_history_can_still_be_closed() {
    let bus = PrivateBus::start();
    let server = Server::start(&bus, PLASMA).await;
    let s = Sender::start(&bus).await;
    s.ops(vec![Op::Show(nudge("one"))]);
    server.wait_calls(1).await;
    Fake::notification_closed(&server.emitter(), 1, 1)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    s.ops(vec![Op::Close(Slot::Drift)]);
    assert_eq!(server.wait_calls(2).await[1], Call::Close(1));
}

#[tokio::test(flavor = "current_thread")]
async fn no_server_is_reported_as_undelivered() {
    let bus = PrivateBus::start();
    let mut s = Sender::start(&bus).await;
    s.ops(vec![Op::Show(nudge("one"))]);
    assert_eq!(s.feedback().await, Feedback::Undelivered(1));
    // Once there is one, it works.
    let server = Server::start(&bus, PLASMA).await;
    s.ops(vec![Op::Show(nudge("one"))]);
    server.wait_calls(1).await;
}

#[tokio::test(flavor = "current_thread")]
async fn one_inhibition_per_run_of_meetings() {
    let bus = PrivateBus::start();
    let server = Server::start(&bus, PLASMA).await;
    let s = Sender::start(&bus).await;
    s.dnd(Some("a"));
    s.dnd(Some("a"));
    s.dnd(Some("b"));
    s.dnd(None);
    s.dnd(None);
    assert_eq!(
        server.wait_calls(2).await,
        [Call::Inhibit(1), Call::UnInhibit(1)]
    );
}

/// Giving up on the answer would lose the cookie, and with it the only way
/// to end Do Not Disturb.
#[tokio::test(flavor = "current_thread")]
async fn an_inhibition_granted_late_is_still_released() {
    let bus = PrivateBus::start();
    let server = Server::start(&bus, PLASMA).await;
    let stall = Arc::new(tokio::sync::Notify::new());
    server.shared.lock().unwrap().stall = Some(stall.clone());
    let s = Sender::start(&bus).await;
    s.dnd(Some("a"));
    s.dnd(Some("b"));
    s.ops(vec![Op::Show(nudge("one"))]);
    // Notifications don't wait for it.
    server.wait_calls(1).await;
    s.ops(vec![Op::Close(Slot::Drift)]);
    server.wait_calls(2).await;
    stall.notify_one();
    assert_eq!(
        server.wait_calls(4).await[2..],
        [Call::Inhibit(2), Call::UnInhibit(2)]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn the_user_can_turn_dnd_off_for_a_meeting() {
    let bus = PrivateBus::start();
    let server = Server::start(&bus, PLASMA).await;
    let s = Sender::start(&bus).await;
    s.dnd(Some("a"));
    server.wait_calls(1).await;
    server.user_turns_dnd_off().await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    s.dnd(Some("a"));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(server.calls(), [Call::Inhibit(1)], "their choice holds");
    s.dnd(Some("b"));
    assert_eq!(server.wait_calls(2).await[1], Call::Inhibit(2));
}

#[tokio::test(flavor = "current_thread")]
async fn a_restarted_server_gets_the_inhibition_but_no_stale_ids() {
    let bus = PrivateBus::start();
    let server = Server::start(&bus, PLASMA).await;
    let mut s = Sender::start(&bus).await;
    let dnd = Some("a".to_owned());
    s.batches
        .send(Batch {
            ops: vec![Op::Show(nudge("one"))],
            dnd: dnd.clone(),
        })
        .unwrap();
    server.wait_calls(2).await;
    server.stop().await;
    assert_eq!(s.feedback().await, Feedback::Closed(1));
    let server = Server::start(&bus, PLASMA).await;
    s.batches
        .send(Batch {
            ops: vec![Op::Close(Slot::Drift), Op::Update(nudge("two"))],
            dnd,
        })
        .unwrap();
    assert_eq!(server.wait_calls(1).await, [Call::Inhibit(1)]);
}

#[tokio::test(flavor = "current_thread")]
async fn shutting_down_leaves_nothing_behind() {
    let bus = PrivateBus::start();
    let server = Server::start(&bus, PLASMA).await;
    let s = Sender::start(&bus).await;
    s.batches
        .send(Batch {
            ops: vec![Op::Show(nudge("one"))],
            dnd: Some("a".into()),
        })
        .unwrap();
    server.wait_calls(2).await;
    drop(s.batches);
    s.task.await.unwrap();
    assert_eq!(
        server.wait_calls(4).await[2..],
        [Call::Close(1), Call::UnInhibit(2)]
    );
}

/// The bus tells the server when the daemon's connection ends, however it
/// ends. Plasma releases the inhibition on that signal.
#[tokio::test(flavor = "current_thread")]
async fn a_dead_daemon_leaves_the_bus_under_the_name_that_inhibited() {
    use futures_util::StreamExt;
    let bus = PrivateBus::start();
    let server = Server::start(&bus, PLASMA).await;
    let s = Sender::start(&bus).await;
    s.dnd(Some("a"));
    server.wait_calls(1).await;
    let daemon = s.conn.unique_name().unwrap().to_string();
    let proxy = zbus::fdo::DBusProxy::new(&server.conn).await.unwrap();
    let mut gone = proxy
        .receive_name_owner_changed_with_args(&[(0, daemon.as_str())])
        .await
        .unwrap();
    // No goodbye: the task is killed and the socket closed.
    s.task.abort();
    let _ = s.task.await;
    s.conn.close().await.unwrap();
    let change = tokio::time::timeout(Duration::from_secs(5), gone.next())
        .await
        .expect("the bus reports it")
        .unwrap();
    assert!(change.args().unwrap().new_owner.is_none());
    assert_eq!(server.calls(), [Call::Inhibit(1)], "no UnInhibit was sent");
}

/// Engine, sender and server together: the alert's Done button completes the
/// task and takes the alert down.
#[tokio::test(flavor = "current_thread")]
async fn pressing_done_reaches_the_engine() {
    use thyme_engine::{Clock, Engine, EngineOptions};
    let bus = PrivateBus::start();
    let server = Server::start(&bus, PLASMA).await;
    let now: jiff::Timestamp = "2026-11-27T08:20:00Z".parse().unwrap();
    let cfg = "[general]\ntimezone = \"UTC\"\n[nudges]\ndrift = true\n";
    let cfg = thyme_model::config::Config::from_toml(cfg).unwrap();
    let opts = EngineOptions {
        demo: true,
        clock: Clock::Manual(Arc::new(Mutex::new(now))),
        ..EngineOptions::default()
    };
    let engine = Engine::new(cfg, opts, None).unwrap();
    engine.configure().await.unwrap();
    let conn = bus.connect().await;
    let (tx, feedback) = mpsc::unbounded_channel();
    let batches = engine.connect_nudges();
    let sender = tokio::spawn(run(conn, "test-icon".into(), batches, tx));
    tokio::spawn(thymed::notify::answer(engine.clone(), feedback));
    engine.set_locked(Some(false));
    engine.sync_now().await;
    let calls = server.wait_calls(1).await;
    let Call::Notify {
        id,
        summary,
        actions,
        ..
    } = &calls[0]
    else {
        panic!("{calls:?}");
    };
    assert_eq!(summary, "Morning stretch");
    assert_eq!(actions, &["done", "Done"], "it repeats: no Snooze");
    Fake::action_invoked(&server.emitter(), *id, "done")
        .await
        .unwrap();
    assert_eq!(server.wait_calls(2).await[1], Call::Close(*id));
    assert!(engine.today_json().contains("\"state\":\"done\""));
    engine.disconnect_nudges();
    sender.await.unwrap();
}
