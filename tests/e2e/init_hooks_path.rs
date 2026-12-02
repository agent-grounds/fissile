//! Redirected-hook behavior for `fissile init` (§FS-002-init.5,
//! §FS-002-init.6), exercised through real Git repositories.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use fissile::init::{self, HookMode, HookStatus, InitOptions};

const OLD_PROMISE: &str = "Commit a change to see the pre-commit hook run fissile check --staged.";
const REDIRECTED_STEP: &str = "core.hooksPath is set; the managed hook was not installed. \
    Wire fissile check --staged into the existing hook flow.";
const NO_HOOK_STEP: &str = "--no-hook skipped the managed hook; wire fissile check \
    --staged into your commit flow — a hook manager or core.hooksPath, if this repo uses one.";
const PUBLIC_SKIPPED_STEP: &str = "The managed hook was not installed. Wire fissile check \
    --staged into your commit flow, including core.hooksPath if configured.";

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    scratch: PathBuf,
    main: PathBuf,
    checkout: PathBuf,
    global_config: PathBuf,
    common_hook: PathBuf,
    effective_hook: PathBuf,
}

impl Fixture {
    fn new(tag: &str, linked_worktree: bool, redirected: bool) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let scratch = std::env::temp_dir().join(format!(
            "fissile-116-init-hooks-{tag}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&scratch);
        let main = scratch.join("main");
        let checkout = if linked_worktree {
            scratch.join("worktree")
        } else {
            main.clone()
        };
        let global_config = scratch.join("global.gitconfig");
        fs::create_dir_all(&main).expect("create main checkout");
        fs::write(&global_config, "").expect("create empty global config");

        git(&main, &global_config, &["init", "-q"]);
        if linked_worktree {
            git(
                &main,
                &global_config,
                &[
                    "-c",
                    "user.email=e2e@fissile.invalid",
                    "-c",
                    "user.name=e2e",
                    "-c",
                    "commit.gpgsign=false",
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    "base",
                ],
            );
        }
        if redirected {
            git(
                &main,
                &global_config,
                &["config", "core.hooksPath", ".githooks"],
            );
        }
        if linked_worktree {
            git(
                &main,
                &global_config,
                &[
                    "worktree",
                    "add",
                    "-q",
                    checkout.to_str().expect("utf-8 worktree path"),
                    "-b",
                    "issue-116",
                ],
            );
        }

        let common_dir = git_stdout(
            &checkout,
            &global_config,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        );
        let effective_dir = git_stdout(
            &checkout,
            &global_config,
            &["rev-parse", "--path-format=absolute", "--git-path", "hooks"],
        );
        if redirected {
            assert_ne!(
                PathBuf::from(&common_dir).join("hooks"),
                PathBuf::from(&effective_dir),
                "the fixture must redirect Git away from the common hooks directory"
            );
        }
        fs::create_dir_all(&effective_dir).expect("create effective hooks directory");

        Self {
            scratch,
            main,
            checkout,
            global_config,
            common_hook: PathBuf::from(common_dir).join("hooks/pre-commit"),
            effective_hook: PathBuf::from(effective_dir).join("pre-commit"),
        }
    }

    fn init(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_fissile"))
            .current_dir(&self.checkout)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", &self.global_config)
            .args(args)
            .output()
            .expect("fissile init runs")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.scratch);
    }
}

fn git(root: &Path, global_config: &Path, args: &[&str]) -> Output {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", global_config)
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn git_stdout(root: &Path, global_config: &Path, args: &[&str]) -> String {
    String::from_utf8(git(root, global_config, args).stdout)
        .expect("git output is utf-8")
        .trim()
        .to_owned()
}

fn hook_report(stderr: &str) -> Option<&str> {
    const PREFIXES: [&str; 8] = [
        "wrote ",
        "appended ",
        "updated ",
        "exists ",
        "would-write ",
        "would-append ",
        "would-update ",
        "would-exist ",
    ];
    stderr.lines().find(|line| {
        PREFIXES.iter().any(|prefix| line.starts_with(prefix)) && line.ends_with("pre-commit")
    })
}

fn redirected_problems(fixture: &Fixture, output: &Output) -> Vec<String> {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut problems = Vec::new();
    if !output.status.success() {
        problems.push(format!("automatic init exited {:?}", output.status.code()));
    }
    if !stderr.contains(REDIRECTED_STEP) {
        problems.push(format!("stderr missing {REDIRECTED_STEP:?}"));
    }
    if stderr.contains(OLD_PROMISE) {
        problems.push(format!("stderr still promises {OLD_PROMISE:?}"));
    }
    if let Some(line) = hook_report(&stderr) {
        problems.push(format!("stderr still plans the inactive hook: {line}"));
    }
    if fixture.common_hook.exists() {
        problems.push(format!(
            "inactive common-directory hook was written: {}",
            fixture.common_hook.display()
        ));
    }
    if fixture.effective_hook.exists() {
        problems.push(format!(
            "configured hook path was mutated: {}",
            fixture.effective_hook.display()
        ));
    }
    if problems.is_empty() {
        problems
    } else {
        problems.push(format!("stderr was:\n{stderr}"));
        problems
    }
}

fn assert_redirected_auto(tag: &str, linked_worktree: bool, dry_run: bool) {
    let fixture = Fixture::new(tag, linked_worktree, true);
    let mut args = vec!["init", "--agents-md"];
    if dry_run {
        args.push("--dry-run");
    }
    let output = fixture.init(&args);
    let problems = redirected_problems(&fixture, &output);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Automatic init leaves a plain checkout's configured hook flow alone and
/// reports the missing managed gate (§FS-002-init.5, §FS-002-init.6).
#[test]
fn automatic_init_skips_a_plain_checkout_with_core_hooks_path() {
    assert_redirected_auto("plain", false, false);
}

/// Library callers lose the private redirect cause, but their public report
/// still describes the absent gate without inventing `--no-hook`
/// (§FS-002-init.5).
#[test]
fn public_report_is_truthful_for_redirected_automatic_init() {
    let fixture = Fixture::new("public-redirected", false, true);
    let mut options = InitOptions::new(&fixture.checkout);
    options.agents.agents_md = true;

    let report = init::run(&options).expect("public init succeeds");
    assert_eq!(report.hook, HookStatus::SkippedByFlag);
    let rendered = report.render();
    assert!(rendered.contains(PUBLIC_SKIPPED_STEP), "{rendered}");
    assert!(!rendered.contains("--no-hook"), "{rendered}");
}

/// The same public status reached through an actual `--no-hook` request uses
/// wording that remains true without claiming which skip cause applied
/// (§FS-002-init.5).
#[test]
fn public_report_is_truthful_for_explicit_no_hook() {
    let fixture = Fixture::new("public-no-hook", false, false);
    let mut options = InitOptions::new(&fixture.checkout);
    options.agents.agents_md = true;
    options.hook = HookMode::Never;

    let report = init::run(&options).expect("public init succeeds");
    assert_eq!(report.hook, HookStatus::SkippedByFlag);
    let rendered = report.render();
    assert!(rendered.contains(PUBLIC_SKIPPED_STEP), "{rendered}");
    assert!(!rendered.contains("--no-hook"), "{rendered}");
}

/// Dry-run plans no inactive or configured hook in a plain checkout and makes
/// no promise that a commit will run one (§FS-002-init.5, §FS-002-init.6).
#[test]
fn dry_run_skips_a_plain_checkout_with_core_hooks_path() {
    assert_redirected_auto("plain-dry", false, true);
}

/// Effective shared configuration redirects hooks in a linked worktree, so
/// automatic init leaves both destinations untouched (§FS-002-init.5,
/// §FS-002-init.6).
#[test]
fn automatic_init_skips_a_linked_worktree_with_core_hooks_path() {
    assert_redirected_auto("worktree", true, false);
}

/// A linked worktree dry-run reports the configured flow rather than planning
/// the main checkout's inactive hook (§FS-002-init.5, §FS-002-init.6).
#[test]
fn dry_run_skips_a_linked_worktree_with_core_hooks_path() {
    assert_redirected_auto("worktree-dry", true, true);
}

/// Explicit `--hook` cannot claim success when `core.hooksPath` owns the hook
/// flow; it refuses with the same actionable explanation (§FS-002-init.5,
/// §FS-002-init.6).
#[test]
fn explicit_hook_refuses_core_hooks_path() {
    let fixture = Fixture::new("explicit", false, true);
    let output = fixture.init(&["init", "--agents-md", "--hook"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut problems = Vec::new();
    if output.status.success() {
        problems.push("fissile init --hook exited 0, expected nonzero".to_owned());
    }
    if !stderr.contains(REDIRECTED_STEP) {
        problems.push(format!("stderr missing {REDIRECTED_STEP:?}"));
    }
    if stderr.contains(OLD_PROMISE) {
        problems.push(format!("stderr still promises {OLD_PROMISE:?}"));
    }
    if let Some(line) = hook_report(&stderr) {
        problems.push(format!("stderr reports an inactive hook: {line}"));
    }
    if fixture.common_hook.exists() {
        problems.push("inactive common-directory hook was written".to_owned());
    }
    if fixture.effective_hook.exists() {
        problems.push("configured hook path was mutated".to_owned());
    }
    assert!(
        problems.is_empty(),
        "{}\nstderr was:\n{stderr}",
        problems.join("\n")
    );
}

/// `--no-hook` does not mistake an old managed block in the inactive common
/// directory for a gate Git will run (§FS-002-init.5, §FS-002-init.6).
#[test]
fn no_hook_ignores_an_inactive_common_directory_block() {
    let fixture = Fixture::new("no-hook", false, true);
    fs::create_dir_all(fixture.common_hook.parent().unwrap()).unwrap();
    let old = "#!/bin/sh\n# >>> fissile managed block (v1) >>>\nfissile check --staged || exit 1\n# <<< fissile managed block (v1) <<<\n";
    fs::write(&fixture.common_hook, old).unwrap();

    let output = fixture.init(&["init", "--agents-md", "--exceptions", "--no-hook"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "init failed:\n{stderr}");
    assert!(stderr.contains(NO_HOOK_STEP), "stderr was:\n{stderr}");
    assert!(!stderr.contains(OLD_PROMISE), "stderr was:\n{stderr}");
    assert_eq!(fs::read_to_string(&fixture.common_hook).unwrap(), old);
    assert!(!fixture.effective_hook.exists());
}

/// Failure to read Git's effective setting is not the same as an unset
/// `core.hooksPath` and must not select ordinary installation
/// (§FS-002-init.6).
#[test]
fn core_hooks_path_query_failure_does_not_install() {
    let fixture = Fixture::new("query-failure", false, false);
    fs::write(fixture.main.join(".git/config"), "[broken\n").unwrap();

    let output = fixture.init(&["init", "--agents-md"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut problems = Vec::new();
    if output.status.success() {
        problems.push("init exited 0 after Git's configuration query should fail".to_owned());
    }
    if !stderr.contains("core.hooksPath") {
        problems.push("the error does not identify the setting it could not query".to_owned());
    }
    if fixture.common_hook.exists() {
        problems.push("query failure silently selected the ordinary hook install".to_owned());
    }
    assert!(
        problems.is_empty(),
        "{}\nstderr was:\n{stderr}",
        problems.join("\n")
    );
}

/// With no effective `core.hooksPath`, init retains the ordinary common-hook
/// placement and invitation (§FS-002-init.5, §FS-002-init.6).
#[test]
fn unset_core_hooks_path_preserves_the_common_hook() {
    let fixture = Fixture::new("unset", false, false);
    let output = fixture.init(&["init", "--agents-md"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "init failed:\n{stderr}");
    assert!(fixture.common_hook.exists());
    assert!(stderr.contains(OLD_PROMISE), "stderr was:\n{stderr}");
    assert!(hook_report(&stderr).is_some(), "stderr was:\n{stderr}");
}
