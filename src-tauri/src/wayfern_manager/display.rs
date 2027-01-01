//! A background session can have a private desktop. An explicit headless
//! request always uses the browser's own headless mode, even on X11.
use crate::profile::BrowserProfile;
use tokio::process::Command;

#[cfg(target_os = "linux")]
mod automation;
#[cfg(target_os = "linux")]
mod x11;

#[derive(Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct ControlLabels {
  take: String,
  resume: String,
  held: String,
  paused: String,
  hand_back: String,
  error: String,
}

impl Default for ControlLabels {
  fn default() -> Self {
    Self {
      take: "Take control".into(),
      resume: "Resume".into(),
      held: "You control it".into(),
      paused: "Agents are paused".into(),
      hand_back: "Hand back".into(),
      error: "Could not change control".into(),
    }
  }
}

#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
pub enum LaunchMode {
  #[default]
  Desktop,
  Background,
  Headless,
}

impl LaunchMode {
  pub fn automation(headless: bool) -> Self {
    if headless {
      Self::Headless
    } else if crate::settings_manager::background_automation() {
      Self::Background
    } else {
      Self::Desktop
    }
  }

  pub fn in_background(self) -> bool {
    self != Self::Desktop
  }
}

#[derive(Default)]
pub(super) struct Display {
  pub(super) background: bool,
  #[cfg(target_os = "linux")]
  window: Option<x11::PrivateWindow>,
}

impl Display {
  pub(super) async fn prepare(mode: LaunchMode, profile: &BrowserProfile) -> Self {
    #[cfg(target_os = "linux")]
    let window = if mode == LaunchMode::Background {
      match x11::PrivateWindow::start(profile).await {
        Ok(window) => Some(window),
        Err(error) => {
          // A missing helper must never move an automated window onto the desktop.
          log::warn!("Private display unavailable, using headless mode: {error}");
          None
        }
      }
    } else {
      None
    };
    #[cfg(not(target_os = "linux"))]
    let _ = profile;
    Self {
      background: mode.in_background(),
      #[cfg(target_os = "linux")]
      window,
    }
  }

  pub(super) fn configure(&self, command: &mut Command) {
    #[cfg(target_os = "linux")]
    if let Some(window) = &self.window {
      window.configure(command);
      return;
    }
    if self.background {
      command.arg("--headless=new");
    }
  }

  pub(super) fn can_show(&self) -> bool {
    #[cfg(target_os = "linux")]
    return self.window.is_some();
    #[cfg(not(target_os = "linux"))]
    false
  }

  #[cfg(target_os = "linux")]
  pub(super) fn automation_port(&mut self, port: u16) -> std::io::Result<u16> {
    match self.window.as_mut() {
      Some(window) => window.automation_port(port),
      None => Ok(port),
    }
  }

  pub(super) fn show(
    &self,
    profile_id: &str,
    hide_label: &str,
    controls: &ControlLabels,
    hide: bool,
  ) -> Option<Result<(), String>> {
    #[cfg(target_os = "linux")]
    if let Some(window) = &self.window {
      if window.profile_id.to_string() == profile_id {
        return Some(window.show(hide_label, controls, hide));
      }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (profile_id, hide_label, controls, hide);
    None
  }
}
