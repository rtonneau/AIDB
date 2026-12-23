use std::io::Read as _;
use std::path::PathBuf;

use anyhow::{Context as _, Result, bail, ensure};
use clap::{Args, Parser, Subcommand};

use aidb::event::{Change, Context, Event, NoteType};
use aidb::project::{self, Project};
use aidb::recall::{Hit, Scope};
use aidb::store::{Store, default_path};

/// Local project memory: history and decisions in one SQLite database.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Database file. The default is aidb/aidb.db in your local data folder.
    #[arg(long, global = true, env = "AIDB_PATH")]
    db: Option<PathBuf>,
    /// The project's folder.
    #[arg(short = 'C', long, global = true, default_value = ".")]
    dir: PathBuf,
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
        #[arg(required = true)]
        query: Vec<String>,
        /// Search all projects.
        #[arg(long)]
        all: bool,
        /// Most results to show of each sort.
        #[arg(long, default_value_t = 5)]
        limit: usize,
    },
    /// Show the project on one page.
    Overview,
    /// Add the git commits that are not recorded yet.
    Sync,
    /// Recalculate the state from the event log.
    Rebuild,
    /// Remove the text of an event for good, for example a secret.
    Purge {
        id: i64,
        /// Confirm that the text can't be recovered.
        #[arg(long)]
        yes: bool,
    },
    /// Show where the database is.
    Path,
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
        replaces: Option<i64>,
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
        id: i64,
        #[arg(long)]
        title: Option<String>,
        /// The new reason or details. Use - to read it from standard input.
        #[arg(long)]
        body: Option<String>,
        #[arg(long)]
        topic: Option<String>,
        /// Why it is corrected.
        #[arg(long, default_value = "")]
        reason: String,
    },
    /// Say that a decision or note no longer applies, with nothing in its place.
    Withdraw {
        id: i64,
        #[arg(long)]
        reason: String,
    },
    /// Say that one recorded decision replaces another.
    Replace {
        /// The old decision.
        id: i64,
        /// The decision that replaces it.
        #[arg(long, value_name = "ID")]
        by: i64,
        #[arg(long, default_value = "")]
        reason: String,
    },
    /// Settle a problem or a question.
    Resolve {
        id: i64,
        /// How it was settled.
        #[arg(long)]
        reason: String,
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
    /// A file that this is about. Can be repeated.
    #[arg(long = "path", value_name = "PATH")]
    paths: Vec<String>,
    /// The session that this belongs to.
    #[arg(long)]
    session: Option<String>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let path = match cli.db {
        Some(path) => path,
        None => default_path()?,
    };
    if let Cmd::Path = cli.command {
        println!("{}", path.display());
        return Ok(());
    }
    let mut store = Store::open(&path)?;
    match cli.command {
        Cmd::Record(record) => {
            let project = Project::find(&cli.dir)?.register(&mut store)?;
            let mut ctx = Context {
                project,
                commit: project::head(&cli.dir),
                ..Context::default()
            };
            let event = record.into_event(&mut ctx)?;
            let id = store.append(&ctx, &event)?;
            println!("Recorded #{id}");
            if let Event::Decision { replaces: None, .. } = event {
                let related = store.related(id, 3)?;
                if !related.is_empty() {
                    println!("Related decisions still in force:");
                    for r in &related {
                        println!("- #{} {}", r.id, r.title);
                    }
                    println!(
                        "If #{id} replaces one of them, run: aidb record replace <ID> --by {id}"
                    );
                }
            }
        }
        Cmd::Recall { query, all, limit } => {
            let query = query.join(" ");
            let project = if all {
                None
            } else {
                Some(Project::find(&cli.dir)?.register(&mut store)?)
            };
            let find = |scope| store.recall(project.as_deref(), &query, scope, limit);
            let (decisions, others) = (find(Scope::Decisions)?, find(Scope::Others)?);
            if decisions.is_empty() && others.is_empty() {
                println!("Nothing found. Try other words.");
            }
            print_hits("Decisions", &decisions, 600, all);
            print_hits("Other", &others, 200, all);
        }
        Cmd::Overview => {
            let project = Project::find(&cli.dir)?.register(&mut store)?;
            print!("{}", store.overview(&project)?);
        }
        Cmd::Sync => {
            let project = Project::find(&cli.dir)?.register(&mut store)?;
            let added = store.append_commits(&project, &project::commits(&cli.dir)?)?;
            println!("Added {added} commits");
        }
        Cmd::Rebuild => println!("Rebuilt from {} events", store.rebuild()?),
        Cmd::Purge { id, yes } => {
            ensure!(
                yes,
                "this can't be undone. Add --yes to remove the text of #{id}"
            );
            println!("Removed the text of {} events", store.purge(id)?);
        }
        Cmd::Path => unreachable!("handled above"),
    }
    Ok(())
}

impl Record {
    fn into_event(self, ctx: &mut Context) -> Result<Event> {
        let correction = |target, change, reason| Event::Correction {
            target,
            change,
            reason,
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
                replaces,
            },
            Self::Finding(note) => note.into_event(NoteType::Finding, ctx)?,
            Self::Problem(note) => note.into_event(NoteType::Problem, ctx)?,
            Self::Question(note) => note.into_event(NoteType::Question, ctx)?,
            Self::Amend {
                id,
                title,
                body,
                topic,
                reason,
            } => {
                let body = body.map(text).transpose()?;
                correction(id, Change::Amend { title, body, topic }, reason)
            }
            Self::Withdraw { id, reason } => correction(id, Change::Withdraw, reason),
            Self::Replace { id, by, reason } => correction(id, Change::ReplacedBy { by }, reason),
            Self::Resolve { id, reason } => correction(id, Change::Resolve, reason),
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

fn print_hits(heading: &str, hits: &[Hit], max_body: usize, show_project: bool) {
    if hits.is_empty() {
        return;
    }
    println!("## {heading}");
    for hit in hits {
        let status = match (&hit.replaced_by, &hit.status_note) {
            (Some((id, title)), _) => format!("REPLACED by #{id} {title}"),
            (None, Some(note)) if !note.is_empty() => format!("{}: {note}", hit.status),
            _ => hit.status.clone(),
        };
        println!("\n#{} {}", hit.id, hit.title);
        let mut facts = vec![hit.at[..10].to_owned(), hit.kind.clone(), status];
        facts.extend(hit.topic.iter().map(|t| format!("topic {t}")));
        if show_project {
            facts.push(hit.project.clone());
        }
        println!("  {}", facts.join(" | "));
        if !hit.body.is_empty() {
            let body: String = hit.body.chars().take(max_body).collect();
            let more = if hit.body.chars().count() > max_body {
                "..."
            } else {
                ""
            };
            println!("  {}{more}", body.trim_end().replace('\n', "\n  "));
        }
    }
    println!();
}
