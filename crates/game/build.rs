//! Sets `OAR_BUILD`, the build number shown beside the version: the number of
//! commits behind the build and the short hash, such as `142.8525149`.
//!
//! `OAR_BUILD` in the environment overrides it (CI, release builds); outside a
//! git checkout it is `unknown`.

use std::path::Path;
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn from_git() -> Option<String> {
    let count = git(&["rev-list", "--count", "HEAD"])?;
    let hash = git(&["rev-parse", "--short", "HEAD"])?;
    Some(format!("{count}.{hash}"))
}

fn main() {
    println!("cargo:rerun-if-env-changed=OAR_BUILD");
    let build = std::env::var("OAR_BUILD")
        .ok()
        .filter(|b| !b.is_empty())
        .or_else(from_git)
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=OAR_BUILD={build}");

    // Rebuild when the checked-out commit changes: HEAD moves on checkout, and
    // its reflog on every commit, merge and reset. (Worktrees keep their own.)
    // A missing path would make Cargo rerun this script on every build.
    for name in ["HEAD", "logs/HEAD"] {
        if let Some(path) =
            git(&["rev-parse", "--git-path", name]).filter(|p| Path::new(p).exists())
        {
            println!("cargo:rerun-if-changed={path}");
        }
    }
}
