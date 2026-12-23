use std::path::Path;
use std::process::Command;

struct Cli {
    home: tempfile::TempDir,
    repo: tempfile::TempDir,
}

impl Cli {
    fn new() -> Self {
        let cli = Self {
            home: tempfile::tempdir().unwrap(),
            repo: tempfile::tempdir().unwrap(),
        };
        cli.git(&["init", "-q"]);
        cli.commit("First commit");
        cli
    }

    fn git(&self, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(self.repo.path())
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .status()
            .unwrap();
        assert!(ok.success());
    }

    fn commit(&self, title: &str) {
        self.git(&["commit", "-q", "--allow-empty", "-m", title]);
    }

    fn run_in(&self, dir: &Path, args: &[&str]) -> (bool, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_aidb"))
            .args(args)
            .current_dir(dir)
            .env("AIDB_PATH", self.home.path().join("new folder/aidb.db"))
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    }

    fn run(&self, args: &[&str]) -> String {
        let (ok, text) = self.run_in(self.repo.path(), args);
        assert!(ok, "{args:?}: {text}");
        text
    }
}

#[test]
fn record_replace_and_recall() {
    let cli = Cli::new();
    assert!(cli.run(&["overview"]).contains("Nothing is recorded"));
    let args = [
        "record",
        "decision",
        "Use Postgres",
        "--reason",
        "Known",
        "--topic",
        "storage",
    ];
    assert_eq!(cli.run(&args), "Recorded #1\n");
    let args = [
        "record",
        "decision",
        "Use SQLite",
        "--reason",
        "Local",
        "--topic",
        "storage",
    ];
    assert!(cli.run(&args).contains("aidb record replace <ID> --by 2"));
    cli.run(&["record", "replace", "1", "--by", "2"]);
    let found = cli.run(&["recall", "which", "Postgres?"]);
    assert!(found.contains("REPLACED by #2 Use SQLite"), "{found}");
    let elsewhere = tempfile::tempdir().unwrap();
    let (_, found) = cli.run_in(elsewhere.path(), &["recall", "postgres"]);
    assert!(found.contains("Nothing found"));
    let (_, found) = cli.run_in(elsewhere.path(), &["recall", "--all", "postgres"]);
    assert!(found.contains("Use Postgres"));
}

#[test]
fn sync_adds_only_new_commits_and_survives_a_new_remote() {
    let cli = Cli::new();
    assert_eq!(cli.run(&["sync"]), "Added 1 commits\n");
    cli.commit("Second \"quoted\" é commit");
    assert_eq!(cli.run(&["sync"]), "Added 1 commits\n");
    cli.git(&[
        "remote",
        "add",
        "origin",
        "https://me:token123@github.com/o/app.git",
    ]);
    assert_eq!(cli.run(&["sync"]), "Added 0 commits\n");
    let overview = cli.run(&["overview"]);
    assert!(
        overview.starts_with("# github.com/o/app\n2 events"),
        "{overview}"
    );
    assert!(overview.contains("Second \"quoted\" é commit"));
}

#[test]
fn a_worktree_and_a_subfolder_are_the_same_project() {
    let cli = Cli::new();
    cli.run(&["record", "finding", "Slow start"]);
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("tree");
    cli.git(&["worktree", "add", "-q", tree.to_str().unwrap()]);
    let sub = tree.join("sub");
    std::fs::create_dir(&sub).unwrap();
    assert!(cli.run_in(&sub, &["overview"]).1.contains("Slow start"));
}

#[test]
fn it_works_outside_a_repo_and_in_one_without_commits() {
    let cli = Cli::new();
    let plain = tempfile::tempdir().unwrap();
    assert_eq!(cli.run_in(plain.path(), &["sync"]).1, "Added 0 commits\n");
    assert!(cli.run_in(plain.path(), &["record", "question", "Why?"]).0);
    let ok = Command::new("git")
        .args(["init", "-q"])
        .current_dir(plain.path())
        .status();
    assert!(ok.unwrap().success());
    assert_eq!(cli.run_in(plain.path(), &["sync"]).1, "Added 0 commits\n");
    assert!(cli.run_in(plain.path(), &["overview"]).1.contains("Why?"));
}

#[test]
fn purge_asks_for_confirmation() {
    let cli = Cli::new();
    cli.run(&["record", "finding", "secret"]);
    assert!(!cli.run_in(cli.repo.path(), &["purge", "1"]).0);
    assert!(cli.run(&["overview"]).contains("secret"));
    cli.run(&["purge", "1", "--yes"]);
    assert!(!cli.run(&["overview"]).contains("secret"));
}
