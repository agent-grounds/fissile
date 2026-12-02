//! Compile-time guards for the public shapes preserved by this release.

use fissile::check::{self, BaseCheckOptions, CheckOptions, Run};
use fissile::cli::{CommandError, Loaded};
use fissile::config::ConfigError;
use fissile::init::{Action, HookStatus, InitError, Outcome, Report};

#[allow(dead_code)]
fn rebuild_loaded(loaded: Loaded) -> Loaded {
    let Loaded {
        config,
        source,
        checker,
        registries,
        root,
        soft_registry,
        hard_registry,
    } = loaded;
    Loaded {
        config,
        source,
        checker,
        registries,
        root,
        soft_registry,
        hard_registry,
    }
}

#[allow(dead_code)]
fn classify_config_error(error: ConfigError) -> &'static str {
    match error {
        ConfigError::Io { .. } => "io",
        ConfigError::Parse { .. } => "parse",
        ConfigError::UnsupportedVersion { .. } => "version",
        ConfigError::EmptyInclude { .. } => "include",
        ConfigError::UnknownMessage { .. } => "message",
        ConfigError::MissingMessage { .. } => "missing-message",
        ConfigError::Engine(_) => "engine",
        ConfigError::InFile { .. } => "file",
    }
}

#[allow(dead_code)]
fn classify_hook_status(status: HookStatus) -> &'static str {
    match status {
        HookStatus::Installed => "installed",
        HookStatus::SkippedNotGit => "not-git",
        HookStatus::SkippedByFlag => "by-flag",
    }
}

#[allow(dead_code)]
fn classify_init_error(error: InitError) -> &'static str {
    match error {
        InitError::Io(_) => "io",
        InitError::UnsupportedBlock { .. } => "unsupported-block",
        InitError::NotAGitRepo { .. } => "not-git",
    }
}

#[allow(dead_code)]
fn rebuild_init_report(report: Report) -> Report {
    let Report {
        outcomes,
        config,
        dry_run,
        hook,
        entrypoints,
        deprecation,
    } = report;
    Report {
        outcomes,
        config,
        dry_run,
        hook,
        entrypoints,
        deprecation,
    }
}

#[allow(dead_code)]
fn rebuild_init_outcome(outcome: Outcome) -> Outcome {
    let Outcome { path, action } = outcome;
    let _: Action = action;
    Outcome { path, action }
}

/// The base mode is additive: `CheckOptions` and `check::run` keep their shape
/// beside `BaseCheckOptions` and `check::run_base` (§FS-004-check-audit.1.5).
#[allow(dead_code)]
fn run_both(options: CheckOptions, base: BaseCheckOptions) -> bool {
    let CheckOptions {
        root,
        config_path,
        staged,
        format,
        no_color,
        paths,
    } = options;
    let snapshot: Result<Run, CommandError> = check::run(&CheckOptions {
        root,
        config_path,
        staged,
        format,
        no_color,
        paths,
    });
    let BaseCheckOptions {
        root,
        config_path,
        base,
        format,
        no_color,
    } = base;
    let branch: Result<Run, CommandError> = check::run_base(&BaseCheckOptions {
        root,
        config_path,
        base,
        format,
        no_color,
    });
    snapshot.is_ok() && branch.is_ok()
}

#[test]
fn public_shapes_remain_exhaustive() {
    let _ = rebuild_loaded;
    let _ = classify_config_error;
    let _ = classify_hook_status;
    let _ = classify_init_error;
    let _ = rebuild_init_report;
    let _ = rebuild_init_outcome;
    let _ = run_both;
}
