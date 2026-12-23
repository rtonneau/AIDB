//! The one-page summary that an agent reads at the start of a session.

use std::fmt::Write as _;

use anyhow::Result;
use rusqlite::{Row, params};

use crate::store::Store;

/// Claude Code cuts hook output off at 10,000 characters. This leaves room for more.
pub const MAX_CHARS: usize = 4_000;
const MAX_TITLE: usize = 100;
const MAX_PERIODS: usize = 8;
const MAX_LATEST: usize = 8;
const MAX_REPLACED: usize = 5;
const MAX_OPEN: usize = 6;
const MAX_TOPICS: usize = 10;
/// Kept free for the line that counts what is left out.
const TOPIC_LINE: usize = 300;

impl Store {
    pub fn overview(&self, project: &str) -> Result<String> {
        let (count, first, last): (i64, Option<String>, Option<String>) = self.db.query_row(
            "SELECT count(*), min(at), max(at) FROM entry WHERE project = ?1",
            [project],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let name = clip(project, MAX_TITLE);
        let (Some(first), Some(last)) = (first, last) else {
            return Ok(format!(
                "# {name}\nNothing is recorded for this project yet.\n"
            ));
        };

        let mut top = format!(
            "# {name}\n{count} events, {} to {}\n",
            day(&first),
            day(&last)
        );
        self.periods(project, first[..4] == last[..4], &mut top)?;
        self.last_session(project, &mut top)?;
        let latest = self.lines(
            "SELECT at, kind, title FROM entry WHERE project = ?1
             ORDER BY at DESC, id DESC LIMIT ?2",
            project,
            MAX_LATEST,
            |r| {
                let (at, kind, title): (String, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
                let kind = if kind == "commit" {
                    String::new()
                } else {
                    format!("{kind}: ")
                };
                Ok(format!("- {} {kind}{}", day(&at), clip(&title, MAX_TITLE)))
            },
        )?;
        section(&mut top, "Latest", &latest);

        let mut bottom = String::new();
        self.counted_section(
            &mut bottom,
            "No longer in force",
            "kind = 'decision' AND status <> 'in force'",
            MAX_REPLACED,
            project,
        )?;
        self.counted_section(
            &mut bottom,
            "Open problems and questions",
            "kind = 'note' AND status = 'open'",
            MAX_OPEN,
            project,
        )?;

        let room = MAX_CHARS.saturating_sub(top.chars().count() + bottom.chars().count());
        let decisions = self.decisions(project, room)?;
        Ok(format!("{top}{decisions}{bottom}"))
    }

    fn periods(&self, project: &str, one_year: bool, out: &mut String) -> Result<()> {
        let (label, len) = if one_year { ("month", 7) } else { ("year", 4) };
        let mut stmt = self.db.prepare(
            "SELECT substr(at, 1, ?2) AS period, count(*) FROM entry WHERE project = ?1
             GROUP BY period ORDER BY period DESC",
        )?;
        let periods: Vec<(String, i64)> = stmt
            .query_map(params![project, len], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let (recent, earlier) = periods.split_at(periods.len().min(MAX_PERIODS));
        let mut parts: Vec<_> = recent.iter().map(|(p, n)| format!("{p}: {n}")).collect();
        if !earlier.is_empty() {
            parts.push(format!(
                "before: {}",
                earlier.iter().map(|(_, n)| n).sum::<i64>()
            ));
        }
        writeln!(out, "Events per {label}: {}", parts.join(", "))?;
        Ok(())
    }

    fn last_session(&self, project: &str, out: &mut String) -> Result<()> {
        let summary = self.lines(
            "SELECT coalesce(ended_at, started_at) AS at, summary FROM session
             WHERE project = ?1 AND summary IS NOT NULL ORDER BY at DESC LIMIT ?2",
            project,
            1,
            |r| {
                let (at, summary): (String, String) = (r.get(0)?, r.get(1)?);
                Ok(format!("{}: {}", day(&at), clip(&summary, 400)))
            },
        )?;
        section(out, "Last session", &summary);
        Ok(())
    }

    /// Lists the newest decisions that fit, and counts the others by topic.
    fn decisions(&self, project: &str, room: usize) -> Result<String> {
        let mut stmt = self.db.prepare(
            "SELECT id, title, topic FROM entry
             WHERE project = ?1 AND kind = 'decision' AND status = 'in force'
             ORDER BY at DESC, id DESC",
        )?;
        let all: Vec<(String, Option<String>)> = stmt
            .query_map([project], |r| {
                let (id, title): (i64, String) = (r.get(0)?, r.get(1)?);
                let topic: Option<String> = r.get(2)?;
                let prefix = topic
                    .as_ref()
                    .map_or(String::new(), |t| format!("{}: ", clip(t, 30)));
                Ok((
                    format!("- #{id} {prefix}{}", clip(&title, MAX_TITLE)),
                    topic,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        if all.is_empty() {
            return Ok(String::new());
        }
        let mut out = format!("\n## Decisions in force ({})\n", all.len());
        let mut used = out.chars().count();
        let mut shown = 0;
        for (i, (line, _)) in all.iter().enumerate() {
            let is_last = i + 1 == all.len();
            let limit = room.saturating_sub(if is_last { 0 } else { TOPIC_LINE });
            let next = used + line.chars().count() + 1;
            if next > limit {
                break;
            }
            writeln!(out, "{line}")?;
            used = next;
            shown += 1;
        }
        let left_out = &all[shown..];
        if !left_out.is_empty() {
            writeln!(
                out,
                "{}",
                by_topic(left_out.iter().map(|(_, t)| t.as_deref()))
            )?;
        }
        Ok(out)
    }

    fn counted_section(
        &self,
        out: &mut String,
        heading: &str,
        filter: &str,
        limit: usize,
        project: &str,
    ) -> Result<()> {
        let count: i64 = self.db.query_row(
            &format!("SELECT count(*) FROM entry WHERE project = ?1 AND {filter}"),
            [project],
            |r| r.get(0),
        )?;
        let mut lines = self.lines(
            &format!(
                "SELECT e.id, e.title, e.status, r.id, r.title FROM entry e
                 LEFT JOIN entry r ON r.id = e.replaced_by
                 WHERE e.id IN (SELECT id FROM entry WHERE project = ?1 AND {filter})
                 ORDER BY e.at DESC, e.id DESC LIMIT ?2"
            ),
            project,
            limit,
            |r| {
                let (id, title, status): (i64, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
                let newer: Option<(i64, String)> = match r.get(3)? {
                    Some(newer) => Some((newer, r.get(4)?)),
                    None => None,
                };
                let end = match newer {
                    Some((newer, by)) => format!(", replaced by #{newer} {}", clip(&by, 60)),
                    None if status == "open" => String::new(),
                    None => format!(", {status}"),
                };
                Ok(format!("- #{id} {}{end}", clip(&title, MAX_TITLE)))
            },
        )?;
        let more = count - lines.len() as i64;
        if more > 0 {
            lines.push(format!("- {more} older not shown"));
        }
        section(out, &format!("{heading} ({count})"), &lines);
        Ok(())
    }

    fn lines(
        &self,
        sql: &str,
        project: &str,
        limit: usize,
        line: impl FnMut(&Row<'_>) -> rusqlite::Result<String>,
    ) -> Result<Vec<String>> {
        Ok(self
            .db
            .prepare(sql)?
            .query_map(params![project, limit as i64], line)?
            .collect::<rusqlite::Result<_>>()?)
    }
}

fn section(out: &mut String, heading: &str, lines: &[String]) {
    if !lines.is_empty() {
        let _ = writeln!(out, "\n## {heading}\n{}", lines.join("\n"));
    }
}

fn by_topic<'a>(topics: impl Iterator<Item = Option<&'a str>>) -> String {
    let mut counts = std::collections::BTreeMap::<Option<&str>, usize>::new();
    let mut total = 0;
    for topic in topics {
        *counts.entry(topic).or_default() += 1;
        total += 1;
    }
    let untitled = counts.remove(&None).unwrap_or(0);
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let mut other = untitled;
    let mut line = format!("- {total} older not shown, search with recall");
    let mut parts = Vec::new();
    for (topic, n) in counts {
        let part = format!("{} {n}", clip(topic.unwrap_or_default(), 20));
        let used: usize = parts.iter().map(|p: &String| p.chars().count() + 2).sum();
        if parts.len() < MAX_TOPICS && used + part.chars().count() < 200 {
            parts.push(part);
        } else {
            other += n;
        }
    }
    if !parts.is_empty() {
        if other > 0 {
            parts.push(format!("other {other}"));
        }
        let _ = write!(line, ": {}", parts.join(", "));
    }
    line
}

fn day(at: &str) -> &str {
    at.get(..10).unwrap_or(at)
}

/// One line of at most `max` characters.
pub(crate) fn clip(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max {
        return line;
    }
    let cut: String = line.chars().take(max - 3).collect();
    format!("{}...", cut.trim_end())
}
