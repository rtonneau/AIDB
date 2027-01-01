//! The one-page summary that an agent reads at the start of a session.

use std::fmt::Write as _;

use anyhow::Result;
use rusqlite::{Params, Row, params};
use serde::Serialize;

use crate::report::Replacement;
use crate::store::Store;

/// Claude Code cuts hook output off at 10,000 characters. This leaves room for more.
pub const MAX_CHARS: usize = 4_000;
pub(crate) const MAX_TITLE: usize = 100;
const MAX_PERIODS: usize = 8;
const MAX_RECENT: usize = 3;
const MAX_RECENT_LINE: usize = 250;
/// How many of the newest sessions are looked at for the recent ones.
const MAX_SCANNED: usize = 50;
const MAX_SESSIONS: usize = 5;
const MAX_LATEST: usize = 8;
const MAX_REPLACED: usize = 5;
const MAX_OPEN: usize = 6;
const MAX_TOPICS: usize = 10;
/// Kept free for the line that counts what is left out.
const TOPIC_LINE: usize = 300;

/// The overview as data: the same sections, complete.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub project: String,
    pub events: Span,
    /// Absent when no requirement is in force.
    pub specs: Option<Specs>,
    /// Months when the history is within one year, otherwise years. Newest first.
    pub periods: Vec<Period>,
    pub last_session: Option<LastSession>,
    /// The latest sessions that have a summary or did something, the newest first.
    pub recent_sessions: Vec<RecentSession>,
    /// The gps sessions that are not finished, the one with the newest step first.
    pub gps_sessions: Vec<GpsSession>,
    pub latest: Vec<Latest>,
    pub decisions_in_force: Vec<InForce>,
    pub not_in_force: Vec<NotInForce>,
    pub open: Vec<Open>,
}

/// What the living specs hold.
#[derive(Debug, Serialize)]
pub struct Specs {
    pub capabilities: usize,
    pub requirements: usize,
}

/// How many entries there are, and when the first and last were.
#[derive(Debug, Serialize)]
pub struct Span {
    pub count: i64,
    pub first: Option<String>,
    pub last: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Period {
    pub period: String,
    pub events: i64,
}

#[derive(Debug, Serialize)]
pub struct LastSession {
    pub at: String,
    pub summary: String,
}

#[derive(Debug, Serialize)]
pub struct RecentSession {
    pub session: String,
    /// When it ended, or started when it has not.
    pub at: String,
    pub summary: Option<String>,
    /// The digest's text.
    pub digest: String,
}

#[derive(Debug, Serialize)]
pub struct GpsSession {
    pub session: String,
    /// As of its latest step, which `at` is the time of.
    pub phase: String,
    pub at: String,
}

#[derive(Debug, Serialize)]
pub struct Latest {
    pub id: String,
    pub at: String,
    pub kind: String,
    pub title: String,
}

#[derive(Debug, Serialize)]
pub struct InForce {
    pub id: String,
    pub at: String,
    pub title: String,
    pub topic: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotInForce {
    pub id: String,
    pub at: String,
    pub title: String,
    pub status: String,
    pub replaced_by: Option<Replacement>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Open {
    pub id: String,
    pub at: String,
    pub note_type: String,
    pub title: String,
}

const NOT_IN_FORCE: &str = "kind = 'decision' AND status <> 'in force'";
const OPEN: &str = "kind = 'note' AND status = 'open'";
/// What counts as history. The living specs and the session summaries are shown on their own.
const HISTORY: &str = "kind NOT IN ('requirement', 'capability', 'session_summary')";

impl Store {
    pub fn overview(&self, project: &str) -> Result<String> {
        let span = self.span(project)?;
        let name = clip(project, MAX_TITLE);
        let specs = self.spec_counts(project)?.map(|s| {
            format!(
                "Specs in force: capabilities {}, requirements {}. Read them with `aidb gps specs`\n",
                s.capabilities, s.requirements
            )
        });
        let (Some(first), Some(last)) = (&span.first, &span.last) else {
            let body = specs.as_deref();
            let body = body.unwrap_or("Nothing is recorded for this project yet.\n");
            return Ok(format!("# {name}\n{body}"));
        };

        let mut top = format!(
            "# {name}\n{} events, {} to {}\n",
            span.count,
            day(first),
            day(last)
        );
        let (label, periods) = self.periods(project, &span)?;
        let (recent, earlier) = periods.split_at(periods.len().min(MAX_PERIODS));
        let mut parts: Vec<_> = recent
            .iter()
            .map(|p| format!("{}: {}", p.period, p.events))
            .collect();
        if !earlier.is_empty() {
            parts.push(format!(
                "before: {}",
                earlier.iter().map(|p| p.events).sum::<i64>()
            ));
        }
        writeln!(top, "Events per {label}: {}", parts.join(", "))?;
        top.extend(specs);

        let recent: Vec<_> = self
            .recent_sessions(project)?
            .iter()
            .map(|s| {
                let text = s.summary.as_deref().unwrap_or(&s.digest);
                format!("- {}: {}", day(&s.at), clip(text, MAX_RECENT_LINE))
            })
            .collect();
        section(&mut top, "Recent sessions", &recent);

        let sessions = self.gps_sessions(project)?;
        let lines = sessions
            .iter()
            .take(MAX_SESSIONS)
            .map(|s| format!("- {}: {}", clip(&s.session, 60), clip(&s.phase, 20)))
            .collect();
        counted_section(
            &mut top,
            "gps sessions not finished",
            sessions.len() as i64,
            lines,
        );

        let mut latest: Vec<_> = self
            .latest(project)?
            .iter()
            .map(|l| {
                let kind = if l.kind == "commit" {
                    String::new()
                } else {
                    format!("{}: ", l.kind)
                };
                format!("- {} {kind}{}", day(&l.at), clip(&l.title, MAX_TITLE))
            })
            .collect();

        let mut bottom = String::new();
        let old = self.not_in_force(project, Some(MAX_REPLACED))?;
        let old: Vec<_> = old
            .iter()
            .map(|d| {
                let end = match &d.replaced_by {
                    Some(by) => format!(", replaced by #{} {}", by.id, clip(&by.title, 60)),
                    None => format!(", {}", d.status),
                };
                format!("- #{} {}{end}", d.id, clip(&d.title, MAX_TITLE))
            })
            .collect();
        counted_section(
            &mut bottom,
            "No longer in force",
            self.count(project, NOT_IN_FORCE)?,
            old,
        );
        let open = self.open_notes(project, Some(MAX_OPEN))?;
        let open: Vec<_> = open
            .iter()
            .map(|n| format!("- #{} {}", n.id, clip(&n.title, MAX_TITLE)))
            .collect();
        counted_section(
            &mut bottom,
            "Open problems and questions",
            self.count(project, OPEN)?,
            open,
        );

        let in_force = self.in_force(project)?;
        // When everything together is too long, the latest entries give way, the oldest first.
        loop {
            let mut head = top.clone();
            section(&mut head, "Latest", &latest);
            let room = MAX_CHARS.saturating_sub(head.chars().count() + bottom.chars().count());
            let out = format!("{head}{}{bottom}", decisions(&in_force, room)?);
            if out.chars().count() <= MAX_CHARS || latest.pop().is_none() {
                return Ok(out);
            }
        }
    }

    /// The same sections as `overview`, with nothing left out or shortened.
    pub fn overview_data(&self, project: &str) -> Result<Overview> {
        let events = self.span(project)?;
        let (_, periods) = self.periods(project, &events)?;
        Ok(Overview {
            project: project.to_owned(),
            events,
            specs: self.spec_counts(project)?,
            periods,
            last_session: self.last_session(project)?,
            recent_sessions: self.recent_sessions(project)?,
            gps_sessions: self.gps_sessions(project)?,
            latest: self.latest(project)?,
            decisions_in_force: self.in_force(project)?,
            not_in_force: self.not_in_force(project, None)?,
            open: self.open_notes(project, None)?,
        })
    }

    fn spec_counts(&self, project: &str) -> Result<Option<Specs>> {
        let capabilities = self.capabilities(project)?.capabilities;
        let requirements = capabilities.iter().map(|c| c.requirements).sum();
        Ok((requirements > 0).then_some(Specs {
            capabilities: capabilities.len(),
            requirements,
        }))
    }

    fn span(&self, project: &str) -> Result<Span> {
        Ok(self.db.query_row(
            &format!(
                "SELECT count(*), min(at), max(at) FROM entry WHERE project = ?1 AND {HISTORY}"
            ),
            [project],
            |r| {
                Ok(Span {
                    count: r.get(0)?,
                    first: r.get(1)?,
                    last: r.get(2)?,
                })
            },
        )?)
    }

    /// The word for a period, and how many entries each one has.
    fn periods(&self, project: &str, span: &Span) -> Result<(&'static str, Vec<Period>)> {
        let year =
            |at: &Option<String>| at.as_deref().and_then(|at| at.get(..4).map(str::to_owned));
        let (label, len) = if year(&span.first) == year(&span.last) {
            ("month", 7)
        } else {
            ("year", 4)
        };
        let periods = self.rows(
            &format!(
                "SELECT substr(at, 1, ?2) AS period, count(*) FROM entry
                 WHERE project = ?1 AND {HISTORY} GROUP BY period ORDER BY period DESC"
            ),
            params![project, len],
            |r| {
                Ok(Period {
                    period: r.get(0)?,
                    events: r.get(1)?,
                })
            },
        )?;
        Ok((label, periods))
    }

    fn last_session(&self, project: &str) -> Result<Option<LastSession>> {
        let sessions = self.rows(
            "SELECT coalesce(ended_at, started_at) AS at, summary FROM session
             WHERE project = ?1 AND summary IS NOT NULL ORDER BY at DESC LIMIT 1",
            [project],
            |r| {
                Ok(LastSession {
                    at: r.get(0)?,
                    summary: r.get(1)?,
                })
            },
        )?;
        Ok(sessions.into_iter().next())
    }

    /// The latest sessions that have a summary or did something. A session that has just
    /// started, such as the one reading the overview, has neither and is left out.
    pub(crate) fn recent_sessions(&self, project: &str) -> Result<Vec<RecentSession>> {
        // shortcut: only the newest sessions are looked at, so recent ones with nothing to
        // show can hide older ones; raise the limit if that happens in practice.
        let sessions = self.rows(
            "SELECT id, coalesce(ended_at, started_at) AS at, summary FROM session
             WHERE project = ?1 ORDER BY at DESC, started_at DESC, id LIMIT ?2",
            params![project, MAX_SCANNED as i64],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            },
        )?;
        let mut recent = Vec::new();
        for (session, at, summary) in sessions {
            let digest = self.digest(&session)?;
            if summary.is_none() && digest.is_empty() {
                continue;
            }
            recent.push(RecentSession {
                digest: digest.text(),
                session,
                at,
                summary,
            });
            if recent.len() == MAX_RECENT {
                break;
            }
        }
        Ok(recent)
    }

    /// Sessions that no step says are finished.
    fn gps_sessions(&self, project: &str) -> Result<Vec<GpsSession>> {
        self.rows(
            "SELECT session, phase, at FROM (
                 SELECT e.session, e.at, json_extract(v.payload, '$.phase') AS phase,
                        json_extract(v.payload, '$.at') AS time,
                        row_number() OVER (PARTITION BY e.session
                                           ORDER BY json_extract(v.payload, '$.at') DESC,
                                                    e.id DESC) AS newest,
                        max(json_extract(v.payload, '$.event') = 'session_finished'
                            OR json_extract(v.payload, '$.phase') = 'finished')
                            OVER (PARTITION BY e.session) AS finished
                 FROM entry e JOIN event v ON v.id = e.id
                 WHERE e.project = ?1 AND e.kind = 'activity')
             WHERE newest = 1 AND NOT finished
             ORDER BY time DESC, session",
            [project],
            |r| {
                Ok(GpsSession {
                    session: r.get(0)?,
                    phase: r.get(1)?,
                    at: r.get(2)?,
                })
            },
        )
    }

    /// The newest entries, without the steps of tickets, which would crowd out the rest.
    fn latest(&self, project: &str) -> Result<Vec<Latest>> {
        self.rows(
            &format!(
                "SELECT id, at, kind, title FROM entry e WHERE project = ?1 AND {HISTORY}
                   AND NOT (kind = 'activity' AND EXISTS (SELECT 1 FROM event v WHERE v.id = e.id
                       AND json_extract(v.payload, '$.detail.ticket') IS NOT NULL))
                 ORDER BY at DESC, id DESC LIMIT ?2"
            ),
            params![project, MAX_LATEST as i64],
            |r| {
                Ok(Latest {
                    id: self.name(r.get(0)?)?,
                    at: r.get(1)?,
                    kind: r.get(2)?,
                    title: r.get(3)?,
                })
            },
        )
    }

    fn in_force(&self, project: &str) -> Result<Vec<InForce>> {
        self.rows(
            "SELECT id, at, title, topic FROM entry
             WHERE project = ?1 AND kind = 'decision' AND status = 'in force'
             ORDER BY at DESC, id DESC",
            [project],
            |r| {
                Ok(InForce {
                    id: self.name(r.get(0)?)?,
                    at: r.get(1)?,
                    title: r.get(2)?,
                    topic: r.get(3)?,
                })
            },
        )
    }

    /// The newest first, all of them when there is no limit.
    fn not_in_force(&self, project: &str, limit: Option<usize>) -> Result<Vec<NotInForce>> {
        self.rows(
            &format!(
                "SELECT e.id, e.at, e.title, e.status, r.id, r.title FROM entry e
                 LEFT JOIN entry r ON r.id = e.replaced_by
                 WHERE e.id IN (SELECT id FROM entry WHERE project = ?1 AND {NOT_IN_FORCE})
                 ORDER BY e.at DESC, e.id DESC LIMIT ?2"
            ),
            params![project, sql_limit(limit)],
            |r| {
                let newer: Option<i64> = r.get(4)?;
                Ok(NotInForce {
                    id: self.name(r.get(0)?)?,
                    at: r.get(1)?,
                    title: r.get(2)?,
                    status: r.get(3)?,
                    replaced_by: match newer {
                        Some(id) => Some(Replacement {
                            id: self.name(id)?,
                            title: r.get(5)?,
                        }),
                        None => None,
                    },
                })
            },
        )
    }

    fn open_notes(&self, project: &str, limit: Option<usize>) -> Result<Vec<Open>> {
        self.rows(
            &format!(
                "SELECT id, at, note_type, title FROM entry WHERE project = ?1 AND {OPEN}
                 ORDER BY at DESC, id DESC LIMIT ?2"
            ),
            params![project, sql_limit(limit)],
            |r| {
                Ok(Open {
                    id: self.name(r.get(0)?)?,
                    at: r.get(1)?,
                    note_type: r.get(2)?,
                    title: r.get(3)?,
                })
            },
        )
    }

    fn count(&self, project: &str, filter: &str) -> Result<i64> {
        Ok(self.db.query_row(
            &format!("SELECT count(*) FROM entry WHERE project = ?1 AND {filter}"),
            [project],
            |r| r.get(0),
        )?)
    }

    pub(crate) fn rows<T>(
        &self,
        sql: &str,
        params: impl Params,
        row: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>> {
        Ok(self
            .db
            .prepare(sql)?
            .query_map(params, row)?
            .collect::<rusqlite::Result<_>>()?)
    }
}

/// SQLite takes a negative limit as none.
fn sql_limit(limit: Option<usize>) -> i64 {
    limit.map_or(-1, |limit| limit as i64)
}

/// Lists the newest decisions that fit, and counts the others by topic.
fn decisions(all: &[InForce], room: usize) -> Result<String> {
    if all.is_empty() {
        return Ok(String::new());
    }
    let mut out = format!("\n## Decisions in force ({})\n", all.len());
    let mut used = out.chars().count();
    let mut shown = 0;
    for (i, decision) in all.iter().enumerate() {
        let prefix = decision
            .topic
            .as_ref()
            .map_or(String::new(), |t| format!("{}: ", clip(t, 30)));
        let title = clip(&decision.title, MAX_TITLE);
        let line = format!("- #{} {prefix}{title}", decision.id);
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
            by_topic(left_out.iter().map(|d| d.topic.as_deref()))
        )?;
    }
    Ok(out)
}

pub(crate) fn counted_section(out: &mut String, heading: &str, count: i64, mut lines: Vec<String>) {
    let more = count - lines.len() as i64;
    if more > 0 {
        lines.push(format!("- {more} older not shown"));
    }
    section(out, &format!("{heading} ({count})"), &lines);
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

pub(crate) fn day(at: &str) -> &str {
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
