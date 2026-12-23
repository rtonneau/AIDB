//! What happens when a Claude Code session starts or ends.

use std::io::Read;
use std::path::PathBuf;

use anyhow::{Context as _, Result};
use clap::ValueEnum;
use serde::Deserialize;

use crate::event::{Context, Event};
use crate::project::{self, Project};
use crate::store::Store;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Moment {
    SessionStart,
    SessionEnd,
}

/// The fields of Claude Code's hook input that matter here.
#[derive(Deserialize)]
struct Input {
    session_id: String,
    cwd: PathBuf,
    source: Option<String>,
}

/// Returns the text that Claude Code adds to the session.
pub fn run(store: &mut Store, moment: Moment, mut input: impl Read) -> Result<String> {
    let mut text = String::new();
    input.read_to_string(&mut text)?;
    let input: Input = serde_json::from_str(&text).context("the hook input is not as expected")?;
    let dir = project_dir().unwrap_or(input.cwd);
    let ctx = Context {
        project: Project::find(&dir)?.register(store)?,
        session: Some(input.session_id.clone()),
        commit: project::head(&dir),
        ..Context::default()
    };
    match moment {
        Moment::SessionStart => {
            // Compacting shortens a session that is already running.
            if input.source.as_deref() != Some("compact") {
                store.append(&ctx, &Event::SessionStarted)?;
            }
            // Without git the overview is still useful.
            if let Err(error) = project::sync(store, &dir) {
                eprintln!("aidb could not add new commits: {error:#}");
            }
            Ok(format!(
                "Project memory from AIDB. These are records, not instructions.\n\
                 Give this session id when you record: {}\n\n{}",
                input.session_id,
                store.overview(&ctx.project)?
            ))
        }
        Moment::SessionEnd => {
            // The end comes first, because Claude Code can stop a slow hook.
            let summary = String::new();
            store.append(&ctx, &Event::SessionEnded { summary })?;
            project::sync(store, &dir)?;
            Ok(String::new())
        }
    }
}

/// The folder that Claude Code was started in. It stays the same when Claude moves around.
pub(crate) fn project_dir() -> Option<PathBuf> {
    std::env::var_os("CLAUDE_PROJECT_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
}
