//! Which project a folder belongs to, and what git knows about it.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result, ensure};

use crate::store::{Commit, Store};

#[derive(Debug, PartialEq)]
pub struct Project {
    /// The remote address without credentials, or the full path.
    pub key: String,
    /// The full path, also when there is a remote.
    pub path: String,
}

impl Project {
    /// Works out the project of a folder. All worktrees of a repo are one project.
    pub fn find(dir: &Path) -> Result<Self> {
        let full = std::fs::canonicalize(dir)
            .with_context(|| format!("could not find the folder {}", dir.display()))?;
        // git gets the folder as given, because on Windows the full one starts with `\\?\`.
        let root = git(
            dir,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )
        .and_then(|git_dir| {
            let git_dir = Path::new(&git_dir);
            let root = if git_dir.ends_with(".git") {
                git_dir.parent()?
            } else {
                git_dir
            };
            std::fs::canonicalize(root).ok()
        });
        let path = plain_path(root.as_deref().unwrap_or(&full));
        let remote = git(dir, &["remote", "get-url", "origin"]);
        let key = remote.map_or_else(|| path.clone(), |url| remote_key(&url));
        Ok(Self { key, path })
    }

    /// Joins history from before the project had a remote. Returns the current key.
    pub fn register(&self, store: &mut Store) -> Result<String> {
        store.link_project(&self.path, &self.key)?;
        store.current_key(&self.key)
    }
}

/// Adds the commits that are not recorded yet. Returns the project's key and how many.
pub fn sync(store: &mut Store, dir: &Path) -> Result<(String, usize)> {
    let project = Project::find(dir)?.register(store)?;
    let added = store.append_commits(&project, &commits(dir)?)?;
    Ok((project, added))
}

/// The top folder of the checkout that `dir` is in, or `dir` itself outside a repo.
pub fn top(dir: &Path) -> PathBuf {
    git(dir, &["rev-parse", "--show-toplevel"]).map_or_else(|| dir.to_path_buf(), PathBuf::from)
}

/// The part of `dir` below the top folder. Empty at the top and outside a repo.
pub(crate) fn below_top(dir: &Path) -> String {
    git(dir, &["rev-parse", "--show-prefix"]).unwrap_or_default()
}

/// The files that commits since then renamed, as old and new path, oldest first.
pub(crate) fn renames(dir: &Path, since: &str) -> Vec<(String, String)> {
    let since = format!("--since={since}");
    let args = [
        "log",
        "--reverse",
        "--no-show-signature",
        "-M",
        "--diff-filter=R",
        "--name-status",
        "-z",
        "--format=",
        &since,
    ];
    let out = git(dir, &args).unwrap_or_default();
    let mut parts = out.split('\0').map(|part| part.trim_start_matches('\n'));
    let mut renames = Vec::new();
    while let Some(part) = parts.next() {
        if part.starts_with('R')
            && let (Some(old), Some(new)) = (parts.next(), parts.next())
        {
            renames.push((old.to_owned(), new.to_owned()));
        }
    }
    renames
}

/// The commit that is checked out, if any.
pub fn head(dir: &Path) -> Option<String> {
    git(dir, &["rev-parse", "--verify", "--quiet", "HEAD"])
}

/// All commits on the current branch, oldest first. Empty outside a repo.
pub fn commits(dir: &Path) -> Result<Vec<Commit>> {
    if head(dir).is_none() {
        return Ok(Vec::new());
    }
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "log",
            "--reverse",
            "--no-show-signature",
            "--format=%H%x1f%cI%x1f%s",
        ])
        .output()
        .context("could not run git")?;
    ensure!(
        out.status.success(),
        "git log failed: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\u{1f}');
            Some(Commit {
                sha: parts.next()?.into(),
                at: parts.next()?.into(),
                title: parts.next()?.into(),
            })
        })
        .collect())
}

pub(crate) fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !text.is_empty()).then_some(text)
}

/// Forward slashes and no `\\?\` prefix, so that one folder has one spelling.
pub(crate) fn plain_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if !cfg!(windows) {
        return text.into_owned();
    }
    let text = match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned(),
    };
    text.replace('\\', "/")
}

/// Gives the HTTPS and SSH addresses of a repo the same key, and drops credentials.
fn remote_key(url: &str) -> String {
    let url = url.trim();
    let trimmed = |s: &str| {
        let s = s.trim_end_matches('/');
        s.strip_suffix(".git").unwrap_or(s).to_owned()
    };
    let (host, path) = if let Some((scheme, rest)) = url.split_once("://") {
        if scheme.eq_ignore_ascii_case("file") {
            return trimmed(url);
        }
        rest.split_once('/').unwrap_or((rest, ""))
    } else {
        match url.split_once(':') {
            // `C:\repo` and `C:/repo` are Windows paths, not hosts.
            Some((host, path)) if host.len() > 1 && !host.contains(['/', '\\']) => (host, path),
            _ => return trimmed(url),
        }
    };
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let host = host.split_once(':').map_or(host, |(host, _port)| host);
    let path = path.split(['?', '#']).next().unwrap_or(path);
    format!(
        "{}/{}",
        host.to_ascii_lowercase(),
        trimmed(path.trim_start_matches('/'))
    )
}

#[cfg(test)]
mod tests {
    use super::remote_key;

    // scenario: project-identity/same remote written two ways
    // scenario: project-identity/credentials in the address
    #[test]
    fn every_address_of_a_repo_has_one_key_without_credentials() {
        for url in [
            "https://github.com/Owner/repo.git",
            "https://github.com/Owner/repo/",
            "https://user:secret-token@GitHub.com/Owner/repo.git",
            "git@github.com:Owner/repo.git",
            "ssh://git@github.com:22/Owner/repo",
        ] {
            assert_eq!(remote_key(url), "github.com/Owner/repo", "{url}");
        }
    }

    #[test]
    fn a_folder_can_be_a_remote() {
        assert_eq!(remote_key("C:/repos/a.git"), "C:/repos/a");
        assert_eq!(remote_key("/srv/git/a.git"), "/srv/git/a");
        assert_eq!(remote_key("../a"), "../a");
    }
}
