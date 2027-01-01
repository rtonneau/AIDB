//! What happened in a project during a time range, session by session.

use anyhow::{Context as _, Result, bail, ensure};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use rusqlite::params;
use serde::Serialize;

use crate::overview::{GpsSession, MAX_TITLE, Open, RecentSession, clip, counted_section, day};
use crate::store::{Store, utc};

/// A recap is asked for, so it can take twice the room of the overview.
pub const MAX_CHARS: usize = 8_000;
/// Lines of a section that the text tries to fit; more never fit.
const MAX_LINES: usize = 100;
const MAX_SESSION_LINE: usize = 400;

/// What happened from `since` to `until`. Lists are newest first and complete.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recap {
    pub project: String,
    /// `None` when the recap covers the whole history.
    pub since: Option<String>,
    pub until: String,
    /// The sessions that overlap the range and have a summary or did something.
    pub sessions: Vec<RecentSession>,
    pub decided: Vec<Item>,
    pub replaced: Vec<Item>,
    pub withdrawn: Vec<Item>,
    /// The problems and questions.
    pub opened: Vec<Open>,
    pub resolved: Vec<Item>,
    pub findings: Vec<Item>,
    /// Each gps session with a step in the range, with the phase of the latest such step.
    pub gps_sessions: Vec<GpsSession>,
    pub commits: Vec<Item>,
    /// Only when nothing happened in the range: the latest session with a summary or activity.
    pub last_session: Option<RecentSession>,
}

/// A decision, note or commit. `at` is when it was recorded, corrected or committed.
#[derive(Debug, Serialize)]
pub struct Item {
    pub id: String,
    pub at: String,
    pub title: String,
}

impl Recap {
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
            && [
                &self.decided,
                &self.replaced,
                &self.withdrawn,
                &self.resolved,
                &self.findings,
                &self.commits,
            ]
            .iter()
            .all(|items| items.is_empty())
            && self.opened.is_empty()
            && self.gps_sessions.is_empty()
    }

    /// At most `MAX_CHARS` characters. What does not fit is counted.
    pub fn text(&self) -> String {
        let from = self.since.as_deref().unwrap_or("the start");
        let mut out = format!(
            "# Recap of {}\nFrom {from} to {}\n",
            clip(&self.project, MAX_TITLE),
            self.until
        );
        if self.is_empty() {
            out += &match &self.since {
                Some(since) => format!("Nothing since {since}.\n"),
                None => "Nothing is recorded yet.\n".to_owned(),
            };
            if let Some(s) = &self.last_session {
                let text = s.summary.as_deref().unwrap_or(&s.digest);
                let text = clip(text, MAX_SESSION_LINE);
                out += &format!("\nLast session, {}: {text}\n", day(&s.at));
            }
            return out;
        }

        let session = |s: &RecentSession| {
            let text = s.summary.as_deref().unwrap_or(&s.digest);
            format!("- {}: {}", day(&s.at), clip(text, MAX_SESSION_LINE))
        };
        let item = |i: &Item| format!("- #{} {}", i.id, clip(&i.title, MAX_TITLE));
        let opened =
            |n: &Open| format!("- #{} {}: {}", n.id, n.note_type, clip(&n.title, MAX_TITLE));
        let gps = |s: &GpsSession| format!("- {}: {}", clip(&s.session, 60), clip(&s.phase, 20));
        let commit = |c: &Item| format!("- {} {}", day(&c.at), clip(&c.title, MAX_TITLE));
        let mut sections = [
            lines("Sessions", &self.sessions, session),
            lines("Decisions made", &self.decided, item),
            lines("Decisions replaced", &self.replaced, item),
            lines("Withdrawn", &self.withdrawn, item),
            lines("Problems and questions opened", &self.opened, opened),
            lines("Resolved", &self.resolved, item),
            lines("Findings", &self.findings, item),
            lines("gps sessions that moved", &self.gps_sessions, gps),
            lines("Commits", &self.commits, commit),
        ];
        let mut sizes: Vec<_> = sections.iter().map(|s| render(s).chars().count()).collect();
        // The largest section gives way, its oldest line first.
        while out.chars().count() + sizes.iter().sum::<usize>() > MAX_CHARS {
            let Some(i) = (0..sections.len())
                .filter(|&i| !sections[i].lines.is_empty())
                .max_by_key(|&i| sizes[i])
            else {
                break;
            };
            sections[i].lines.pop();
            sizes[i] = render(&sections[i]).chars().count();
        }
        out.extend(sections.iter().map(render));
        out
    }
}

struct Section {
    heading: &'static str,
    count: usize,
    lines: Vec<String>,
}

fn lines<T>(heading: &'static str, list: &[T], line: impl Fn(&T) -> String) -> Section {
    Section {
        heading,
        count: list.len(),
        lines: list.iter().take(MAX_LINES).map(line).collect(),
    }
}

fn render(section: &Section) -> String {
    let mut out = String::new();
    let count = section.count as i64;
    counted_section(&mut out, section.heading, count, section.lines.clone());
    out
}

impl Store {
    /// What happened from `since` to `until`, each a date or a time, and `since` also a
    /// number of days before now such as `7d`. Without `since`, the range starts when the
    /// latest session that ended by `until` ended, or covers the whole history. Without
    /// `until`, it ends now.
    pub fn recap(&self, project: &str, since: Option<&str>, until: Option<&str>) -> Result<Recap> {
        let now = Timestamp::now();
        let until = utc(match until {
            Some(text) => end(text)?,
            None => now,
        });
        let since = match since {
            Some(text) => Some(utc(start(text, now)?)),
            // A session that ended after the end, or ahead of this clock, doesn't count.
            None => self.db.query_row(
                "SELECT max(ended_at) FROM session WHERE project = ?1 AND ended_at <= ?2",
                params![project, until],
                |r| r.get(0),
            )?,
        };
        // Times sort as text, and nothing sorts before the empty one.
        let from = since.as_deref().unwrap_or("");
        ensure!(
            from <= until.as_str(),
            "the recap starts at {from}, after its end at {until}"
        );

        let items = |filter: &str| {
            self.rows(
                &format!(
                    "SELECT id, at, title FROM entry
                     WHERE project = ?1 AND {filter} AND at >= ?2 AND at <= ?3
                     ORDER BY at DESC, id DESC"
                ),
                params![project, from, until],
                |r| {
                    Ok(Item {
                        id: self.name(r.get(0)?)?,
                        at: r.get(1)?,
                        title: r.get(2)?,
                    })
                },
            )
        };
        let mut recap = Recap {
            project: project.to_owned(),
            sessions: self.sessions_between(project, from, &until, &utc(now))?,
            decided: items("kind = 'decision'")?,
            replaced: Vec::new(),
            withdrawn: Vec::new(),
            opened: self.rows(
                "SELECT id, at, note_type, title FROM entry
                 WHERE project = ?1 AND kind = 'note' AND note_type IN ('problem', 'question')
                   AND at >= ?2 AND at <= ?3
                 ORDER BY at DESC, id DESC",
                params![project, from, until],
                |r| {
                    Ok(Open {
                        id: self.name(r.get(0)?)?,
                        at: r.get(1)?,
                        note_type: r.get(2)?,
                        title: r.get(3)?,
                    })
                },
            )?,
            resolved: Vec::new(),
            findings: items("kind = 'note' AND note_type = 'finding'")?,
            gps_sessions: self.gps_moved(project, from, &until)?,
            commits: items("kind = 'commit'")?,
            last_session: None,
            since: since.clone(),
            until: until.clone(),
        };

        // A decision can be replaced by a correction, or by a newer decision that says so.
        let changed = self.rows(
            "SELECT json_extract(v.payload, '$.change.action'), t.id, v.at, t.title, v.id
             FROM event v JOIN entry t ON t.id = json_extract(v.payload, '$.target')
             WHERE v.kind = 'correction' AND t.project = ?1 AND v.at >= ?2 AND v.at <= ?3
             UNION ALL
             SELECT 'replaced_by', t.id, v.at, t.title, v.id
             FROM event v JOIN entry t ON t.id = json_extract(v.payload, '$.replaces')
             WHERE v.kind = 'decision' AND t.project = ?1 AND v.at >= ?2 AND v.at <= ?3
             ORDER BY 3 DESC, 5 DESC",
            params![project, from, until],
            |r| {
                let item = Item {
                    id: self.name(r.get(1)?)?,
                    at: r.get(2)?,
                    title: r.get(3)?,
                };
                Ok((r.get::<_, String>(0)?, item))
            },
        )?;
        for (action, item) in changed {
            match action.as_str() {
                "replaced_by" => &mut recap.replaced,
                "withdraw" => &mut recap.withdrawn,
                "resolve" => &mut recap.resolved,
                // An amendment changes the text only.
                _ => continue,
            }
            .push(item);
        }

        if recap.is_empty() {
            recap.last_session = self.recent_sessions(project)?.into_iter().next();
        }
        Ok(recap)
    }

    /// The sessions that ran in the range, without those that have nothing to show, such as
    /// the one asking for the recap. One that ended when the range starts is not in it.
    fn sessions_between(
        &self,
        project: &str,
        from: &str,
        until: &str,
        now: &str,
    ) -> Result<Vec<RecentSession>> {
        let sessions = self.rows(
            "SELECT id, coalesce(ended_at, started_at) AS at, summary FROM session
             WHERE project = ?1 AND started_at <= ?3 AND coalesce(ended_at, ?4) > ?2
             ORDER BY at DESC, started_at DESC, id",
            params![project, from, until, now],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            },
        )?;
        let mut shown = Vec::new();
        for (session, at, summary) in sessions {
            let digest = self.digest(&session)?;
            if summary.is_some() || !digest.is_empty() {
                shown.push(RecentSession {
                    digest: digest.text(),
                    session,
                    at,
                    summary,
                });
            }
        }
        Ok(shown)
    }

    /// Each gps session with a step in the range, with the phase of its latest step there.
    fn gps_moved(&self, project: &str, from: &str, until: &str) -> Result<Vec<GpsSession>> {
        let steps = self.rows(
            "SELECT e.session, json_extract(v.payload, '$.phase'), e.at FROM entry e
             JOIN event v ON v.id = e.id
             WHERE e.project = ?1 AND e.kind = 'activity' AND e.at >= ?2 AND e.at <= ?3
             ORDER BY json_extract(v.payload, '$.at'), e.id",
            params![project, from, until],
            |r| {
                Ok(GpsSession {
                    session: r.get(0)?,
                    phase: r.get(1)?,
                    at: r.get(2)?,
                })
            },
        )?;
        let mut moved: Vec<GpsSession> = Vec::new();
        for step in steps {
            moved.retain(|other| other.session != step.session);
            moved.push(step);
        }
        moved.reverse();
        Ok(moved)
    }
}

/// A date, a time or a number of days before now, such as `7d`.
fn start(text: &str, now: Timestamp) -> Result<Timestamp> {
    if let Some(days) = text.strip_suffix('d').and_then(|n| n.parse::<u32>().ok()) {
        return now
            .checked_sub(SignedDuration::from_hours(i64::from(days) * 24))
            .with_context(|| format!("{days} days before now is too long ago"));
    }
    match moment(text, false) {
        Some(at) => Ok(at),
        None => bail!(
            "\"{text}\" is not a date such as 2026-01-31, a UTC time such as \
             2026-01-31T09:30:00Z or a number of days such as 7d"
        ),
    }
}

/// A date, which counts to its end, or a time.
fn end(text: &str) -> Result<Timestamp> {
    match moment(text, true) {
        Some(at) => Ok(at),
        None => bail!(
            "\"{text}\" is not a date such as 2026-01-31 or a UTC time such as 2026-01-31T09:30:00Z"
        ),
    }
}

/// A time, or a UTC day: its first second, or its last with `last`.
fn moment(text: &str, last: bool) -> Option<Timestamp> {
    if let Ok(at) = text.parse::<Timestamp>() {
        return Some(at);
    }
    // A date parses from a time without an offset too, which would lose the time.
    if text.contains(['T', 't', ' ']) {
        return None;
    }
    let date: Date = text.parse().ok()?;
    let time = if last {
        date.at(23, 59, 59, 0)
    } else {
        date.at(0, 0, 0, 0)
    };
    TimeZone::UTC.to_timestamp(time).ok()
}
