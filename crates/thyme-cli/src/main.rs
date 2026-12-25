//! `thyme`: command-line client for `thymed`.

mod accounts;
mod render;

use std::io::Write;

use anyhow::{Context, Result, anyhow, bail};
use clap::{Parser, Subcommand};
use serde_json::Value;
use zbus::{Connection, proxy};

#[proxy(
    interface = "io.github.tahmidul612.Thyme.Agenda1",
    default_service = "io.github.tahmidul612.Thyme",
    default_path = "/io/github/tahmidul612/Thyme"
)]
trait Agenda {
    fn today(&self) -> zbus::Result<String>;
    fn ahead(&self, days: u32) -> zbus::Result<String>;
    fn complete(&self, task_id: &str) -> zbus::Result<bool>;
    fn snooze(&self, task_id: &str, preset: &str) -> zbus::Result<bool>;
    fn catch_up(&self) -> zbus::Result<u32>;
    fn move_overdue(&self) -> zbus::Result<u32>;
    fn reset_learning(&self) -> zbus::Result<bool>;
    fn refresh(&self) -> zbus::Result<()>;
}

#[proxy(
    interface = "io.github.tahmidul612.Thyme.Control1",
    default_service = "io.github.tahmidul612.Thyme",
    default_path = "/io/github/tahmidul612/Thyme"
)]
trait Control {
    fn set_lockscreen(&self, state: &str) -> zbus::Result<()>;
    fn set_lockscreen_at(&self, state: &str, at: &str) -> zbus::Result<()>;
    fn status(&self) -> zbus::Result<String>;
}

/// Thyme: your day at a glance.
#[derive(Debug, Parser)]
#[command(name = "thyme", version, about)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Today: next event, timeline, routine and ranked tasks.
    Today {
        /// Print the raw JSON.
        #[arg(long)]
        json: bool,
    },
    /// The next N days (1–7, default 3).
    Ahead {
        /// Days.
        #[arg(default_value_t = 3)]
        days: u32,
        /// Print the raw JSON.
        #[arg(long)]
        json: bool,
    },
    /// Complete a task by id or `#rank`.
    Done {
        /// Task id or `#N` from `thyme today`.
        task: String,
    },
    /// Snooze a task: later-today, tomorrow or next-week.
    Snooze {
        /// Task id or `#N`.
        task: String,
        /// Preset.
        preset: String,
    },
    /// Move every missed routine item to its next occurrence.
    Catchup,
    /// Move every overdue task that doesn't repeat to today.
    MoveOverdue,
    /// Control what the lock screen shows.
    Lockscreen {
        /// `on` or `off`.
        state: String,
        /// Do it once at the next HH:MM instead of now.
        #[arg(long, value_name = "HH:MM")]
        at: Option<String>,
    },
    /// Daemon, sync and lock-screen status.
    Status {
        /// Print the raw JSON.
        #[arg(long)]
        json: bool,
    },
    /// Sync now and reload the config.
    Refresh,
    /// The order learned from the tasks you complete and snooze. To turn it
    /// off, set `learn = false` under `[ranking]` in the config.
    Learning {
        #[command(subcommand)]
        cmd: LearningCmd,
    },
    /// Manage accounts (secrets go to the keyring).
    Account {
        #[command(subcommand)]
        cmd: accounts::AccountCmd,
    },
}

#[derive(Debug, Subcommand)]
enum LearningCmd {
    /// Forget what was learned and rank by the plain rules again.
    Reset,
}

async fn bus() -> Result<Connection> {
    Connection::session()
        .await
        .context("cannot connect to the session D-Bus (is DBUS_SESSION_BUS_ADDRESS set?)")
}

#[expect(clippy::needless_pass_by_value, reason = "used with map_err")]
fn unreachable_hint(e: zbus::Error) -> anyhow::Error {
    anyhow!(
        "cannot reach thymed: {e}\nhint: start it with `systemctl --user start thymed` or try `thymed --demo`"
    )
}

fn parse(json: &str) -> Result<Value> {
    serde_json::from_str(json).context("daemon returned invalid JSON")
}

/// Print to stdout. A reader that stops early (`thyme today | head -1`) is
/// not an error; `println!` would abort on it.
fn out(text: &str) -> Result<()> {
    let mut o = std::io::stdout().lock();
    match o.write_all(text.as_bytes()).and_then(|()| o.flush()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(e).context("writing output"),
        _ => Ok(()),
    }
}

/// Resolve `#N` to a task id using today's ranking.
async fn resolve(agenda: &AgendaProxy<'_>, task: &str) -> Result<String> {
    let Some(rank) = task.strip_prefix('#') else {
        return Ok(task.to_owned());
    };
    let rank: u64 = rank.parse().with_context(|| format!("bad rank {task:?}"))?;
    let v = parse(&agenda.today().await.map_err(unreachable_hint)?)?;
    v["ranked"]
        .as_array()
        .and_then(|a| a.iter().find(|r| r["rank"].as_u64() == Some(rank)))
        .and_then(|r| r["task_id"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("no task ranked #{rank} today"))
}

fn preset(p: &str) -> Result<&'static str> {
    Ok(match p.replace('-', "_").as_str() {
        "later_today" | "later" => "later_today",
        "tomorrow" => "tomorrow",
        "next_week" => "next_week",
        other => bail!("unknown preset {other:?}: use later-today, tomorrow or next-week"),
    })
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    if let Cmd::Account { cmd } = cli.cmd {
        return accounts::run(cmd).await;
    }
    let conn = bus().await?;
    let agenda = AgendaProxy::new(&conn).await?;
    let control = ControlProxy::new(&conn).await?;
    match cli.cmd {
        Cmd::Today { json } => {
            let s = agenda.today().await.map_err(unreachable_hint)?;
            if json {
                out(&format!("{s}\n"))?;
            } else {
                out(&render::today(&parse(&s)?))?;
            }
        }
        Cmd::Ahead { days, json } => {
            let s = agenda.ahead(days).await.map_err(unreachable_hint)?;
            if json {
                out(&format!("{s}\n"))?;
            } else {
                out(&render::ahead(&parse(&s)?))?;
            }
        }
        Cmd::Done { task } => {
            let id = resolve(&agenda, &task).await?;
            if !agenda.complete(&id).await.map_err(unreachable_hint)? {
                bail!(
                    "could not complete {id}: it may have changed since it was listed (check `thyme today`), or the sync failed (check `thyme status`)"
                );
            }
            println!("Done.");
        }
        Cmd::Snooze { task, preset: p } => {
            let p = preset(&p)?;
            let id = resolve(&agenda, &task).await?;
            if !agenda.snooze(&id, p).await.map_err(unreachable_hint)? {
                bail!(
                    "could not snooze {id}: it may repeat (repeating tasks can't be snoozed), have changed since it was listed (check `thyme today`), or the sync failed (check `thyme status`)"
                );
            }
            println!("Snoozed ({}).", p.replace('_', " "));
        }
        Cmd::Catchup => {
            let n = agenda.catch_up().await.map_err(unreachable_hint)?;
            println!(
                "Moved {n} missed routine item{} to the next occurrence.",
                if n == 1 { "" } else { "s" }
            );
        }
        Cmd::MoveOverdue => {
            let day = parse(&agenda.today().await.map_err(unreachable_hint)?)?;
            let wanted = day["overdue_movable"].as_u64().unwrap_or(0);
            let n = agenda.move_overdue().await.map_err(unreachable_hint)?;
            println!(
                "Moved {n} overdue task{} to today.",
                if n == 1 { "" } else { "s" }
            );
            let failed = wanted.saturating_sub(u64::from(n));
            if failed > 0 {
                bail!("{failed} could not be moved (see `thyme status`)");
            }
        }
        Cmd::Lockscreen { state, at } => {
            match &at {
                Some(at) => control.set_lockscreen_at(&state, at).await,
                None => control.set_lockscreen(&state).await,
            }
            .map_err(|e| match e {
                zbus::Error::MethodError(_, Some(msg), _) => anyhow!(msg),
                other => unreachable_hint(other),
            })?;
            match at {
                Some(at) => println!("Lock screen {state} at {at}."),
                None => println!("Lock screen {state}."),
            }
        }
        Cmd::Status { json } => {
            let s = control.status().await.map_err(unreachable_hint)?;
            if json {
                out(&format!("{s}\n"))?;
            } else {
                out(&render::status(&parse(&s)?))?;
            }
        }
        Cmd::Refresh => {
            agenda.refresh().await.map_err(unreachable_hint)?;
            println!("Refresh requested.");
        }
        Cmd::Learning {
            cmd: LearningCmd::Reset,
        } => {
            if !agenda.reset_learning().await.map_err(unreachable_hint)? {
                bail!(
                    "reset only until thymed restarts: the saved file could not be removed (see thymed's log)"
                );
            }
            println!("Learned ranking reset.");
        }
        Cmd::Account { .. } => {}
    }
    Ok(())
}

/// Ask a running daemon to reload; silent when it is not running.
pub(crate) async fn try_refresh() {
    let Ok(conn) = Connection::session().await else {
        return;
    };
    let Ok(agenda) = AgendaProxy::new(&conn).await else {
        return;
    };
    let _ = agenda.refresh().await;
}
