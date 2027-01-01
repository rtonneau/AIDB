//! The answers that the command line and the Claude Code tools share.

use std::collections::HashMap;
use std::fmt::Write as _;

use anyhow::{Result, ensure};
use serde::Serialize;

use crate::event::{Context, Event};
use crate::paths::{Checkout, Missing, ends_with, touches};
use crate::recall::{Hit, Scope};
use crate::store::{Related, Store};

/// What recording an event led to.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recorded {
    pub id: String,
    /// Some text was marked private or looks like a secret, and was left out.
    pub hidden: bool,
    /// A text in an event file names the checkout or the home folder.
    pub local_path: bool,
    /// Decisions in force that a new one might replace.
    pub related: Vec<Related>,
}

impl Recorded {
    /// The answer in words. `how` says how to mark a decision as replaced; the new
    /// decision's number follows it.
    pub fn text(&self, how: &str) -> String {
        let id = &self.id;
        let mut out = format!("Recorded #{id}");
        if self.hidden {
            out.push_str(". Text that was marked private or looks like a secret was left out");
        }
        out.push_str(self.warning());
        if !self.related.is_empty() {
            out.push_str("\nRelated decisions still in force:");
            for r in &self.related {
                let _ = write!(out, "\n- #{} {}", r.id, r.title);
            }
            let _ = write!(out, "\nIf #{id} replaces one of them, {how} {id}");
        }
        out
    }

    /// Follows the answer when a text will show others a folder of this machine.
    pub(crate) fn warning(&self) -> &'static str {
        if self.local_path {
            LOCAL_PATH_WARNING
        } else {
            ""
        }
    }
}

/// Follows an answer when a text in an event file names the checkout or the home folder.
pub(crate) const LOCAL_PATH_WARNING: &str =
    ". A text mentions a local folder path, which will be published with the event files";

/// The version of the JSON that commands print. See docs/json.md.
const SCHEMA_VERSION: u32 = 2;

/// One JSON object with the version first.
pub fn to_json(data: &impl Serialize) -> Result<String> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Versioned<'a, T> {
        schema_version: u32,
        #[serde(flatten)]
        data: &'a T,
    }
    Ok(serde_json::to_string(&Versioned {
        schema_version: SCHEMA_VERSION,
        data,
    })?)
}

/// The answer to a question, as data.
#[derive(Debug, Serialize)]
pub struct Recalled {
    /// Absent when all projects were searched.
    pub project: Option<String>,
    pub decisions: Vec<Entry>,
    pub others: Vec<Entry>,
    pub requirements: Vec<Entry>,
    /// One of the lists had more matches than the limit.
    pub truncated: bool,
}

/// One decision, note, commit, session summary, gps step, or version of a requirement or
/// capability.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub project: String,
    pub at: String,
    /// The session that recorded it.
    pub session: Option<String>,
    pub kind: String,
    pub note_type: Option<String>,
    pub title: String,
    pub body: String,
    pub topic: Option<String>,
    pub status: String,
    pub status_note: Option<String>,
    pub replaced_by: Option<Replacement>,
    pub paths: Vec<PathState>,
}

/// The newer decision that took the place of one.
#[derive(Debug, Serialize)]
pub struct Replacement {
    pub id: String,
    pub title: String,
}

/// A file that an entry is about, and what became of it.
#[derive(Debug, Serialize)]
pub struct PathState {
    /// As it was recorded.
    pub path: String,
    /// Where git moved it.
    pub now: Option<String>,
    /// Whether it is there. Unknown when all projects were searched.
    pub exists: Option<bool>,
}

impl Store {
    /// Records an event, and points at decisions that it might replace.
    pub fn record(&mut self, ctx: &Context, event: &Event) -> Result<Recorded> {
        let (id, related) = self.append_then(ctx, event, |store, row| {
            let related = match event {
                Event::Decision { replaces: None, .. } => store.related(row, 3)?,
                _ => Vec::new(),
            };
            Ok((store.name(row)?, related))
        })?;
        let mut clean = event.clone();
        clean.hide_secrets();
        Ok(Recorded {
            id,
            hidden: clean != *event,
            local_path: self.mentions_folder(&mut clean),
            related,
        })
    }

    /// Finds decisions first, then everything else, and what the living specs say last.
    pub fn recall_text(&self, ask: &Ask) -> Result<String> {
        let path = ask.path.map(|path| ask.checkout.normalize(path));
        let mut out = String::new();
        for (heading, scope, max_body) in [
            ("Decisions", Scope::Decisions, 600),
            ("Other", Scope::Others, 200),
            ("Requirements", Scope::Requirements, 600),
        ] {
            let Found { hits, moved, .. } = self.find(ask, path.as_deref(), scope)?;
            if hits.is_empty() {
                continue;
            }
            writeln!(out, "## {heading}\n")?;
            for hit in hits.iter().take(ask.limit) {
                write_hit(&mut out, hit, max_body, ask.project.is_none())?;
                write_paths(&mut out, hit, ask, &moved)?;
                writeln!(out)?;
            }
            if hits.len() > ask.limit {
                let more = hits.len() - ask.limit;
                writeln!(out, "{more} more. Ask with a higher limit to see them.\n")?;
            }
        }
        if out.is_empty() {
            out = match path {
                Some(path) => format!("Nothing is recorded about {path}."),
                None => "Nothing found. Try other words.".into(),
            };
        }
        Ok(out.trim_end().to_owned())
    }

    /// The same entries as `recall_text`, complete.
    pub fn recall_data(&self, ask: &Ask) -> Result<Recalled> {
        let path = ask.path.map(|path| ask.checkout.normalize(path));
        let mut truncated = false;
        let mut list = |scope| -> Result<Vec<Entry>> {
            let found = self.find(ask, path.as_deref(), scope)?;
            truncated |= found.truncated;
            Ok(found
                .hits
                .into_iter()
                .take(ask.limit)
                .map(|hit| entry(hit, ask, &found.moved))
                .collect())
        };
        let decisions = list(Scope::Decisions)?;
        let others = list(Scope::Others)?;
        let requirements = list(Scope::Requirements)?;
        Ok(Recalled {
            project: ask.project.map(str::to_owned),
            decisions,
            others,
            requirements,
            truncated,
        })
    }

    /// The entries that answer the question, and where their files are now.
    ///
    /// A lookup by path gives every match. Otherwise there are at most as many as the limit.
    fn find(&self, ask: &Ask, path: Option<&str>, scope: Scope) -> Result<Found> {
        // One more than asked for tells whether there are more.
        let over = ask.limit.saturating_add(1);
        let Some(project) = ask.project else {
            ensure!(
                path.is_none(),
                "a file can only be looked up in one project"
            );
            let mut hits = self.recall(None, ask.query, scope, over)?;
            let truncated = hits.len() > ask.limit;
            hits.truncate(ask.limit);
            return Ok(Found {
                hits,
                moved: Moved::new(),
                truncated,
            });
        };
        // Words that can be a file name, such as store.rs or src/store.rs.
        let names: Vec<String> = ask
            .query
            .split_whitespace()
            .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric() && c != '_'))
            .filter(|word| word.contains(['.', '/', '\\']))
            .map(|word| word.replace('\\', "/"))
            .collect();
        let mut hits = Vec::new();
        let mut moved = Moved::new();
        if path.is_some() || !names.is_empty() {
            let query = if path.is_some() { ask.query } else { "" };
            hits = self.with_paths(project, query, scope)?;
            moved = locate(&hits, ask.checkout);
            hits.retain(|hit| {
                let mut places = hit
                    .paths
                    .iter()
                    .chain(hit.paths.iter().filter_map(|p| moved.get(p)));
                places.any(|place| match path {
                    Some(path) => touches(place, path),
                    None => names.iter().any(|name| ends_with(place, name)),
                })
            });
        }
        let truncated;
        if let Some(path) = path {
            // What is about exactly this file comes before what is about a whole folder.
            hits.sort_by_key(|hit| {
                let exact = hit
                    .paths
                    .iter()
                    .any(|p| p == path || moved.get(p).is_some_and(|now| now == path));
                (
                    hit.replaced_by.is_some() || hit.status == "withdrawn",
                    !exact,
                )
            });
            truncated = hits.len() > ask.limit;
        } else {
            for hit in self.recall(Some(project), ask.query, scope, over)? {
                if hits.iter().all(|known| known.id != hit.id) {
                    hits.push(hit);
                }
            }
            truncated = hits.len() > ask.limit;
            hits.truncate(ask.limit);
            moved = locate(&hits, ask.checkout);
        }
        Ok(Found {
            hits,
            moved,
            truncated,
        })
    }
}

/// What `find` came up with.
struct Found {
    hits: Vec<Hit>,
    moved: Moved,
    truncated: bool,
}

fn entry(hit: Hit, ask: &Ask, moved: &Moved) -> Entry {
    let paths = hit
        .paths
        .into_iter()
        .map(|path| {
            let now = moved.get(&path).cloned();
            let exists = ask
                .project
                .map(|_| ask.checkout.has(now.as_deref().unwrap_or(&path)));
            PathState { path, now, exists }
        })
        .collect();
    Entry {
        id: hit.id,
        project: hit.project,
        at: hit.at,
        session: hit.session,
        kind: hit.kind,
        note_type: hit.note_type,
        title: hit.title,
        body: hit.body,
        topic: hit.topic,
        status: hit.status,
        status_note: hit.status_note,
        replaced_by: hit.replaced_by.map(|(id, title)| Replacement { id, title }),
        paths,
    }
}

/// A question to the memory.
pub struct Ask<'a> {
    /// All projects when absent.
    pub project: Option<&'a str>,
    /// Can be empty when there is a path.
    pub query: &'a str,
    /// Only what is about this file or folder, or a folder that holds it.
    pub path: Option<&'a str>,
    pub checkout: &'a Checkout,
    pub limit: usize,
}

/// Old and new paths.
type Moved = HashMap<String, String>;

/// Asks git only when a file is not where it was.
fn locate(hits: &[Hit], checkout: &Checkout) -> Moved {
    let missing: Vec<_> = hits
        .iter()
        .flat_map(|hit| hit.paths.iter().map(|path| Missing { path, at: &hit.at }))
        .filter(|missing| !checkout.has(missing.path))
        .collect();
    checkout.moved(&missing)
}

fn write_paths(out: &mut String, hit: &Hit, ask: &Ask, moved: &Moved) -> std::fmt::Result {
    const SHOWN: usize = 8;
    if hit.paths.is_empty() {
        return Ok(());
    }
    let mut names: Vec<String> = hit
        .paths
        .iter()
        .take(SHOWN)
        .map(|path| match moved.get(path) {
            Some(place) => format!("{path} (now {place})"),
            None if ask.project.is_some() && !ask.checkout.has(path) => {
                format!("{path} (not there now)")
            }
            None => path.clone(),
        })
        .collect();
    if hit.paths.len() > SHOWN {
        names.push(format!("{} more", hit.paths.len() - SHOWN));
    }
    writeln!(out, "  Files: {}", names.join(", "))
}

fn write_hit(out: &mut String, hit: &Hit, max_body: usize, show_project: bool) -> std::fmt::Result {
    let status = match (&hit.replaced_by, &hit.status_note) {
        (Some((id, title)), _) => format!("REPLACED by #{id} {title}"),
        (None, Some(note)) if !note.is_empty() => format!("{}: {note}", hit.status),
        _ => hit.status.clone(),
    };
    let mut facts = vec![hit.at[..10].to_owned(), hit.kind.clone(), status];
    facts.extend(hit.topic.iter().map(|t| format!("topic {t}")));
    if hit.kind == "session_summary" {
        facts.extend(hit.session.iter().map(|s| format!("session {s}")));
    }
    if show_project {
        facts.push(hit.project.clone());
    }
    writeln!(out, "#{} {}\n  {}", hit.id, hit.title, facts.join(" | "))?;
    if !hit.body.is_empty() {
        let body: String = hit.body.chars().take(max_body).collect();
        let more = if hit.body.chars().count() > max_body {
            "..."
        } else {
            ""
        };
        writeln!(out, "  {}{more}", body.trim_end().replace('\n', "\n  "))?;
    }
    Ok(())
}
