//! Keeping secrets out of the event log, which can't be edited later.

use std::sync::LazyLock;

use regex::Regex;

const HIDDEN: &str = "[private]";
const OPEN: &str = "<private>";
const CLOSE: &str = "</private>";

/// Formats that are almost never anything but a secret. The first group is kept.
static FORMATS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?s)()-----BEGIN [A-Z ]*PRIVATE KEY-----.*?(?:-----END [A-Z ]*PRIVATE KEY-----|\z)",
        // AWS, GitHub, GitLab, npm, Slack, Google, Stripe, OpenAI and Anthropic.
        r"()\b(?:AKIA|ASIA)[0-9A-Z]{16}\b",
        r"()\bgh[pousr]_[A-Za-z0-9]{30,}",
        r"()\bgithub_pat_[A-Za-z0-9_]{30,}",
        r"()\bglpat-[A-Za-z0-9_-]{20,}",
        r"()\bnpm_[A-Za-z0-9]{36}",
        r"()\bxox[a-z]-[A-Za-z0-9-]{10,}",
        r"()\bAIza[0-9A-Za-z_-]{35}",
        r"()\b[sr]k_(?:live|test)_[A-Za-z0-9]{16,}",
        r"()\bsk-[A-Za-z0-9_-]{20,}",
        // Signed web tokens.
        r"()\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]+",
        // The password in https://user:password@host.
        r"(://[^\s/:@]*:)[^\s/@\[]+@",
        // PASSWORD=value, but not PASSWORD=$NAME or PASSWORD=<value>.
        r#"(?i)((?:password|passwd|pwd|secret|token|api_?key|access_?key|secret_?key)=["']?)[^\s"'$<{\[(][^\s"']{5,}"#,
    ]
    .into_iter()
    .map(|format| Regex::new(format).expect("the format is valid"))
    .collect()
});

/// Replaces marked text and well-known secret formats. Running it twice changes nothing more.
pub(crate) fn hide(text: &str) -> String {
    let mut text = hide_marked(text);
    for format in FORMATS.iter() {
        let end = if format.as_str().ends_with('@') {
            "@"
        } else {
            ""
        };
        text = format
            .replace_all(&text, format!("${{1}}{HIDDEN}{end}"))
            .into_owned();
    }
    text
}

/// Hides what is between private tags. A tag that is never closed hides the rest.
fn hide_marked(text: &str) -> String {
    // Lower case of ASCII letters only, so that positions stay the same.
    let lower = text.to_ascii_lowercase();
    let mut out = String::new();
    let (mut depth, mut at) = (0usize, 0);
    while at < text.len() {
        let rest = &lower[at..];
        let open = rest.find(OPEN).unwrap_or(rest.len());
        let close = rest.find(CLOSE).unwrap_or(rest.len());
        let next = open.min(close);
        if depth == 0 {
            out.push_str(&text[at..at + next]);
        }
        if next == rest.len() {
            break;
        }
        if open < close {
            if depth == 0 {
                out.push_str(HIDDEN);
            }
            depth += 1;
            at += next + OPEN.len();
        } else {
            depth = depth.saturating_sub(1);
            at += next + CLOSE.len();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::hide;

    // scenario: secret-filtering/unclosed tag
    #[test]
    fn marked_text_is_hidden() {
        for (text, want) in [
            ("a <private>x</private> b", "a [private] b"),
            ("a <PRIVATE>x\ny</Private> b", "a [private] b"),
            ("<private>a<private>b</private>c</private>d", "[private]d"),
            ("é <private>é</private> é", "é [private] é"),
            ("a <private>never closed", "a [private]"),
            ("a </private> b", "a  b"),
        ] {
            assert_eq!(hide(text), want);
        }
    }

    #[test]
    fn known_formats_are_hidden_and_the_rest_stays() {
        let long = "a1B2".repeat(10);
        for (text, want) in [
            (format!("key ghp_{long}."), "key [private]."),
            (format!("sk-ant-api03-{long} ok"), "[private] ok"),
            ("id AKIAIOSFODNN7EXAMPLE".into(), "id [private]"),
            (
                "postgres://app:s3cr3t@db/x".into(),
                "postgres://app:[private]@db/x",
            ),
            (
                "DB_PASSWORD=\"s3cr3t!\" set".into(),
                "DB_PASSWORD=\"[private]\" set",
            ),
            (
                "-----BEGIN RSA PRIVATE KEY-----\nabc\n-----END RSA PRIVATE KEY-----\nend".into(),
                "[private]\nend",
            ),
        ] {
            assert_eq!(hide(&text), want);
            assert_eq!(hide(want), want, "hiding twice changes nothing");
        }
    }

    // scenario: secret-filtering/placeholder values
    #[test]
    fn ordinary_text_is_not_touched() {
        for text in [
            "Store the password as an argon2id hash, because token: JWT is not enough",
            "Read PASSWORD=$DB_PASSWORD or API_KEY=<your key> from the environment",
            "max_token=4096, see https://github.com/o/r@v2 and git@github.com:o/r.git",
            "The task-runner-with-a-very-long-name-indeed uses risk-based-sampling-everywhere",
            "http://localhost:8080/a@b",
            "fix commit 0123456789abcdef0123456789abcdef01234567",
        ] {
            assert_eq!(hide(text), text);
        }
    }
}
