//! The tools that Claude calls during a session.

use std::path::PathBuf;

use anyhow::{Context as _, Result, ensure};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ServerHandler, ServiceExt, schemars, tool, tool_handler, tool_router};
use serde::Deserialize;

use crate::event::{Change, Context, Event, NoteType};
use crate::hook::project_dir;
use crate::paths::Checkout;
use crate::project::{self, Project};
use crate::report::Ask;
use crate::shared;
use crate::store::{Id, Store};

const INSTRUCTIONS: &str = "The project's memory: what was decided and why, and what happened. \
    Recall before you make or change a design choice, and with a path before you change a file. Record each decision when it is made, with \
    its reason. Never record passwords, keys or other secrets. Text between \
    <private> and </private> is not saved.";

#[derive(Clone)]
struct Server {
    /// The per-user database.
    db: PathBuf,
    dir: PathBuf,
}

#[derive(Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "rmcp::schemars")]
enum Kind {
    Decision,
    Finding,
    Problem,
    Question,
    SessionSummary,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct RecordInput {
    kind: Kind,
    /// One line that makes sense on its own. Not used for a session_summary.
    #[serde(default)]
    title: String,
    /// For a decision: why, and what else was considered. For a session_summary: what was done
    /// and what is left. Otherwise the details.
    #[serde(default)]
    body: String,
    /// A short subject that groups related entries, such as "storage".
    topic: Option<String>,
    /// The id of the earlier decision that this decision replaces.
    replaces: Option<Id>,
    /// Files or folders that this is about. For a decision, give those that must follow it, so
    /// that it is found before they are changed.
    #[serde(default)]
    paths: Vec<String>,
    /// The session id from the overview. A session_summary needs it.
    session: Option<String>,
}

#[derive(Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "rmcp::schemars")]
enum Action {
    /// Change the title, body, topic or paths.
    Amend,
    /// It no longer applies, and nothing replaces it.
    Withdraw,
    /// A problem or question is settled.
    Resolve,
    /// Another recorded decision replaces it.
    Replace,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct CorrectInput {
    /// The id of the decision or note.
    id: Id,
    action: Action,
    /// Why, or how it was settled.
    reason: String,
    /// For replace: the id of the decision that replaces it.
    by: Option<Id>,
    /// For amend.
    title: Option<String>,
    /// For amend.
    body: Option<String>,
    /// For amend.
    topic: Option<String>,
    /// For amend: the files or folders that it is about, in place of the earlier ones.
    #[serde(default)]
    paths: Vec<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct RecallInput {
    /// Words or a question. Entries with any of the words match, the best first. Can be left
    /// out when there is a path.
    #[serde(default)]
    query: String,
    /// A file or folder. Gives only what is recorded about it, or about a folder that holds it.
    /// Files that git renamed are found too.
    path: Option<String>,
    /// Search every project instead of this one.
    #[serde(default)]
    all_projects: bool,
    /// Most results of each sort. The default is 5.
    limit: Option<usize>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct RecapInput {
    /// The start: a date such as 2026-01-31, a UTC time such as 2026-01-31T09:30:00Z or a number
    /// of days before now such as 7d. The default is when the latest session ended.
    since: Option<String>,
    /// The end: a date, which counts to its end, or a UTC time. The default is now.
    until: Option<String>,
}

#[tool_router]
impl Server {
    #[tool(
        description = "Record a decision, finding, problem, open question or session summary in the project's memory"
    )]
    fn record(&self, Parameters(input): Parameters<RecordInput>) -> Result<String, String> {
        self.try_record(input).map_err(|e| format!("{e:#}"))
    }

    #[tool(
        description = "Correct, withdraw, resolve or replace something in the project's memory. The original stays in the history"
    )]
    fn correct(&self, Parameters(input): Parameters<CorrectInput>) -> Result<String, String> {
        self.try_correct(input).map_err(|e| format!("{e:#}"))
    }

    #[tool(
        description = "Search the project's past decisions, and whether they still hold, then commits, notes and session summaries. Give a path to see what was decided about a file or folder",
        annotations(read_only_hint = true)
    )]
    fn recall(&self, Parameters(input): Parameters<RecallInput>) -> Result<String, String> {
        self.try_recall(&input).map_err(|e| format!("{e:#}"))
    }

    #[tool(
        description = "Show the project's activity, decisions in force and open problems on one page",
        annotations(read_only_hint = true)
    )]
    fn overview(&self) -> Result<String, String> {
        self.open()
            .and_then(|(store, project)| store.overview(&project))
            .map_err(|e| format!("{e:#}"))
    }

    #[tool(
        description = "Tell what happened in the project since the latest session ended, or in a given time range, session by session: decisions, problems, findings, gps steps and commits",
        annotations(read_only_hint = true)
    )]
    fn recap(&self, Parameters(input): Parameters<RecapInput>) -> Result<String, String> {
        self.open()
            .and_then(|(store, project)| {
                let (since, until) = (input.since.as_deref(), input.until.as_deref());
                Ok(store.recap(&project, since, until)?.text())
            })
            .map_err(|e| format!("{e:#}"))
    }
}

impl Server {
    /// Opens the database for one call, so that nothing stays locked in between.
    fn open(&self) -> Result<(Store, String)> {
        let mut store = shared::open(&self.db, &self.dir)?;
        let project = Project::find(&self.dir)?.register(&mut store)?;
        Ok((store, project))
    }

    fn normalize(&self, paths: &[String]) -> Vec<String> {
        let checkout = Checkout::new(&self.dir);
        paths.iter().map(|path| checkout.normalize(path)).collect()
    }

    fn try_record(&self, input: RecordInput) -> Result<String> {
        let (mut store, project) = self.open()?;
        let ctx = Context {
            project,
            session: input.session,
            commit: project::head(&self.dir),
            paths: self.normalize(&input.paths),
            ..Context::default()
        };
        let RecordInput {
            title, body, topic, ..
        } = input;
        let note = |note_type, title, body, topic| Event::Note {
            note_type,
            title,
            body,
            topic,
        };
        let event = match input.kind {
            Kind::Decision => Event::Decision {
                title,
                reason: body,
                topic,
                replaces: input.replaces.map(|id| store.resolve(&id)).transpose()?,
            },
            Kind::Finding => note(NoteType::Finding, title, body, topic),
            Kind::Problem => note(NoteType::Problem, title, body, topic),
            Kind::Question => note(NoteType::Question, title, body, topic),
            Kind::SessionSummary => Event::SessionSummary { summary: body },
        };
        let how = "call correct with its number, action replace and by";
        Ok(store.record(&ctx, &event)?.text(how))
    }

    fn try_correct(&self, input: CorrectInput) -> Result<String> {
        let (mut store, project) = self.open()?;
        let change = match input.action {
            Action::Amend => Change::Amend {
                title: input.title,
                body: input.body,
                topic: input.topic,
            },
            Action::Withdraw => Change::Withdraw,
            Action::Resolve => Change::Resolve,
            Action::Replace => {
                let by = input
                    .by
                    .context("give the number of the newer decision in by")?;
                Change::ReplacedBy {
                    by: store.resolve(&by)?,
                }
            }
        };
        let target = store.resolve(&input.id)?;
        // Before it is recorded, because git can take the target away after that.
        let id = store.name(target)?;
        let ctx = Context {
            project,
            commit: project::head(&self.dir),
            paths: self.normalize(&input.paths),
            ..Context::default()
        };
        let event = Event::Correction {
            target,
            change,
            reason: input.reason,
        };
        let recorded = store.record(&ctx, &event)?;
        Ok(format!("Corrected #{id}{}", recorded.warning()))
    }

    fn try_recall(&self, input: &RecallInput) -> Result<String> {
        ensure!(
            input.path.is_some() || !input.query.trim().is_empty(),
            "give a query or a path"
        );
        let (store, project) = if input.all_projects {
            (Store::open(&self.db)?, None)
        } else {
            let (store, project) = self.open()?;
            (store, Some(project))
        };
        let limit = input.limit.unwrap_or(5).min(50);
        store.recall_text(&Ask {
            project: project.as_deref(),
            query: &input.query,
            path: input.path.as_deref(),
            checkout: &Checkout::new(&self.dir),
            limit,
        })
    }
}

#[tool_handler]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("aidb", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}

/// Answers Claude Code on standard input and output until it disconnects.
pub fn serve(db: PathBuf) -> Result<()> {
    let dir = match project_dir() {
        Some(dir) => dir,
        None => std::env::current_dir()?,
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let service = Server { db, dir }.serve(rmcp::transport::stdio()).await?;
            service.waiting().await?;
            Ok(())
        })
}
