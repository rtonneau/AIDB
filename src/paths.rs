//! The files that entries are about: writing them in one way, and following them when they move.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::project;

/// The checkout that files are looked up in.
pub struct Checkout {
    top: PathBuf,
    /// The folder that paths are given from, relative to the top. Empty at the top.
    from: String,
}

/// A recorded path that is no longer there, and when it was recorded.
pub(crate) struct Missing<'a> {
    pub path: &'a str,
    pub at: &'a str,
}

impl Checkout {
    pub fn new(dir: &Path) -> Self {
        Self {
            top: project::top(dir),
            from: project::below_top(dir),
        }
    }

    /// Writes a path as git does: from the top of the project, with forward slashes.
    ///
    /// A path outside the project stays as it is.
    pub fn normalize(&self, given: &str) -> String {
        let path = given.trim().replace('\\', "/");
        if is_absolute(&path) {
            let whole = |p: &Path| {
                std::fs::canonicalize(p)
                    .ok()
                    .map(|p| project::plain_path(&p).replace('\\', "/"))
            };
            let top = self.top.to_string_lossy().replace('\\', "/");
            return below(&path, &top)
                .or_else(|| below(&path, &whole(&self.top)?))
                .or_else(|| below(&whole(Path::new(&path))?, &whole(&self.top)?))
                .and_then(|rest| tidy(&rest))
                .unwrap_or(path);
        }
        let from_here = tidy(&format!("{}/{path}", self.from));
        let from_top = tidy(&path);
        match (from_here, from_top) {
            // Claude can give paths from the top while it was started in a subfolder.
            (Some(here), Some(top)) if !self.has(&here) && self.has(&top) => top,
            (Some(here), _) => here,
            (None, _) => path,
        }
    }

    pub(crate) fn has(&self, path: &str) -> bool {
        self.top.join(path).exists()
    }

    /// Where git moved these paths to. Leaves out a path that was deleted.
    pub(crate) fn moved(&self, missing: &[Missing]) -> HashMap<String, String> {
        let Some(oldest) = missing.iter().map(|m| m.at).min() else {
            return HashMap::new();
        };
        // The whole day, because a commit's clock can differ a little.
        let since = format!("{}T00:00:00Z", &oldest[..10]);
        let renames = project::renames(&self.top, &since);
        missing
            .iter()
            .filter_map(|m| {
                let place = follow(m.path, &renames, |place| self.has(place))?;
                Some((m.path.to_owned(), place))
            })
            .collect()
    }
}

/// The first place that is there now, given the renames with the oldest first.
fn follow(
    path: &str,
    renames: &[(String, String)],
    exists: impl Fn(&str) -> bool,
) -> Option<String> {
    let mut seen = HashSet::new();
    let mut place = path.to_owned();
    while seen.insert(place.clone()) {
        place = match renames.iter().rev().find(|(old, _)| *old == place) {
            Some((_, new)) => new.clone(),
            None => folder_moved_to(&place, renames)?,
        };
        if exists(&place) {
            return Some(place);
        }
    }
    None
}

/// The folder that most files of this one went to. Git can pair a few files with equal
/// content, such as licenses, with the wrong folder.
fn folder_moved_to(folder: &str, renames: &[(String, String)]) -> Option<String> {
    let mut votes = BTreeMap::new();
    for (old, new) in renames {
        let rest = old.strip_prefix(folder).filter(|r| r.starts_with('/'));
        if let Some(target) = rest.and_then(|rest| new.strip_suffix(rest)) {
            *votes.entry(target).or_insert(0) += 1;
        }
    }
    let (target, _) = votes.into_iter().max_by_key(|(_, count)| *count)?;
    Some(target.to_owned())
}

/// Whether one is the other, or a folder that holds the other.
pub(crate) fn touches(a: &str, b: &str) -> bool {
    below(a, b).is_some() || below(b, a).is_some()
}

/// Whether `path` ends with the whole names in `end`, such as `store.rs` or `src/store.rs`.
pub(crate) fn ends_with(path: &str, end: &str) -> bool {
    let start = path.len().checked_sub(end.len());
    start.is_some_and(|start| {
        path.is_char_boundary(start)
            && same(&path[start..], end)
            && (start == 0 || path[..start].ends_with('/'))
    })
}

/// The part of `path` below `folder`, `.` when they are the same.
fn below(path: &str, folder: &str) -> Option<String> {
    let folder = folder.trim_end_matches('/');
    if folder == "." {
        return (!is_absolute(path)).then(|| path.to_owned());
    }
    let start = path.get(..folder.len()).filter(|s| same(s, folder))?;
    match path[start.len()..].strip_prefix('/') {
        Some(rest) => Some(rest.to_owned()),
        None => (path.len() == start.len()).then(|| ".".to_owned()),
    }
}

/// Windows doesn't tell upper and lower case apart in file names.
fn same(a: &str, b: &str) -> bool {
    a == b || cfg!(windows) && a.eq_ignore_ascii_case(b)
}

fn is_absolute(path: &str) -> bool {
    path.starts_with('/') || path.as_bytes().get(1) == Some(&b':')
}

/// Whether a path from `normalize` is in the project.
pub(crate) fn is_inside(path: &str) -> bool {
    let path = path.replace('\\', "/");
    // A name with a colon at its end is a drive or the start of an address, as in file:///C:/a.
    !is_absolute(&path) && tidy(&path).is_some() && !path.split('/').any(|name| name.ends_with(':'))
}

/// Takes out `.` and `..`. Nothing when the path leaves the project.
fn tidy(path: &str) -> Option<String> {
    let mut names = Vec::new();
    for name in path.split('/') {
        match name {
            "" | "." => {}
            ".." => {
                names.pop()?;
            }
            _ => names.push(name),
        }
    }
    Some(if names.is_empty() {
        ".".to_owned()
    } else {
        names.join("/")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_folders_are_followed_through_several_renames() {
        let renames = [
            ("a/one.rs", "b/one.rs"),
            ("a/two.rs", "b/two.rs"),
            ("a/LICENSE", "other/LICENSE"),
            ("b/one.rs", "c/one.rs"),
            ("b/two.rs", "c/2.rs"),
            ("ab/x.rs", "z/x.rs"),
            ("loop", "pool"),
            ("pool", "loop"),
        ]
        .map(|(old, new)| (old.to_owned(), new.to_owned()));
        let now = ["c", "c/one.rs", "c/2.rs", "other", "other/LICENSE", "z"];
        let place = |path| follow(path, &renames, |place| now.contains(&place));
        assert_eq!(place("a/one.rs").as_deref(), Some("c/one.rs"));
        assert_eq!(place("a/two.rs").as_deref(), Some("c/2.rs"));
        // One license went elsewhere, and ab only starts the same.
        assert_eq!(place("a").as_deref(), Some("c"));
        assert_eq!(place("gone"), None);
        assert_eq!(place("loop"), None);
    }

    #[test]
    fn a_folder_touches_what_is_in_it_and_nothing_else() {
        for (a, b, want) in [
            ("src/a.rs", "src/a.rs", true),
            ("src/a.rs", "src", true),
            ("src", "src/a.rs", true),
            ("src/a.rs", ".", true),
            ("src/a.rs", "src/a", false),
            ("src2/a.rs", "src", false),
            ("é/a", "è", false),
        ] {
            assert_eq!(touches(a, b), want, "{a} {b}");
        }
        assert!(ends_with("src/store.rs", "store.rs"));
        assert!(ends_with("src/store.rs", "src/store.rs"));
        assert!(!ends_with("src/restore.rs", "store.rs"));
    }

    // scenario: file-links/outside the project
    #[test]
    fn a_windows_path_is_written_as_git_does() {
        for (from, given, want) in [
            ("", r"D:\Dev\app\src\a.rs", "src/a.rs"),
            ("", r"D:\Dev\app", "."),
            ("", r"src\net\", "src/net"),
            ("src/", r"..\docs\a.md", "docs/a.md"),
            ("", r"D:\Dev\app2\a.rs", "D:/Dev/app2/a.rs"),
        ] {
            let checkout = Checkout {
                top: "D:/Dev/app".into(),
                from: from.into(),
            };
            assert_eq!(checkout.normalize(given), want, "{given}");
        }
    }

    #[test]
    fn a_path_that_leaves_the_project_is_not_tidied() {
        assert_eq!(tidy("./a//b/../c/").as_deref(), Some("a/c"));
        assert_eq!(tidy("a/..").as_deref(), Some("."));
        assert_eq!(tidy("../a"), None);
    }
}
