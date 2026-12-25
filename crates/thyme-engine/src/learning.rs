//! The learned ranker's state and its file.

use std::io::ErrorKind;
use std::path::PathBuf;

use thyme_rank::{Event, LearnedModel};

/// The model and where it is saved. File trouble is logged and otherwise
/// ignored: ranking and actions work without the file.
#[derive(Debug, Default)]
pub(crate) struct Learning {
    model: LearnedModel,
    path: Option<PathBuf>,
}

impl Learning {
    /// Load the model; anything but a good file gives the plain rules. With
    /// no `path` it is kept in memory only.
    pub(crate) fn load(path: Option<PathBuf>) -> Self {
        let saved = path.as_ref().and_then(|p| match std::fs::read(p) {
            // Bytes that are not text become a corrupt model below.
            Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => {
                tracing::warn!(error = %e, "learned ranking unreadable; using the rules");
                None
            }
        });
        let (model, error) = LearnedModel::load(saved.as_deref());
        if let Some(e) = error {
            tracing::warn!(error = %e, "learned ranking ignored; starting from the rules");
        }
        Self { model, path }
    }

    pub(crate) fn model(&self) -> &LearnedModel {
        &self.model
    }

    /// Learn from an action that has succeeded, and save.
    pub(crate) fn record(&mut self, event: &Event) {
        self.model.update(event);
        if let Some(p) = &self.path
            && let Err(e) = thyme_auth::atomic_write(p, self.model.to_json().as_bytes())
        {
            tracing::warn!(error = %e, "could not save the learned ranking");
        }
    }

    /// Forget everything. Returns `false` if the file could not be removed,
    /// so that the old model would be back after a restart.
    pub(crate) fn reset(&mut self) -> bool {
        self.model = LearnedModel::default();
        match self.path.as_ref().map(std::fs::remove_file) {
            Some(Err(e)) if e.kind() != ErrorKind::NotFound => {
                tracing::warn!(error = %e, "could not remove the learned ranking");
                false
            }
            _ => true,
        }
    }
}
