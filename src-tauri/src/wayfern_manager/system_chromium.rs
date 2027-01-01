//! Chromium and Brave for explicitly created local profiles. The executable
//! belongs to this machine, never to imported or synced profile metadata.
use super::{launch_pages, Display, LaunchKind, WayfernLaunchResult, WayfernManager};
use crate::browser::LocalEngine;
use crate::browser_output::BrowserOutput;
use crate::profile::BrowserProfile;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::process::Command;

mod protection;

pub(crate) fn executable(engine: LocalEngine) -> Result<PathBuf, String> {
  let brave = engine == LocalEngine::SystemBrave;
  let (setting, missing) = if brave {
    ("DONUT_BRAVE_PATH", "SYSTEM_BRAVE_MISSING")
  } else {
    ("DONUT_CHROMIUM_PATH", "SYSTEM_CHROMIUM_MISSING")
  };
  #[cfg(target_os = "linux")]
  let candidates = if brave {
    // Prefer the browser itself. A distro shell wrapper can have a different PID.
    vec![
      PathBuf::from("/opt/brave.com/brave/brave"),
      PathBuf::from("/usr/bin/brave-browser"),
      PathBuf::from("/usr/bin/brave"),
    ]
  } else {
    vec![
      PathBuf::from("/usr/bin/chromium"),
      PathBuf::from("/usr/bin/chromium-browser"),
    ]
  };
  #[cfg(target_os = "macos")]
  let candidates = vec![PathBuf::from(if brave {
    "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"
  } else {
    "/Applications/Chromium.app/Contents/MacOS/Chromium"
  })];
  #[cfg(target_os = "windows")]
  let candidates = ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"]
    .iter()
    .filter_map(std::env::var_os)
    .map(|root| {
      PathBuf::from(root).join(if brave {
        r"BraveSoftware\Brave-Browser\Application\brave.exe"
      } else {
        r"Chromium\Application\chrome.exe"
      })
    })
    .collect::<Vec<_>>();
  std::env::var_os(setting)
    .map(PathBuf::from)
    .or_else(|| candidates.into_iter().find(|path| path.is_file()))
    .filter(|path| path.is_absolute() && path.is_file())
    .ok_or_else(|| crate::backend_error(missing))
}

fn command(
  binary: &Path,
  profile_path: &str,
  port: u16,
  proxy: &str,
  extensions: &[String],
  display: &Display,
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
  display.configure(&mut cmd);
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
    engine: LocalEngine,
    profile: &BrowserProfile,
    profile_path: &str,
    url: Option<&str>,
    proxy_url: Option<&str>,
    extension_paths: &[String],
    remote_debugging_port: Option<u16>,
    display: Display,
    kind: LaunchKind,
  ) -> Result<WayfernLaunchResult, Box<dyn std::error::Error + Send + Sync>> {
    let port = match remote_debugging_port {
      Some(port) => port,
      None => Self::find_free_port().await?,
    };
    // Every launch must have its own local routing worker.
    let proxy = proxy_url.ok_or_else(|| crate::backend_error("INTERNAL_ERROR"))?;
    let binary = executable(engine)?;
    let failed = if engine == LocalEngine::SystemBrave {
      "SYSTEM_BRAVE_FAILED"
    } else {
      "SYSTEM_CHROMIUM_FAILED"
    };
    let mut extensions = extension_paths.to_vec();
    if engine == LocalEngine::MochiChromium {
      let folder = protection::prepare(profile.id)
        .map_err(|_| crate::backend_error("PROFILE_PROTECTION_FAILED"))?;
      extensions.insert(0, folder);
    }
    let mut child = command(&binary, profile_path, port, proxy, &extensions, &display)
      .spawn()
      .map_err(|e| crate::backend_error_with_detail(failed, e.to_string()))?;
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
        return Err(crate::backend_error(failed).into());
      }
    };
    if engine == LocalEngine::MochiChromium {
      let ready = match targets
        .first()
        .and_then(|t| t.websocket_debugger_url.as_deref())
      {
        Some(page) => protection::ready(self, page).await,
        None => false,
      };
      if !ready {
        if let Some(pid) = pid {
          self.stop_browser_process(pid, Some(port)).await;
        }
        return Err(crate::backend_error("PROFILE_PROTECTION_FAILED").into());
      }
    }
    crate::browser_output::report_crash(child, output, profile.id);
    let pages = launch_pages(url, &profile.start_urls, kind);
    self
      .open_launch_pages(profile, port, &targets, &pages, false)
      .await;
    Ok(
      self
        .register_browser(profile_path, pid, port, url, None, display)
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
      &Display::default(),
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
