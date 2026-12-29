//! The events that make up a project's history.

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::gps::Step;
use crate::secret;
use crate::specs::Version;

/// What happened. Stored as JSON in the event log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    SessionStarted,
    SessionEnded {
        summary: String,
    },
    /// What was done so far. The last summary of a session counts.
    SessionSummary {
        summary: String,
    },
    Commit {
        title: String,
    },
    Decision {
        title: String,
        reason: String,
        topic: Option<String>,
        /// The earlier decision that this one replaces.
        replaces: Option<i64>,
    },
    Note {
        note_type: NoteType,
        title: String,
        body: String,
        topic: Option<String>,
    },
    Correction {
        target: i64,
        change: Change,
        reason: String,
    },
    /// The project got a new identity, such as its first git remote.
    ProjectLinked {
        from: String,
    },
    /// A step that gps took during spec-driven development.
    Activity(Step),
    /// What a requirement of a living spec says from now on.
    Requirement(Version),
    /// The title and purpose of a living spec from now on.
    Capability(Version),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteType {
    Finding,
    Problem,
    Question,
}

impl NoteType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Finding => "finding",
            Self::Problem => "problem",
            Self::Question => "question",
        }
    }
}

/// What a correction does to the event it targets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Change {
    /// Replace the given fields and keep the others. The event's own paths, if it has any,
    /// replace the paths of the target.
    Amend {
        title: Option<String>,
        body: Option<String>,
        topic: Option<String>,
    },
    /// The decision or note no longer applies, and nothing replaces it.
    Withdraw,
    /// The problem or question is settled.
    Resolve,
    /// A decision that is already recorded replaces this one.
    ReplacedBy { by: i64 },
}

/// Where and when an event happened.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// RFC 3339 time. The current time when absent.
    pub at: Option<String>,
    pub project: String,
    pub session: Option<String>,
    pub commit: Option<String>,
    pub paths: Vec<String>,
}

impl Event {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::SessionStarted => "session_started",
            Self::SessionEnded { .. } => "session_ended",
            Self::SessionSummary { .. } => "session_summary",
            Self::Commit { .. } => "commit",
            Self::Decision { .. } => "decision",
            Self::Note { .. } => "note",
            Self::Correction { .. } => "correction",
            Self::ProjectLinked { .. } => "project_linked",
            Self::Activity(_) => "activity",
            Self::Requirement(_) => "requirement",
            Self::Capability(_) => "capability",
        }
    }

    /// Checks that need no database.
    pub(crate) fn validate(&self, ctx: &Context) -> Result<()> {
        ensure!(!ctx.project.trim().is_empty(), "the project is empty");
        match self {
            Self::Decision { title, reason, .. } => {
                ensure!(!title.trim().is_empty(), "a decision needs a title");
                ensure!(!reason.trim().is_empty(), "a decision needs a reason");
            }
            Self::Note { title, .. } => {
                ensure!(!title.trim().is_empty(), "a note needs a title");
            }
            Self::SessionStarted | Self::SessionEnded { .. } => {
                ensure!(ctx.session.is_some(), "a session event needs a session id");
            }
            Self::SessionSummary { summary } => {
                ensure!(ctx.session.is_some(), "a summary needs a session id");
                ensure!(!summary.trim().is_empty(), "the summary is empty");
            }
            Self::Commit { .. } => {
                ensure!(ctx.commit.is_some(), "a commit event needs a commit id");
            }
            Self::Correction {
                change: Change::Amend { title, body, topic },
                ..
            } => {
                ensure!(
                    title.is_some() || body.is_some() || topic.is_some() || !ctx.paths.is_empty(),
                    "the correction changes nothing"
                );
                ensure!(
                    title.as_ref().is_none_or(|t| !t.trim().is_empty()),
                    "the corrected title is empty"
                );
            }
            Self::Activity(_) => {
                ensure!(ctx.session.is_some(), "a gps step needs a session id");
            }
            Self::Requirement(version) | Self::Capability(version) => {
                ensure!(version.capability.is_some(), "a spec needs a capability");
            }
            Self::Correction { .. } | Self::ProjectLinked { .. } => {}
        }
        Ok(())
    }

    /// Everything a person or an agent wrote.
    pub(crate) fn texts(&mut self) -> Vec<&mut String> {
        match self {
            Self::SessionStarted | Self::ProjectLinked { .. } => Vec::new(),
            Self::SessionEnded { summary } | Self::SessionSummary { summary } => vec![summary],
            Self::Commit { title } => vec![title],
            Self::Decision {
                title,
                reason,
                topic,
                ..
            } => [title, reason].into_iter().chain(topic).collect(),
            Self::Note {
                title, body, topic, ..
            } => [title, body].into_iter().chain(topic).collect(),
            Self::Correction { change, reason, .. } => {
                let mut texts = vec![reason];
                if let Change::Amend { title, body, topic } = change {
                    texts.extend([title, body, topic].into_iter().flatten());
                }
                texts
            }
            Self::Activity(step) => step.texts(),
            Self::Requirement(version) | Self::Capability(version) => {
                let Version {
                    capability,
                    title,
                    text,
                    ..
                } = version;
                [title, text].into_iter().chain(capability).collect()
            }
        }
    }

    pub(crate) fn hide_secrets(&mut self) {
        if let Self::Activity(step) = self {
            step.hide_names();
        }
        for text in self.texts() {
            *text = secret::hide(text);
        }
    }

    /// Whether anything that somebody wrote answers to `found`, also the name of a field.
    pub(crate) fn any_text(&mut self, found: impl Fn(&str) -> bool) -> bool {
        if let Self::Activity(step) = self
            && step.any_name(&found)
        {
            return true;
        }
        self.texts().iter().any(|text| found(text))
    }

    /// Removes everything a person wrote, and keeps how events relate.
    pub(crate) fn redact(&mut self) {
        const GONE: &str = "[purged]";
        match self {
            Self::SessionStarted | Self::ProjectLinked { .. } => {}
            Self::SessionEnded { summary } | Self::SessionSummary { summary } => {
                *summary = GONE.into();
            }
            Self::Commit { title } => *title = GONE.into(),
            Self::Decision {
                title,
                reason,
                topic,
                ..
            } => {
                *title = GONE.into();
                *reason = GONE.into();
                *topic = None;
            }
            Self::Note {
                title, body, topic, ..
            } => {
                *title = GONE.into();
                *body = GONE.into();
                *topic = None;
            }
            Self::Correction { change, reason, .. } => {
                *reason = GONE.into();
                if let Change::Amend { title, body, topic } = change {
                    *title = title.as_ref().map(|_| GONE.into());
                    *body = body.as_ref().map(|_| GONE.into());
                    *topic = None;
                }
            }
            Self::Activity(step) => step.redact(GONE),
            Self::Requirement(version) | Self::Capability(version) => {
                version.capability = None;
                version.title = GONE.into();
                version.text = GONE.into();
            }
        }
    }
}
