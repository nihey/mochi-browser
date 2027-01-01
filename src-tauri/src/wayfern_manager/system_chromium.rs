//! Stock Chromium for explicitly created local profiles. The executable
//! belongs to this machine, never to imported or synced profile metadata.
use super::{launch_pages, LaunchKind, WayfernLaunchResult, WayfernManager};
use crate::browser_output::BrowserOutput;
use crate::profile::BrowserProfile;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::process::Command;

pub(crate) fn executable() -> Result<PathBuf, String> {
  let configured = std::env::var_os("DONUT_CHROMIUM_PATH").map(PathBuf::from);
  #[cfg(target_os = "linux")]
  let candidates = vec![
    PathBuf::from("/usr/bin/chromium"),
    PathBuf::from("/usr/bin/chromium-browser"),
  ];
  #[cfg(target_os = "macos")]
  let candidates = vec![PathBuf::from(
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
  )];
  #[cfg(target_os = "windows")]
  let candidates = ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"]
    .iter()
    .filter_map(std::env::var_os)
    .map(|root| PathBuf::from(root).join(r"Chromium\Application\chrome.exe"))
    .collect::<Vec<_>>();
  let path = match configured {
    Some(path) => Some(path),
    None => candidates.into_iter().find(|path| path.is_file()),
  };
  path
    .filter(|path| path.is_absolute() && path.is_file())
    .ok_or_else(|| crate::backend_error("SYSTEM_CHROMIUM_MISSING"))
}

fn command(
  binary: &Path,
  profile_path: &str,
  port: u16,
  proxy: &str,
  extensions: &[String],
  headless: bool,
) -> Command {
  let mut cmd = Command::new(binary);
  cmd
    .arg(format!("--user-data-dir={profile_path}"))
    .arg(format!("--remote-debugging-port={port}"))
    .arg(format!("--proxy-server={proxy}"))
    .arg("--force-webrtc-ip-handling-policy=disable_non_proxied_udp")
    .args([
      "--no-first-run",
      "--no-default-browser-check",
      "--disable-background-mode",
    ])
    .env_remove("WAYFERN_TOKEN")
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
  if headless {
    cmd.arg("--headless=new");
  }
  if !extensions.is_empty() {
    cmd.arg(format!("--load-extension={}", extensions.join(",")));
  }
  #[cfg(feature = "e2e")]
  cmd.args(["--password-store=basic", "--use-mock-keychain"]);
  cmd.arg("about:blank");
  cmd
}

impl WayfernManager {
  #[allow(clippy::too_many_arguments)]
  pub(super) async fn launch_system_chromium(
    &self,
    profile: &BrowserProfile,
    profile_path: &str,
    url: Option<&str>,
    proxy_url: Option<&str>,
    extension_paths: &[String],
    remote_debugging_port: Option<u16>,
    headless: bool,
    kind: LaunchKind,
  ) -> Result<WayfernLaunchResult, Box<dyn std::error::Error + Send + Sync>> {
    let port = match remote_debugging_port {
      Some(port) => port,
      None => Self::find_free_port().await?,
    };
    // Every launch must have its own local routing worker.
    let proxy = proxy_url.ok_or_else(|| crate::backend_error("INTERNAL_ERROR"))?;
    let mut child = command(
      &executable()?,
      profile_path,
      port,
      proxy,
      extension_paths,
      headless,
    )
    .spawn()
    .map_err(|e| crate::backend_error_with_detail("SYSTEM_CHROMIUM_FAILED", e.to_string()))?;
    let pid = child.id();
    let output = BrowserOutput::watch(&mut child);
    let targets = match self
      .wait_for_cdp_ready_while_running(port, &mut child, &output, None, &profile.id)
      .await
    {
      Ok(targets) => targets,
      Err(error) => {
        let _ = child.kill().await;
        log::warn!("Chromium startup failed profile={} err={error}", profile.id);
        return Err(crate::backend_error("SYSTEM_CHROMIUM_FAILED").into());
      }
    };
    crate::browser_output::report_crash(child, output, profile.id);
    let pages = launch_pages(url, &profile.start_urls, kind);
    self
      .open_launch_pages(profile, port, &targets, &pages, false)
      .await;
    Ok(
      self
        .register_browser(profile_path, pid, port, url, None)
        .await,
    )
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn chromium_uses_its_own_profile_and_keeps_the_sandbox() {
    let cmd = command(
      Path::new("chromium"),
      "/profiles/work 6",
      9006,
      "socks5://127.0.0.1:8086",
      &[],
      false,
    );
    let args: Vec<_> = cmd
      .as_std()
      .get_args()
      .map(|s| s.to_str().unwrap())
      .collect();
    assert!(args.contains(&"--user-data-dir=/profiles/work 6"));
    assert!(args.contains(&"--proxy-server=socks5://127.0.0.1:8086"));
    assert!(args.contains(&"--remote-debugging-port=9006"));
    assert!(!args.contains(&"--no-sandbox"));
    assert!(!args.iter().any(|arg| arg.starts_with("--wayfern")));
  }
}
