//! The answers that the command line and the Claude Code tools share.

use std::fmt::Write as _;

use anyhow::Result;

use crate::event::{Context, Event};
use crate::recall::{Hit, Scope};
use crate::store::Store;

impl Store {
    /// Records an event, and points at decisions that it might replace.
    ///
    /// `how` says how to mark one as replaced. The new decision's number follows it.
    pub fn record(&mut self, ctx: &Context, event: &Event, how: &str) -> Result<String> {
        let id = self.append(ctx, event)?;
        let mut out = format!("Recorded #{id}");
        let mut clean = event.clone();
        clean.hide_secrets();
        if clean != *event {
            out.push_str(". Text that was marked private or looks like a secret was left out");
        }
        if let Event::Decision { replaces: None, .. } = event {
            let related = self.related(id, 3)?;
            if !related.is_empty() {
                out.push_str("\nRelated decisions still in force:");
                for r in &related {
                    write!(out, "\n- #{} {}", r.id, r.title)?;
                }
                write!(out, "\nIf #{id} replaces one of them, {how} {id}")?;
            }
        }
        Ok(out)
    }

    /// Finds decisions first, then everything else.
    pub fn recall_text(&self, project: Option<&str>, query: &str, limit: usize) -> Result<String> {
        let mut out = String::new();
        for (heading, scope, max_body) in [
            ("Decisions", Scope::Decisions, 600),
            ("Other", Scope::Others, 200),
        ] {
            let hits = self.recall(project, query, scope, limit)?;
            if !hits.is_empty() {
                writeln!(out, "## {heading}\n")?;
                for hit in &hits {
                    write_hit(&mut out, hit, max_body, project.is_none())?;
                }
            }
        }
        if out.is_empty() {
            out.push_str("Nothing found. Try other words.");
        }
        Ok(out.trim_end().to_owned())
    }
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
    writeln!(out)
}
