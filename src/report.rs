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
pub struct Recorded {
    pub id: i64,
    /// Some text was marked private or looks like a secret, and was left out.
    pub hidden: bool,
    /// Decisions in force that a new one might replace.
    pub related: Vec<Related>,
}

impl Recorded {
    /// The answer in words. `how` says how to mark a decision as replaced; the new
    /// decision's number follows it.
    pub fn text(&self, how: &str) -> String {
        let id = self.id;
        let mut out = format!("Recorded #{id}");
        if self.hidden {
            out.push_str(". Text that was marked private or looks like a secret was left out");
        }
        if !self.related.is_empty() {
            out.push_str("\nRelated decisions still in force:");
            for r in &self.related {
                let _ = write!(out, "\n- #{} {}", r.id, r.title);
            }
            let _ = write!(out, "\nIf #{id} replaces one of them, {how} {id}");
        }
        out
    }
}

/// The version of the JSON that commands print. See docs/json.md.
const SCHEMA_VERSION: u32 = 1;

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

impl Store {
    /// Records an event, and points at decisions that it might replace.
    pub fn record(&mut self, ctx: &Context, event: &Event) -> Result<Recorded> {
        let id = self.append(ctx, event)?;
        let mut clean = event.clone();
        clean.hide_secrets();
        let related = match event {
            Event::Decision { replaces: None, .. } => self.related(id, 3)?,
            _ => Vec::new(),
        };
        Ok(Recorded {
            id,
            hidden: clean != *event,
            related,
        })
    }

    /// Finds decisions first, then everything else.
    pub fn recall_text(&self, ask: &Ask) -> Result<String> {
        let path = ask.path.map(|path| ask.checkout.normalize(path));
        let mut out = String::new();
        for (heading, scope, max_body) in [
            ("Decisions", Scope::Decisions, 600),
            ("Other", Scope::Others, 200),
        ] {
            let (hits, moved) = self.find(ask, path.as_deref(), scope)?;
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

    /// The entries that answer the question, and where their files are now.
    fn find(&self, ask: &Ask, path: Option<&str>, scope: Scope) -> Result<(Vec<Hit>, Moved)> {
        let Some(project) = ask.project else {
            ensure!(
                path.is_none(),
                "a file can only be looked up in one project"
            );
            let hits = self.recall(None, ask.query, scope, ask.limit)?;
            return Ok((hits, Moved::new()));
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
        } else {
            hits.truncate(ask.limit);
            for hit in self.recall(Some(project), ask.query, scope, ask.limit)? {
                if hits.len() < ask.limit && hits.iter().all(|known| known.id != hit.id) {
                    hits.push(hit);
                }
            }
            moved = locate(&hits, ask.checkout);
        }
        Ok((hits, moved))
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
