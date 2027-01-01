//! Deciding when to remind the agent to record a decision or a session summary.

use anyhow::Result;
use jiff::{SignedDuration, Timestamp};
use rusqlite::params;

use crate::store::{Store, utc};

/// How long to stay quiet after a record or a reminder.
const QUIET: SignedDuration = SignedDuration::from_mins(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Occasion {
    /// The user sent a message.
    Prompt,
    /// The agent made a git commit, so something was probably decided.
    Commit,
}

/// What to remind the agent to record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reminder {
    Decision,
    Summary,
    /// A summary, and a decision because none was recorded recently.
    Both,
}

impl Store {
    /// Says what to remind this session about now, and remembers it if so.
    pub fn reminder_due(
        &mut self,
        project: &str,
        session: &str,
        occasion: Occasion,
        now: Timestamp,
    ) -> Result<Option<Reminder>> {
        // The start counts only for prompts: a commit is a reason even in a short session.
        let (reminded, recent, recent_summary): (bool, bool, bool) = self.db.query_row(
            "SELECT
                 EXISTS (SELECT 1 FROM reminder WHERE session = ?1 AND at > ?3),
                 EXISTS (SELECT 1 FROM event
                     WHERE project = ?2 AND recorded_at > ?3
                       AND (kind IN ('decision', 'note', 'correction', 'session_summary')
                                AND (session IS NULL OR session = ?1)
                            OR kind = 'session_started' AND session = ?1 AND ?4)),
                 EXISTS (SELECT 1 FROM event
                     WHERE project = ?2 AND kind = 'session_summary' AND session = ?1
                       AND recorded_at > ?3)",
            params![
                session,
                project,
                utc(now - QUIET),
                occasion == Occasion::Prompt
            ],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        if reminded {
            return Ok(None);
        }
        // A summary counts for 10 minutes, so later commits ask for one that covers them.
        let summary = occasion == Occasion::Commit && !recent_summary;
        let decision = !recent;
        let reminder = match (summary, decision) {
            (true, true) => Reminder::Both,
            (true, false) => Reminder::Summary,
            (false, true) => Reminder::Decision,
            (false, false) => return Ok(None),
        };
        self.db.execute(
            "INSERT OR REPLACE INTO reminder (session, at) VALUES (?1, ?2)",
            params![session, utc(now)],
        )?;
        Ok(Some(reminder))
    }
}
