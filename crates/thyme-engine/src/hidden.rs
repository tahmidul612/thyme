//! Which projects `lock.hidden_projects` has matched. The list holds names,
//! and a project can be renamed; a hidden one has to stay hidden.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use thyme_model::Task;
use thyme_model::views::RenamedProject;

type Account = String;
type ProjectId = String;

/// Project ids that matched a hidden name, with the names they matched.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct HiddenProjects(BTreeMap<Account, BTreeMap<ProjectId, BTreeSet<String>>>);

/// The current name of every project by id, per account.
pub(crate) type ProjectNames = HashMap<Account, HashMap<ProjectId, String>>;

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

pub(crate) fn is_listed(hidden: &[String], name: &str) -> bool {
    hidden.iter().any(|h| same(h, name))
}

impl HiddenProjects {
    /// Bring this in line with the config and the current names: forget what
    /// matched a name that is no longer listed, and remember every project
    /// that matches now. Returns whether anything changed.
    pub(crate) fn update(&mut self, hidden: &[String], names: &ProjectNames) -> bool {
        let before = self.clone();
        for projects in self.0.values_mut() {
            for matched in projects.values_mut() {
                matched.retain(|m| is_listed(hidden, m));
            }
            projects.retain(|_, matched| !matched.is_empty());
        }
        self.0.retain(|_, projects| !projects.is_empty());
        for (account, projects) in names {
            for (id, name) in projects {
                if let Some(h) = hidden.iter().find(|h| same(h, name)) {
                    let known = self.0.entry(account.clone()).or_default();
                    known.entry(id.clone()).or_default().insert(h.clone());
                }
            }
        }
        *self != before
    }

    /// Whether the task's project has matched a hidden name.
    pub(crate) fn contains(&self, t: &Task) -> bool {
        let known = |id| self.0.get(&t.account).is_some_and(|p| p.contains_key(id));
        t.project_id.as_ref().is_some_and(known)
    }

    /// Projects that are hidden only because we remember them.
    pub(crate) fn renamed(&self, hidden: &[String], names: &ProjectNames) -> Vec<RenamedProject> {
        let mut out = Vec::new();
        for (account, projects) in &self.0 {
            for (id, matched) in projects {
                let name = names.get(account).and_then(|n| n.get(id));
                let Some(name) = name.filter(|n| !is_listed(hidden, n)) else {
                    continue;
                };
                out.extend(matched.iter().map(|m| RenamedProject {
                    hidden_as: m.clone(),
                    name: name.clone(),
                }));
            }
        }
        out
    }
}
