use std::io::Read as _;
use std::path::PathBuf;

use anyhow::{Context as _, Result, bail, ensure};
use clap::{Args, Parser, Subcommand};
use serde::Serialize;

use aidb::event::{Change, Context, Event, NoteType};
use aidb::paths::Checkout;
use aidb::project::{self, Project};
use aidb::report::{Ask, to_json};
use aidb::store::{Id, Store, default_path};
use aidb::{gps, hook, init, mcp, shared, specs};

/// Local project memory: history and decisions in one SQLite database.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Per-user database file. The default is aidb/aidb.db in your local data folder. A project
    /// with a repo database uses that one instead.
    #[arg(long, global = true, env = "AIDB_PATH")]
    db: Option<PathBuf>,
    /// The project's folder.
    #[arg(short = 'C', long, global = true, default_value = ".")]
    dir: PathBuf,
    /// Print one JSON object, for scripts. Only for record, recall, sync, overview, recap and gps specs.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Record a decision, a note, a correction or a session.
    #[command(subcommand)]
    Record(Record),
    /// Search past decisions, then everything else.
    Recall {
        #[arg(required_unless_present = "path")]
        query: Vec<String>,
        /// Only what is about this file or folder, or a folder that holds it.
        #[arg(long, conflicts_with = "all")]
        path: Option<String>,
        /// Search all projects.
        #[arg(long)]
        all: bool,
        /// Most results to show of each sort.
        #[arg(long, default_value_t = 5)]
        limit: usize,
    },
    /// Show the project on one page.
    Overview,
    /// Tell what happened since the latest session ended, session by session.
    Recap {
        /// The start: a date, a UTC time or a number of days before now, such as 7d.
        #[arg(long)]
        since: Option<String>,
        /// The end: a date, which counts to its end, or a UTC time. The default is now.
        #[arg(long)]
        until: Option<String>,
    },
    /// Keep what gps does with the project's memory.
    #[command(subcommand)]
    Gps(Gps),
    /// Add the git commits that are not recorded yet.
    Sync,
    /// Recalculate the state from the event log.
    Rebuild,
    /// Combine the event files of the repo database into one. It works on the default branch only,
    /// and leaves the commit to you.
    Compact,
    /// Remove the text of an event for good, for example a secret.
    Purge {
        id: Id,
        /// Confirm that the text can't be recovered.
        #[arg(long)]
        yes: bool,
    },
    /// Show where the database is.
    Path,
    /// Connect this project to Claude Code.
    Init {
        /// Take out everything that init added. The recorded history stays.
        #[arg(long)]
        undo: bool,
        /// Also keep this project's memory in its git repository, in event files under
        /// .work/aidb/events, and copy its history there.
        #[arg(long, conflicts_with = "undo")]
        repo: bool,
    },
    /// Offer the tools to Claude Code. Claude Code runs this itself.
    #[command(hide = true)]
    Mcp,
    /// Handle a Claude Code event. Claude Code runs this itself.
    #[command(hide = true)]
    Hook { event: hook::Moment },
}

#[derive(Subcommand)]
enum Gps {
    /// Store one gps step, given as JSON on standard input. See docs/gps.md.
    Record,
    /// Add the steps of the gps sessions in .work/sessions that are not stored yet.
    Import,
    /// Make the stored requirements equal to the living specs, given as JSON on standard input.
    /// See docs/gps.md.
    RecordSpecs,
    /// Show the stored living specs: the capabilities, or one with its requirements.
    Specs { capability: Option<String> },
}

/// What `sync --json` prints.
#[derive(Serialize)]
struct Synced {
    project: String,
    added: usize,
}

#[derive(Subcommand)]
enum Record {
    /// A decision and why it was made.
    Decision {
        title: String,
        /// Why. Use - to read it from standard input.
        #[arg(long)]
        reason: String,
        /// The earlier decision that this one replaces.
        #[arg(long, value_name = "ID")]
        replaces: Option<Id>,
        #[command(flatten)]
        about: About,
    },
    /// Something found out during the work.
    Finding(Note),
    /// A problem that is still there.
    Problem(Note),
    /// A question that is still open.
    Question(Note),
    /// Change the text of a decision or note.
    Amend {
        id: Id,
        #[arg(long)]
        title: Option<String>,
        /// The new reason or details. Use - to read it from standard input.
        #[arg(long)]
        body: Option<String>,
        #[arg(long)]
        topic: Option<String>,
        /// A file that it is about. Can be repeated. Takes the place of the earlier files.
        #[arg(long = "path", value_name = "PATH")]
        paths: Vec<String>,
        /// Why it is corrected.
        #[arg(long, default_value = "")]
        reason: String,
    },
    /// Say that a decision or note no longer applies, with nothing in its place.
    Withdraw {
        id: Id,
        #[arg(long)]
        reason: String,
    },
    /// Say that one recorded decision replaces another.
    Replace {
        /// The old decision.
        id: Id,
        /// The decision that replaces it.
        #[arg(long, value_name = "ID")]
        by: Id,
        #[arg(long, default_value = "")]
        reason: String,
    },
    /// Settle a problem or a question.
    Resolve {
        id: Id,
        /// How it was settled.
        #[arg(long)]
        reason: String,
    },
    /// What was done in a session so far. The last one counts.
    Summary {
        /// Use - to read it from standard input.
        summary: String,
        #[arg(long)]
        session: String,
    },
    /// The start of a session.
    SessionStart {
        #[arg(long)]
        session: String,
    },
    /// The end of a session.
    SessionEnd {
        #[arg(long)]
        session: String,
        /// What was done. Use - to read it from standard input.
        #[arg(long, default_value = "")]
        summary: String,
    },
}

#[derive(Args)]
struct Note {
    title: String,
    /// The details. Use - to read them from standard input.
    #[arg(long, default_value = "")]
    body: String,
    #[command(flatten)]
    about: About,
}

#[derive(Args)]
struct About {
    /// A subject that groups related entries, such as "storage".
    #[arg(long)]
    topic: Option<String>,
    /// A file or folder that this is about. Can be repeated.
    #[arg(long = "path", value_name = "PATH")]
    paths: Vec<String>,
    /// The session that this belongs to.
    #[arg(long)]
    session: Option<String>,
}

fn main() -> Result<()> {
    let cli = Cli::try_parse().unwrap_or_else(|error| {
        // Claude Code takes exit code 2 from a hook as an order to block the prompt.
        if std::env::args().nth(1).as_deref() == Some("hook") {
            let _ = error.print();
            std::process::exit(1);
        }
        error.exit()
    });
    // Before anything is opened or changed.
    ensure!(
        !cli.json
            || matches!(
                cli.command,
                Cmd::Record(_)
                    | Cmd::Recall { .. }
                    | Cmd::Sync
                    | Cmd::Overview
                    | Cmd::Recap { .. }
                    | Cmd::Gps(Gps::Specs { .. })
            ),
        "--json works with record, recall, sync, overview, recap and gps specs"
    );
    let path = match cli.db {
        Some(path) => path,
        None => default_path()?,
    };
    if let Cmd::Path = cli.command {
        println!("{}", shared::local_path(&cli.dir).unwrap_or(path).display());
        return Ok(());
    }
    match cli.command {
        Cmd::Init { undo: true, .. } => return init::undo(&cli.dir),
        // Before anything is opened: the per-user database stays as it is.
        Cmd::Init { repo: true, .. } => return init::repo(&cli.dir, &path),
        Cmd::Mcp => return mcp::serve(path),
        Cmd::Compact => {
            println!("{}", shared::compact(&path, &cli.dir)?);
            return Ok(());
        }
        Cmd::Gps(Gps::Record) => {
            println!("{}", gps::record(&path, &cli.dir, &text("-".into())?)?);
            return Ok(());
        }
        Cmd::Gps(Gps::RecordSpecs) => {
            println!("{}", specs::record(&path, &cli.dir, &text("-".into())?)?);
            return Ok(());
        }
        Cmd::Gps(Gps::Import) => {
            let mut store = shared::open(&path, &cli.dir)?;
            println!("{}", gps::import(&mut store, &cli.dir)?.text());
            return Ok(());
        }
        Cmd::Hook { event } => {
            print!("{}", hook::run(&path, event, std::io::stdin())?);
            return Ok(());
        }
        _ => {}
    }
    // Only the per-user database holds more than one project.
    let mut store = if let Cmd::Recall { all: true, .. } = cli.command {
        Store::open(&path)?
    } else {
        shared::open(&path, &cli.dir)?
    };
    match cli.command {
        Cmd::Record(record) => {
            let project = Project::find(&cli.dir)?.register(&mut store)?;
            let mut ctx = Context {
                project,
                commit: project::head(&cli.dir),
                ..Context::default()
            };
            let event = record.into_event(&store, &mut ctx)?;
            let checkout = Checkout::new(&cli.dir);
            for path in &mut ctx.paths {
                *path = checkout.normalize(path);
            }
            let recorded = store.record(&ctx, &event)?;
            if cli.json {
                println!("{}", to_json(&recorded)?);
            } else {
                println!("{}", recorded.text("run: aidb record replace <ID> --by"));
            }
        }
        Cmd::Recall {
            query,
            path,
            all,
            limit,
        } => {
            let query = query.join(" ");
            let project = if all {
                None
            } else {
                Some(Project::find(&cli.dir)?.register(&mut store)?)
            };
            let ask = Ask {
                project: project.as_deref(),
                query: &query,
                path: path.as_deref(),
                checkout: &Checkout::new(&cli.dir),
                limit,
            };
            if cli.json {
                println!("{}", to_json(&store.recall_data(&ask)?)?);
            } else {
                println!("{}", store.recall_text(&ask)?);
            }
        }
        Cmd::Overview => {
            let project = Project::find(&cli.dir)?.register(&mut store)?;
            if cli.json {
                println!("{}", to_json(&store.overview_data(&project)?)?);
            } else {
                print!("{}", store.overview(&project)?);
            }
        }
        Cmd::Recap { since, until } => {
            let project = Project::find(&cli.dir)?.register(&mut store)?;
            let recap = store.recap(&project, since.as_deref(), until.as_deref())?;
            if cli.json {
                println!("{}", to_json(&recap)?);
            } else {
                print!("{}", recap.text());
            }
        }
        Cmd::Gps(Gps::Specs { capability }) => {
            let project = Project::find(&cli.dir)?.register(&mut store)?;
            match capability {
                Some(capability) => {
                    let shown = store.capability(&project, &capability)?;
                    if cli.json {
                        println!("{}", to_json(&shown)?);
                    } else {
                        println!("{}", shown.text());
                    }
                }
                None => {
                    let listed = store.capabilities(&project)?;
                    if cli.json {
                        println!("{}", to_json(&listed)?);
                    } else {
                        println!("{}", listed.text());
                    }
                }
            }
        }
        Cmd::Sync => {
            let (project, added) = project::sync(&mut store, &cli.dir)?;
            if cli.json {
                println!("{}", to_json(&Synced { project, added })?);
            } else {
                println!("Added {added} commits");
            }
        }
        Cmd::Rebuild => println!("Rebuilt from {} events", store.rebuild()?),
        Cmd::Purge { id, yes } => {
            let id = store.resolve(&id)?;
            ensure!(
                yes,
                "this can't be undone. Add --yes to remove the text of #{}",
                store.name(id)?
            );
            println!("Removed the text of {} events", store.purge(id)?);
            for backup in store.remove_backups()? {
                println!(
                    "Deleted {}, the copy from before a schema upgrade, which can hold the text",
                    backup.display()
                );
            }
            if shared::local_path(&cli.dir).is_some() {
                println!(
                    "Commit .work/aidb/events to share this. The git history still holds the \
                     text if it was committed before, here and in every clone"
                );
            }
        }
        Cmd::Init { .. } => {
            init::init(&cli.dir)?;
            let (_, added) = project::sync(&mut store, &cli.dir)?;
            println!("Added {added} commits to the history");
        }
        Cmd::Path | Cmd::Mcp | Cmd::Compact | Cmd::Gps(_) | Cmd::Hook { .. } => {
            unreachable!("handled above")
        }
    }
    Ok(())
}

impl Record {
    fn into_event(self, store: &Store, ctx: &mut Context) -> Result<Event> {
        let correction = |target: Id, change, reason| -> Result<Event> {
            Ok(Event::Correction {
                target: store.resolve(&target)?,
                change,
                reason,
            })
        };
        Ok(match self {
            Self::Decision {
                title,
                reason,
                replaces,
                about,
            } => Event::Decision {
                title,
                reason: text(reason)?,
                topic: about.apply(ctx),
                replaces: replaces.map(|id| store.resolve(&id)).transpose()?,
            },
            Self::Finding(note) => note.into_event(NoteType::Finding, ctx)?,
            Self::Problem(note) => note.into_event(NoteType::Problem, ctx)?,
            Self::Question(note) => note.into_event(NoteType::Question, ctx)?,
            Self::Amend {
                id,
                title,
                body,
                topic,
                paths,
                reason,
            } => {
                ctx.paths = paths;
                let body = body.map(text).transpose()?;
                correction(id, Change::Amend { title, body, topic }, reason)?
            }
            Self::Withdraw { id, reason } => correction(id, Change::Withdraw, reason)?,
            Self::Replace { id, by, reason } => {
                let by = store.resolve(&by)?;
                correction(id, Change::ReplacedBy { by }, reason)?
            }
            Self::Resolve { id, reason } => correction(id, Change::Resolve, reason)?,
            Self::Summary { summary, session } => {
                ctx.session = Some(session);
                Event::SessionSummary {
                    summary: text(summary)?,
                }
            }
            Self::SessionStart { session } => {
                ctx.session = Some(session);
                Event::SessionStarted
            }
            Self::SessionEnd { session, summary } => {
                ctx.session = Some(session);
                Event::SessionEnded {
                    summary: text(summary)?,
                }
            }
        })
    }
}

impl Note {
    fn into_event(self, note_type: NoteType, ctx: &mut Context) -> Result<Event> {
        Ok(Event::Note {
            note_type,
            title: self.title,
            body: text(self.body)?,
            topic: self.about.apply(ctx),
        })
    }
}

impl About {
    fn apply(self, ctx: &mut Context) -> Option<String> {
        ctx.paths = self.paths;
        ctx.session = self.session;
        self.topic
    }
}

/// Reads standard input when the argument is "-".
fn text(arg: String) -> Result<String> {
    if arg != "-" {
        return Ok(arg);
    }
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .context("standard input is not valid text")?;
    if text.trim().is_empty() {
        bail!("standard input is empty");
    }
    Ok(text.trim().to_owned())
}
