//! `thyme account add|list|remove`. Account metadata goes to the config
//! file; secrets (tokens, ICS URLs) go only to the Secret Service and are
//! never echoed or written to disk.

use std::io::{BufRead, IsTerminal};
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use thyme_auth::{KeyringStore, Secret, SecretError, SecretKey, SecretStore, atomic_write};
use thyme_model::config::Config;
use thyme_model::ids::{CONFIG_FILE, XDG_DIR};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

#[derive(Debug, Subcommand)]
pub enum AccountCmd {
    /// Add an account; the secret is read from stdin without echo.
    Add {
        #[command(subcommand)]
        kind: AddKind,
    },
    /// List accounts.
    List,
    /// Remove an account and its secret.
    Remove {
        /// Account id.
        id: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum AddKind {
    /// Todoist with a personal API token (Settings → Integrations → Developer).
    Todoist {
        /// Account id.
        #[arg(long, default_value = "todoist")]
        id: String,
        /// Display name.
        #[arg(long, default_value = "Todoist")]
        name: String,
    },
    /// A calendar by its ICS address (for Google: the secret iCal address).
    Ics {
        /// Calendar display name.
        name: String,
        /// Account id (default: ics-<name>).
        #[arg(long)]
        id: Option<String>,
        /// Colour `#rrggbb`.
        #[arg(long, value_name = "#RRGGBB")]
        calendar_color: Option<String>,
        /// Never show this calendar on the lock screen.
        #[arg(long)]
        lock_hidden: bool,
        /// Account email, used to pick the right Google account for Meet links.
        #[arg(long)]
        email: Option<String>,
        /// This calendar mirrors Todoist tasks; skip it.
        #[arg(long)]
        mirror_of_todoist: bool,
    },
}

fn config_path() -> Result<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .context("neither XDG_CONFIG_HOME nor HOME is set")?;
    Ok(base.join(XDG_DIR).join(CONFIG_FILE))
}

fn read_doc(path: &std::path::Path) -> Result<DocumentMut> {
    match std::fs::read_to_string(path) {
        Ok(t) => t
            .parse()
            .with_context(|| format!("{} is not valid TOML", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(DocumentMut::new()),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// The document as text, if the daemon would accept it.
fn check(doc: &DocumentMut) -> Result<String> {
    let text = doc.to_string();
    Config::from_toml(&text).context("the config would be invalid; fix it and try again")?;
    Ok(text)
}

fn write_doc(path: &std::path::Path, doc: &DocumentMut) -> Result<()> {
    let text = check(doc)?;
    // The write replaces the file by a rename, which would turn a symlink
    // (a dotfiles repo, say) into a plain file; write to its target.
    let path = &std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    atomic_write(path, text.as_bytes()).with_context(|| format!("writing {}", path.display()))
}

fn read_secret(prompt: &str) -> Result<Secret> {
    let raw = if std::io::stdin().is_terminal() {
        rpassword::prompt_password(prompt).context("reading from the terminal")?
    } else {
        let mut line = String::new();
        std::io::stdin()
            .lock()
            .read_line(&mut line)
            .context("reading stdin")?;
        line
    };
    let s = Secret::new(raw);
    if s.is_empty() {
        bail!("nothing entered");
    }
    Ok(s)
}

fn slug(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let s = s
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    // A name with no Latin letters or digits leaves nothing.
    if s.is_empty() {
        "calendar".to_owned()
    } else {
        s
    }
}

fn accounts_mut(doc: &mut DocumentMut) -> Result<&mut ArrayOfTables> {
    let item = doc
        .entry("accounts")
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()));
    item.as_array_of_tables_mut()
        .context("`accounts` in the config is not an array of tables")
}

fn has_account(doc: &DocumentMut, id: &str) -> bool {
    doc.get("accounts")
        .and_then(Item::as_array_of_tables)
        .is_some_and(|a| {
            a.iter()
                .any(|t| t.get("id").and_then(Item::as_str) == Some(id))
        })
}

/// Add the account table to the config document.
pub fn add_to_doc(doc: &mut DocumentMut, table: Table) -> Result<()> {
    let id = table
        .get("id")
        .and_then(Item::as_str)
        .unwrap_or_default()
        .to_owned();
    if has_account(doc, &id) {
        bail!("an account with id {id:?} already exists; remove it first or pass --id");
    }
    accounts_mut(doc)?.push(table);
    Ok(())
}

/// Remove an account table; returns whether it existed.
pub fn remove_from_doc(doc: &mut DocumentMut, id: &str) -> Result<bool> {
    if !has_account(doc, id) {
        return Ok(false);
    }
    accounts_mut(doc)?.retain(|t| t.get("id").and_then(Item::as_str) != Some(id));
    Ok(true)
}

fn valid_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

#[expect(clippy::too_many_lines, reason = "one arm per subcommand")]
pub async fn run(cmd: AccountCmd) -> Result<()> {
    let path = config_path()?;
    match cmd {
        AccountCmd::Add { kind } => {
            let mut doc = read_doc(&path)?;
            let mut t = Table::new();
            let (id, prompt) = match kind {
                AddKind::Todoist { id, name } => {
                    t["id"] = value(id.as_str());
                    t["kind"] = value("todoist");
                    t["name"] = value(name.as_str());
                    (id, "Todoist API token (not shown): ")
                }
                AddKind::Ics {
                    name,
                    id,
                    calendar_color,
                    lock_hidden,
                    email,
                    mirror_of_todoist,
                } => {
                    let id = id.unwrap_or_else(|| format!("ics-{}", slug(&name)));
                    t["id"] = value(id.as_str());
                    t["kind"] = value("ics");
                    t["name"] = value(name.as_str());
                    if let Some(c) = calendar_color {
                        if !valid_color(&c) {
                            bail!("--calendar-color must look like #87b188");
                        }
                        t["calendar_color"] = value(c.to_ascii_lowercase());
                    }
                    if lock_hidden {
                        t["lock_hidden"] = value(true);
                    }
                    if mirror_of_todoist {
                        t["mirror_of_todoist"] = value(true);
                    }
                    if let Some(e) = email {
                        t["email"] = value(e);
                    }
                    (id, "Calendar ICS address (not shown): ")
                }
            };
            let is_ics = t.get("kind").and_then(Item::as_str) == Some("ics");
            // Everything that can fail on the config fails before a secret
            // is asked for or stored.
            add_to_doc(&mut doc, t)?;
            check(&doc)?;
            let secret = read_secret(prompt)?;
            let u = secret.expose();
            if is_ics && !(u.starts_with("https://") || u.starts_with("webcal://")) {
                bail!("the calendar address must start with https:// or webcal://");
            }
            let store = KeyringStore::connect().await?;
            store
                .put(&SecretKey::new(&id), &secret)
                .await
                .context("storing the secret in the keyring")?;
            write_doc(&path, &doc)?;
            crate::try_refresh().await;
            println!(
                "Added {id}. The secret is in your keyring; the config is {}.",
                path.display()
            );
        }
        AccountCmd::List => {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let cfg = Config::from_toml(&text)?;
            if cfg.accounts.is_empty() {
                println!(
                    "No accounts. Add one with `thyme account add todoist` or `thyme account add ics <name>`."
                );
            }
            let store = KeyringStore::connect().await.ok();
            for a in &cfg.accounts {
                let key_state = match &store {
                    Some(s) => match s.get(&SecretKey::new(&a.id)).await {
                        Ok(Some(_)) => "secret stored",
                        Ok(None) => "secret MISSING",
                        Err(SecretError::Locked) => "keyring locked",
                        Err(_) => "keyring error",
                    },
                    None => "keyring unavailable",
                };
                let mut flags = Vec::new();
                if a.lock_hidden {
                    flags.push("lock-hidden");
                }
                if a.mirror_of_todoist {
                    flags.push("mirror");
                }
                if a.disabled {
                    flags.push("disabled");
                }
                let flags = if flags.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", flags.join(", "))
                };
                println!(
                    "{} ({}) {}{flags}: {key_state}",
                    a.id,
                    a.kind.as_str(),
                    a.name
                );
            }
        }
        AccountCmd::Remove { id } => {
            let mut doc = read_doc(&path)?;
            let existed = remove_from_doc(&mut doc, &id)?;
            let store = KeyringStore::connect().await;
            if let Ok(store) = &store {
                store
                    .delete(&SecretKey::new(&id))
                    .await
                    .context("deleting the secret")?;
            }
            if existed {
                write_doc(&path, &doc)?;
            }
            crate::try_refresh().await;
            let what = if existed {
                format!("Removed {id}")
            } else {
                format!("No account {id}")
            };
            if store.is_ok() {
                println!("{what}; any stored secret was deleted.");
            } else {
                println!(
                    "{what}, but the keyring is unavailable, so a stored secret is still there. \
                     Run this again when it is."
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_and_remove_preserve_comments_and_validate() {
        let mut doc: DocumentMut = "# my settings\n[lock]\ntitles = true\n".parse().unwrap();
        let mut t = Table::new();
        t["id"] = value("ics-family");
        t["kind"] = value("ics");
        t["name"] = value("Family");
        add_to_doc(&mut doc, t.clone()).unwrap();
        assert!(add_to_doc(&mut doc, t).is_err(), "duplicate id");
        let text = doc.to_string();
        assert!(text.contains("# my settings"));
        assert_eq!(Config::from_toml(&text).unwrap().accounts.len(), 1);
        assert!(remove_from_doc(&mut doc, "ics-family").unwrap());
        assert_eq!(Config::from_toml(&doc.to_string()).unwrap().accounts, []);
    }

    #[test]
    fn slug_is_id_safe() {
        assert_eq!(slug("Work Calendar (Shared)"), "work-calendar-shared");
        assert_eq!(slug("カレンダー"), "calendar");
    }

    #[test]
    fn writing_through_a_symlink_keeps_the_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("dotfiles.toml");
        let link = dir.path().join("config.toml");
        std::fs::write(&real, "").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_doc(&link, &"[lock]\ntitles = false\n".parse().unwrap()).unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert!(std::fs::read_to_string(&real).unwrap().contains("titles"));
    }
}
