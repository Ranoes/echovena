use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Result};
use self_update::cargo_crate_version;
use serde::{Deserialize, Serialize};

/// How the running binary was installed, used to choose the right upgrade command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallMethod {
  Winget,
  Chocolatey,
  Scoop,
  Homebrew,
  Standalone,
}

impl InstallMethod {
  pub fn display_name(self) -> &'static str {
    match self {
      Self::Winget => "Winget",
      Self::Chocolatey => "Chocolatey",
      Self::Scoop => "Scoop",
      Self::Homebrew => "Homebrew",
      Self::Standalone => "Standalone",
    }
  }

  pub fn upgrade_command(self) -> &'static str {
    match self {
      Self::Winget => "winget upgrade Ranoes.EchoVena",
      Self::Chocolatey => "choco upgrade echovena",
      Self::Scoop => "scoop update echovena",
      Self::Homebrew => "brew upgrade echovena",
      Self::Standalone => "echovena update",
    }
  }
}

/// Infer the installation channel from an executable path.
pub fn detect_install_method(exe_path: &std::path::Path) -> InstallMethod {
  let normalized = exe_path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
  if normalized.contains("winget/packages") || normalized.contains("winget/links") {
    InstallMethod::Winget
  } else if normalized.contains("chocolatey") {
    InstallMethod::Chocolatey
  } else if normalized.contains("scoop/apps") {
    InstallMethod::Scoop
  } else if normalized.contains("/homebrew/")
    || normalized.contains("/cellar/")
    || normalized.contains("/linuxbrew/")
  {
    InstallMethod::Homebrew
  } else {
    InstallMethod::Standalone
  }
}

/// Detect how the currently running `echovena` binary was installed.
pub fn current_install_method() -> InstallMethod {
  std::env::current_exe()
    .ok()
    .map(|p| detect_install_method(&p))
    .unwrap_or(InstallMethod::Standalone)
}

/// Information about an available update
#[derive(Clone, Debug)]
pub struct UpdateInfo {
  pub current_version: String,
  pub latest_version: String,
  pub release_notes: Vec<String>,
  pub release_url: String,
  pub install_method: InstallMethod,
  pub upgrade_command: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct UpdateDismissedState {
  dismissed_version: String,
}

fn update_dismissed_file_path() -> Option<PathBuf> {
  use crate::core::user_config::UserConfig;
  UserConfig::get_app_config_dir().map(|dir| dir.join("update_dismissed.json"))
}

pub fn is_version_dismissed(version: &str) -> bool {
  let target = version.trim_start_matches('v');
  let Some(path) = update_dismissed_file_path() else {
    return false;
  };
  std::fs::read_to_string(path)
    .ok()
    .and_then(|s| serde_json::from_str::<UpdateDismissedState>(&s).ok())
    .is_some_and(|state| state.dismissed_version.trim_start_matches('v') == target)
}

pub fn dismiss_update_version(version: &str) {
  let Some(path) = update_dismissed_file_path() else {
    return;
  };
  if let Some(parent) = path.parent() {
    let _ = std::fs::create_dir_all(parent);
  }
  let state = UpdateDismissedState {
    dismissed_version: version.trim_start_matches('v').to_string(),
  };
  if let Ok(json) = serde_json::to_string(&state) {
    let _ = std::fs::write(path, json);
  }
}

/// Clean GitHub release body markdown into concise lines for terminal and TUI display.
pub fn format_release_notes(body: Option<&str>) -> Vec<String> {
  let Some(raw) = body else {
    return vec!["See GitHub release for full changelog.".to_string()];
  };
  let mut lines: Vec<String> = raw
    .lines()
    .map(|line| {
      let trimmed = line.trim_end();
      let leading = trimmed.len() - trimmed.trim_start().len();
      let content = trimmed.trim_start();
      if let Some(rest) = content
        .strip_prefix("- ")
        .or_else(|| content.strip_prefix("* "))
      {
        format!("{}• {}", " ".repeat(leading), rest)
      } else {
        trimmed.to_string()
      }
    })
    .collect();

  while lines.first().is_some_and(|l| l.trim().is_empty()) {
    lines.remove(0);
  }
  while lines.last().is_some_and(|l| l.trim().is_empty()) {
    lines.pop();
  }

  if lines.is_empty() {
    return vec!["See GitHub release for full changelog.".to_string()];
  }
  if lines.len() > 60 {
    lines.truncate(60);
    lines.push("… (truncated — see GitHub release for full notes)".to_string());
  }
  lines
}

#[derive(Debug, Serialize, Deserialize)]
struct UpdatePendingState {
  pending_version: String,
  detected_at_secs: u64,
}

fn update_state_file_path() -> Option<PathBuf> {
  use crate::core::user_config::UserConfig;
  UserConfig::get_app_config_dir().map(|dir| dir.join("update_pending.json"))
}

#[allow(dead_code)]
pub enum UpdateOutcome {
  /// Update was installed; contains the new version string
  Installed(String),
  /// Update is available but waiting for the delay to elapse
  Pending {
    version: String,
    secs_remaining: u64,
  },
  /// Already up to date
  UpToDate,
}

/// Check for updates in the background (non-blocking)
/// Returns Some(UpdateInfo) if a newer, non-dismissed update is available, None otherwise.
pub fn check_for_update_silent() -> Option<UpdateInfo> {
  let current_version = cargo_crate_version!();

  let mut builder = self_update::backends::github::Update::configure();
  builder
    .repo_owner("Ranoes")
    .repo_name("echovena")
    .bin_name(platform_bin_name())
    .current_version(current_version);
  if let Some(prefix) = current_platform_prefix() {
    builder.target(prefix);
  }
  let status = builder.build().ok()?;

  let latest = status.get_latest_release().ok()?;
  let latest_version = latest.version.trim_start_matches('v').to_string();

  if !is_newer(current_version, &latest_version) || is_version_dismissed(&latest_version) {
    return None;
  }

  let install_method = current_install_method();
  let upgrade_command = install_method.upgrade_command().to_string();
  let release_url = format!(
    "https://github.com/Ranoes/echovena/releases/tag/v{}",
    latest_version
  );

  Some(UpdateInfo {
    current_version: current_version.to_string(),
    latest_version,
    release_notes: format_release_notes(latest.body.as_deref()),
    release_url,
    install_method,
    upgrade_command,
  })
}

/// Returns the artifact prefix used in release asset names for the current platform.
/// Mirrors the `artifact_prefix` matrix in `.github/workflows/cd.yml`.
fn current_platform_prefix() -> Option<&'static str> {
  platform_prefix(std::env::consts::OS, std::env::consts::ARCH)
}

/// Maps (OS, arch) to the release artifact prefix published by cd.yml; must
/// cover every target that workflow builds.
fn platform_prefix(os: &str, arch: &str) -> Option<&'static str> {
  match (os, arch) {
    ("linux", "x86_64") => Some("linux-x86_64"),
    ("linux", "aarch64") => Some("linux-aarch64"),
    ("macos", "x86_64") => Some("macos-x86_64"),
    ("macos", "aarch64") => Some("macos-aarch64"),
    ("windows", "x86_64") => Some("windows-x86_64"),
    _ => None,
  }
}

/// Release asset names that list SHA-256 digests in `sha256sum` format.
const CHECKSUMS_ASSETS: [&str; 2] = ["SHA256SUMS.txt", "checksums.txt"];

fn platform_bin_name() -> &'static str {
  if cfg!(windows) {
    "echovena.exe"
  } else {
    "echovena"
  }
}

fn find_checksum_asset_name(asset_names: &[&str]) -> Option<&'static str> {
  CHECKSUMS_ASSETS
    .into_iter()
    .find(|candidate| asset_names.iter().any(|name| name == candidate))
}

fn platform_asset_name(os: &str, arch: &str) -> Option<String> {
  let prefix = platform_prefix(os, arch)?;
  let ext = if os == "windows" { "zip" } else { "tar.gz" };
  Some(format!("echovena-{prefix}.{ext}"))
}

/// Finds the hash of `asset_name` in a `sha256sum` listing, text or binary mode.
fn checksum_for(listing: &str, asset_name: &str) -> Option<String> {
  listing.lines().find_map(|line| {
    let (hash, name) = line.trim_end().split_once(char::is_whitespace)?;
    let name = name.trim_start().trim_start_matches('*');
    (name == asset_name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()))
      .then(|| hash.to_ascii_lowercase())
  })
}

/// The pinned update skips self_update's own version check, so an rc or dev build must not be downgraded.
fn is_newer(current: &str, latest: &str) -> bool {
  self_update::version::bump_is_greater(current, latest).unwrap_or(false)
}

/// Pinned to `tag`, because an unpinned self_update can pick a prerelease nobody checked.
fn pinned_updater(
  tag: &str,
  current_version: &str,
  interactive: bool,
) -> Result<Box<dyn self_update::update::ReleaseUpdate>> {
  let mut builder = self_update::backends::github::Update::configure();
  builder
    .repo_owner("Ranoes")
    .repo_name("echovena")
    .bin_name(platform_bin_name())
    .show_download_progress(interactive)
    .no_confirm(!interactive)
    .current_version(current_version)
    .target_version_tag(&format!("v{}", tag.trim_start_matches('v')));
  if let Some(prefix) = current_platform_prefix() {
    builder.target(prefix);
  }
  Ok(builder.build()?)
}

/// Downloads the release asset for this platform, verifies its SHA-256 against the
/// release's `checksums.txt`, and returns `Err` if the hash does not match or is not
/// listed.  Called before the update so a compromised asset is rejected before the
/// binary is replaced.
fn verify_release_checksum(release: &self_update::update::Release) -> Result<()> {
  use sha2::Digest;

  let asset_name = platform_asset_name(std::env::consts::OS, std::env::consts::ARCH)
    .ok_or_else(|| anyhow!("unsupported platform, cannot verify update checksum"))?;

  let asset = release
    .assets
    .iter()
    .find(|a| a.name == asset_name)
    .ok_or_else(|| anyhow!("release asset '{}' not found", asset_name))?;

  let names: Vec<&str> = release.assets.iter().map(|a| a.name.as_str()).collect();
  let checksum_asset_name = find_checksum_asset_name(&names)
    .ok_or_else(|| anyhow!("no SHA256SUMS.txt or checksums.txt found, skipping update"))?;

  let checksum_asset = release
    .assets
    .iter()
    .find(|a| a.name == checksum_asset_name)
    .ok_or_else(|| anyhow!("'{}' not found, skipping update", checksum_asset_name))?;

  // GitHub's API rejects requests without a User-Agent with 403, and asset URLs
  // return JSON metadata instead of the file unless Accept is application/octet-stream.
  let client = reqwest::blocking::Client::builder()
    .user_agent(concat!("echovena/", env!("CARGO_PKG_VERSION")))
    .timeout(std::time::Duration::from_secs(60))
    .build()?;

  let checksum_text = client
    .get(&checksum_asset.download_url)
    .header(reqwest::header::ACCEPT, "application/octet-stream")
    .send()?
    .error_for_status()?
    .text()?;

  let expected_hash = checksum_for(&checksum_text, &asset_name)
    .ok_or_else(|| anyhow!("'{}' has no SHA-256 for '{}'", checksum_asset_name, asset_name))?;

  let binary_bytes = client
    .get(&asset.download_url)
    .header(reqwest::header::ACCEPT, "application/octet-stream")
    .send()?
    .error_for_status()?
    .bytes()?;

  let actual_hash = hex::encode(sha2::Sha256::digest(&binary_bytes));

  if actual_hash != expected_hash {
    bail!(
      "checksum mismatch for '{}': expected {}, got {}",
      asset_name,
      expected_hash,
      actual_hash
    );
  }

  Ok(())
}

/// Convert self_update::Status to UpdateOutcome
fn status_to_outcome(status: self_update::Status) -> UpdateOutcome {
  match status {
    self_update::Status::UpToDate(_) => UpdateOutcome::UpToDate,
    self_update::Status::Updated(v) => UpdateOutcome::Installed(v),
  }
}

/// Silently check for, download, and install an update, respecting an optional delay.
/// Returns Ok(UpdateOutcome::Installed(v)) if updated, Ok(UpdateOutcome::Pending{..}) if
/// a new version was detected but the delay hasn't elapsed yet, Ok(UpdateOutcome::UpToDate)
/// if already current, or Err on failure.
#[allow(dead_code)]
pub fn install_update_silent(delay_secs: u64) -> Result<UpdateOutcome> {
  let current_version = cargo_crate_version!();

  let mut builder = self_update::backends::github::Update::configure();
  builder
    .repo_owner("Ranoes")
    .repo_name("echovena")
    .bin_name(platform_bin_name())
    .show_download_progress(false)
    .no_confirm(true)
    .current_version(current_version);
  if let Some(prefix) = current_platform_prefix() {
    builder.target(prefix);
  }
  let status = builder.build()?;

  let latest = status.get_latest_release()?;
  let latest_version = latest.version.trim_start_matches('v').to_string();

  if !is_newer(current_version, &latest_version) {
    // Up to date — clear any stale pending state
    if let Some(path) = update_state_file_path() {
      let _ = std::fs::remove_file(path);
    }
    return Ok(UpdateOutcome::UpToDate);
  }

  // New version available — apply delay logic
  if delay_secs == 0 {
    // No delay: verify checksum then install immediately
    verify_release_checksum(&latest)?;
    let result = pinned_updater(&latest.version, current_version, false)?.update()?;
    return Ok(status_to_outcome(result));
  }

  // Delay > 0: check state file
  let now_secs = SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .unwrap_or_default()
    .as_secs();

  let state_path = update_state_file_path();
  let mut pending = state_path.as_ref().and_then(|p| {
    std::fs::read_to_string(p)
      .ok()
      .and_then(|s| serde_json::from_str::<UpdatePendingState>(&s).ok())
  });

  // If pending is for a different version (newer release arrived), reset the timer
  if let Some(ref p) = pending {
    if p.pending_version != latest_version {
      pending = None;
    }
  }

  let state = match pending {
    Some(p) => p,
    None => {
      // First detection: write state file and notify
      let s = UpdatePendingState {
        pending_version: latest_version.clone(),
        detected_at_secs: now_secs,
      };
      if let Some(ref path) = state_path {
        if let Some(parent) = path.parent() {
          let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(
          path,
          serde_json::to_string(&s).expect("failed to serialize update state"),
        );
      }
      s
    }
  };

  let elapsed = now_secs.saturating_sub(state.detected_at_secs);
  if elapsed >= delay_secs {
    // Delay elapsed — verify checksum then install
    verify_release_checksum(&latest)?;
    let result = pinned_updater(&latest.version, current_version, false)?.update()?;
    // Clean up state file
    if let Some(ref path) = state_path {
      let _ = std::fs::remove_file(path);
    }
    Ok(status_to_outcome(result))
  } else {
    let secs_remaining = delay_secs - elapsed;
    Ok(UpdateOutcome::Pending {
      version: latest_version,
      secs_remaining,
    })
  }
}

/// Check for updates and optionally install the latest version
pub fn check_for_update(do_update: bool) -> Result<()> {
  let current_version = cargo_crate_version!();

  println!("Current version: v{}", current_version);
  println!("Checking for updates...");

  let mut builder = self_update::backends::github::Update::configure();
  builder
    .repo_owner("Ranoes")
    .repo_name("echovena")
    .bin_name(platform_bin_name())
    .show_download_progress(true)
    .current_version(current_version)
    .no_confirm(false);
  if let Some(prefix) = current_platform_prefix() {
    builder.target(prefix);
  }
  let status = builder.build()?;

  let latest = match status.get_latest_release() {
    Ok(rel) => rel,
    Err(e) => {
      let msg = e.to_string();
      if msg.contains("404") || msg.to_lowercase().contains("not found") {
        println!(
          "No published GitHub releases found yet for Ranoes/echovena (current: v{}).",
          current_version
        );
        return Ok(());
      }
      return Err(e.into());
    }
  };

  // Remove 'v' prefix if present for comparison
  let latest_version = latest.version.trim_start_matches('v');

  if !is_newer(current_version, latest_version) {
    println!("✓ You are already running the latest version!");
    return Ok(());
  }

  println!("New version available: v{}", latest_version);
  let notes = format_release_notes(latest.body.as_deref());
  if !notes.is_empty() {
    println!("\nWhat's new:");
    for line in &notes {
      println!("  {}", line);
    }
  }

  let install_method = current_install_method();
  if install_method != InstallMethod::Standalone {
    println!(
      "\nInstalled via {}. Run the following command to upgrade:\n  {}",
      install_method.display_name(),
      install_method.upgrade_command()
    );
    return Ok(());
  }

  if do_update {
    println!("\nVerifying checksum and installing update...");

    verify_release_checksum(&latest)?;
    let result = pinned_updater(&latest.version, current_version, true)?.update()?;
    match result {
      self_update::Status::UpToDate(_) => {
        println!("✓ Already up to date!");
      }
      self_update::Status::Updated(v) => {
        println!("✓ Successfully updated to v{}!", v);
        println!("\nPlease restart echovena to use the new version.");
      }
    }
  } else {
    println!("\nRun `echovena update` to install the update.");
  }

  Ok(())
}

#[cfg(test)]
mod tests {
  use super::{
    checksum_for, detect_install_method, find_checksum_asset_name, format_release_notes, is_newer,
    platform_asset_name, platform_prefix, InstallMethod,
  };
  use std::path::Path;

  #[test]
  fn an_rc_or_dev_build_ahead_of_the_latest_release_is_not_downgraded() {
    assert!(is_newer("0.45.0", "0.46.0"));
    assert!(!is_newer("0.46.0", "0.46.0"));
    assert!(!is_newer("0.47.0-rc1", "0.46.0"));
    assert!(!is_newer("0.47.0", "0.46.0"));
  }

  const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
  const B: &str = "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";

  #[test]
  fn checksum_for_picks_the_line_of_the_named_asset_not_the_first_hash() {
    let listing =
      format!("{A}  echovena-linux-aarch64.tar.gz\n{B}  echovena-linux-x86_64.tar.gz\n");
    assert_eq!(
      checksum_for(&listing, "echovena-linux-x86_64.tar.gz"),
      Some(B.to_ascii_lowercase())
    );
  }

  #[test]
  fn checksum_for_reads_binary_mode_and_crlf_lines() {
    let listing = format!("{A} *echovena-windows-x86_64.zip\r\n");
    assert_eq!(
      checksum_for(&listing, "echovena-windows-x86_64.zip"),
      Some(A.to_string())
    );
  }

  #[test]
  fn checksum_for_rejects_a_missing_asset_and_a_name_that_only_starts_the_same() {
    let listing = format!(
      "{A}  echovena-linux-x86_64.tar.gz.sha256\nnot-a-hash  echovena-linux-x86_64.tar.gz\n"
    );
    assert_eq!(checksum_for(&listing, "echovena-linux-x86_64.tar.gz"), None);
    assert_eq!(
      checksum_for(&listing, "echovena-macos-aarch64.tar.gz"),
      None
    );
  }

  #[test]
  fn every_published_release_target_resolves_a_checksum_prefix() {
    // One row per cd.yml artifact_prefix; a target published without a row
    // here makes self-update abort with "unsupported platform" (#440).
    for (os, arch, prefix) in [
      ("linux", "x86_64", "linux-x86_64"),
      ("linux", "aarch64", "linux-aarch64"),
      ("macos", "x86_64", "macos-x86_64"),
      ("macos", "aarch64", "macos-aarch64"),
      ("windows", "x86_64", "windows-x86_64"),
    ] {
      assert_eq!(platform_prefix(os, arch), Some(prefix), "{os}/{arch}");
    }
    assert_eq!(platform_prefix("linux", "arm"), None);
  }

  #[test]
  fn checksum_asset_accepts_sha256sums_and_legacy_name() {
    assert_eq!(
      find_checksum_asset_name(&["echovena-windows-x86_64.zip", "SHA256SUMS.txt"]),
      Some("SHA256SUMS.txt")
    );
    assert_eq!(
      find_checksum_asset_name(&["echovena-linux-x86_64.tar.gz", "checksums.txt"]),
      Some("checksums.txt")
    );
    assert_eq!(
      find_checksum_asset_name(&["echovena-linux-x86_64.tar.gz"]),
      None
    );
  }

  #[test]
  fn platform_asset_name_matches_release_workflow() {
    assert_eq!(
      platform_asset_name("windows", "x86_64").as_deref(),
      Some("echovena-windows-x86_64.zip")
    );
    assert_eq!(
      platform_asset_name("linux", "x86_64").as_deref(),
      Some("echovena-linux-x86_64.tar.gz")
    );
    assert_eq!(
      platform_asset_name("macos", "aarch64").as_deref(),
      Some("echovena-macos-aarch64.tar.gz")
    );
  }

  #[test]
  fn detect_install_method_recognizes_package_managers_and_standalone() {
    assert_eq!(
      detect_install_method(Path::new(
        r"C:\Users\me\AppData\Local\Microsoft\WinGet\Packages\Ranoes.EchoVena_Microsoft.Winget.Source\echovena.exe"
      )),
      InstallMethod::Winget
    );
    assert_eq!(
      detect_install_method(Path::new(
        r"C:\Users\me\AppData\Local\Microsoft\WinGet\Links\echovena.exe"
      )),
      InstallMethod::Winget
    );
    assert_eq!(
      detect_install_method(Path::new(
        r"C:\ProgramData\chocolatey\lib\echovena\tools\echovena.exe"
      )),
      InstallMethod::Chocolatey
    );
    assert_eq!(
      detect_install_method(Path::new(
        r"C:\Users\me\scoop\apps\echovena\1.2.0\echovena.exe"
      )),
      InstallMethod::Scoop
    );
    assert_eq!(
      detect_install_method(Path::new("/opt/homebrew/Cellar/echovena/1.2.0/bin/echovena")),
      InstallMethod::Homebrew
    );
    assert_eq!(
      detect_install_method(Path::new(
        "/home/linuxbrew/.linuxbrew/Cellar/echovena/1.2.0/bin/echovena"
      )),
      InstallMethod::Homebrew
    );
    assert_eq!(
      detect_install_method(Path::new(
        r"C:\Users\me\AppData\Local\Programs\EchoVena\bin\echovena.exe"
      )),
      InstallMethod::Standalone
    );
    assert_eq!(
      detect_install_method(Path::new("/home/me/.local/bin/echovena")),
      InstallMethod::Standalone
    );
  }

  #[test]
  fn upgrade_command_matches_each_install_method() {
    assert_eq!(InstallMethod::Winget.upgrade_command(), "winget upgrade Ranoes.EchoVena");
    assert_eq!(InstallMethod::Chocolatey.upgrade_command(), "choco upgrade echovena");
    assert_eq!(InstallMethod::Scoop.upgrade_command(), "scoop update echovena");
    assert_eq!(InstallMethod::Homebrew.upgrade_command(), "brew upgrade echovena");
    assert_eq!(InstallMethod::Standalone.upgrade_command(), "echovena update");
  }

  #[test]
  fn format_release_notes_cleans_bullets_and_handles_empty() {
    let notes = format_release_notes(Some("\n\n- Added Homebrew tap\n* Improved updater\n\n"));
    assert_eq!(notes, vec!["• Added Homebrew tap", "• Improved updater"]);
    assert_eq!(
      format_release_notes(None),
      vec!["See GitHub release for full changelog."]
    );
    assert_eq!(
      format_release_notes(Some("   \n  ")),
      vec!["See GitHub release for full changelog."]
    );
  }
}
