//! A separate nested X server per background profile. The only visible
//! surface belongs to GTK. The browser can't map or activate that surface.
use super::{automation::Automation, ControlLabels};
use crate::agent_console::{self, WindowControl};
use crate::profile::BrowserProfile;
use gdkx11::{X11Screen, X11Window};
use gtk::{gdk, glib, prelude::*};
use std::io::{self, Write};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, oneshot};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt, InputFocus};

const XEPHYR: &str = "/usr/bin/Xephyr";

enum Action {
  Show(String, ControlLabels),
  Control(WindowControl),
  Hide,
}

struct Host {
  xid: u32,
  width: i32,
  height: i32,
  actions: mpsc::UnboundedSender<Action>,
}

pub(super) struct PrivateWindow {
  pub(super) profile_id: uuid::Uuid,
  display: String,
  host: Host,
  automation: Option<Automation>,
  authority: tempfile::NamedTempFile,
  // Dropping a failed launch or removing a stopped instance reaps its display.
  _server: Child,
}

fn authority() -> io::Result<tempfile::NamedTempFile> {
  let mut file = tempfile::NamedTempFile::new()?;
  let cookie = rand::random::<[u8; 16]>();
  // Xauthority FamilyWild and empty display number, as the server selects
  // its own free number. This file is private to this single browser.
  file.write_all(&u16::MAX.to_be_bytes())?;
  for field in [b"".as_slice(), b"", b"MIT-MAGIC-COOKIE-1", &cookie] {
    file.write_all(&(field.len() as u16).to_be_bytes())?;
    file.write_all(field)?;
  }
  Ok(file)
}

impl PrivateWindow {
  pub(super) async fn start(profile: &BrowserProfile) -> io::Result<Self> {
    if !std::path::Path::new(XEPHYR).is_file() {
      return Err(io::Error::other("Xephyr is not installed"));
    }
    let profile_id = profile.id.to_string();
    let name = profile.name.replace(['\0', '\n', '\r'], " ");
    let color = label_color(profile.window_color.as_deref(), &profile.id);
    let (tx, rx) = oneshot::channel();
    // GTK objects stay on the main thread. If the launch is cancelled the
    // last channel sender drops and the (still hidden) host closes.
    glib::idle_add_once(move || {
      let _ = tx.send(make_host(profile_id, &name, &color));
    });
    let host = tokio::time::timeout(Duration::from_secs(8), rx)
      .await
      .map_err(io::Error::other)?
      .map_err(io::Error::other)??;
    let authority = authority()?;
    let mut server = Command::new(XEPHYR)
      .arg("-parent")
      .arg(host.xid.to_string())
      .args([
        "-no-host-grab",
        "-noreset",
        "-nolisten",
        "tcp",
        "-s",
        "0",
        "-dpi",
        "96",
      ])
      .arg("-auth")
      .arg(authority.path())
      .args(["-displayfd", "1"])
      .env_remove("WAYFERN_TOKEN")
      .stdin(Stdio::null())
      .stdout(Stdio::piped())
      .stderr(Stdio::null())
      .kill_on_drop(true)
      .spawn()?;
    let stdout = server
      .stdout
      .take()
      .ok_or_else(|| io::Error::other("No display pipe"))?;
    let number = tokio::time::timeout(
      Duration::from_secs(6),
      BufReader::new(stdout).lines().next_line(),
    )
    .await
    .map_err(io::Error::other)??
    .and_then(|line| line.parse::<u16>().ok())
    .ok_or_else(|| io::Error::other("Xephyr failed to open a display"))?;
    if server.try_wait()?.is_some() {
      return Err(io::Error::other("Xephyr stopped at startup"));
    }
    Ok(Self {
      profile_id: profile.id,
      display: format!(":{number}"),
      host,
      automation: None,
      authority,
      _server: server,
    })
  }

  pub(super) fn configure(&self, command: &mut Command) {
    command
      .env("DISPLAY", &self.display)
      .env("XAUTHORITY", self.authority.path())
      .env("GDK_BACKEND", "x11")
      .env("XDG_SESSION_TYPE", "x11")
      .env_remove("WAYLAND_DISPLAY")
      .env_remove("WAYLAND_SOCKET")
      .env_remove("DESKTOP_STARTUP_ID")
      .env_remove("XDG_ACTIVATION_TOKEN")
      .args(["--ozone-platform=x11", "--window-position=0,0"])
      .arg(format!(
        "--window-size={},{}",
        self.host.width, self.host.height
      ));
  }

  pub(super) fn automation_port(&mut self, port: u16) -> io::Result<u16> {
    if let Some(gate) = &self.automation {
      return Ok(gate.port);
    }
    let gate = Automation::start(self.profile_id.to_string(), port)?;
    let port = gate.port;
    self.automation = Some(gate);
    Ok(port)
  }

  pub(super) fn show(
    &self,
    label: &str,
    controls: &ControlLabels,
    hide: bool,
  ) -> Result<(), String> {
    let action = if hide {
      Action::Hide
    } else {
      Action::Show(label.replace('\0', ""), controls.clone())
    };
    self
      .host
      .actions
      .send(action)
      .map_err(|_| crate::backend_error("PROFILE_NOT_RUNNING"))
  }
}

fn label_color(value: Option<&str>, id: &uuid::Uuid) -> String {
  value
    .filter(|s| {
      s.len() == 7 && s.starts_with('#') && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
    })
    .map(str::to_owned)
    .unwrap_or_else(|| crate::wayfern_manager::derive_profile_color(id))
}

// Only give Xephyr keyboard input while our top-level already has focus.
// Chromium asking to raise a tab inside the private desktop never calls this.
fn focus_display(parent: u32) {
  let Ok((conn, _)) = x11rb::connect(None) else {
    return;
  };
  let Ok(cookie) = conn.query_tree(parent) else {
    return;
  };
  let Ok(tree) = cookie.reply() else { return };
  if let Some(child) = tree.children.first() {
    let _ = conn.set_input_focus(InputFocus::PARENT, *child, x11rb::CURRENT_TIME);
    let _ = conn.flush();
  }
}

async fn change_control(id: String, expected: WindowControl) -> Result<(), String> {
  // A stale click must never hand back a newly arrived request.
  if agent_console::window_control(&id) != expected {
    return Ok(());
  }
  match expected {
    WindowControl::Available => agent_console::take_over_profile(id, None).await.map(|_| ()),
    WindowControl::Held | WindowControl::Help => agent_console::hand_back_profile(id, None).await,
    WindowControl::AllPaused => Ok(()),
  }
}

fn make_host(profile_id: String, name: &str, color: &str) -> io::Result<Host> {
  let missing = || io::Error::other("An X11 desktop is required");
  let display = gdk::Display::default().ok_or_else(missing)?;
  let screen = display
    .default_screen()
    .downcast::<X11Screen>()
    .map_err(|_| missing())?;
  let (conn, index) = x11rb::connect(None).map_err(io::Error::other)?;
  let root = &conn.setup().roots[index];
  // The default GTK visual can use a different colormap than the root,
  // which would cause BadMatch as Xephyr embeds its child.
  let visual = screen
    .lookup_visual(root.root_visual.into())
    .ok_or_else(missing)?;
  let (width, height) = display
    .primary_monitor()
    .map(|m| m.workarea())
    .map(|r| (r.width(), r.height()))
    .unwrap_or((
      i32::from(root.width_in_pixels),
      i32::from(root.height_in_pixels),
    ));
  let window = gtk::Window::new(gtk::WindowType::Toplevel);
  window.set_visual(Some(visual.upcast_ref()));
  window.set_title(&format!("{name} — Mochi Browser"));
  window.set_position(gtk::WindowPosition::Center);
  // A stable viewport avoids reflow when the person shows or hides a job.
  window.set_resizable(false);
  let layout = gtk::Box::new(gtk::Orientation::Vertical, 0);
  let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
  bar.set_border_width(6);
  let label = gtk::Label::new(Some(name));
  label.set_ellipsize(gtk::pango::EllipsizeMode::End);
  label.set_max_width_chars(64);
  label.set_tooltip_text(Some(name));
  let rgb = u32::from_str_radix(&color[1..], 16).map_err(io::Error::other)?;
  let lightness = 299 * (rgb >> 16) + 587 * ((rgb >> 8) & 255) + 114 * (rgb & 255);
  let ink = if lightness >= 145000 {
    "#16181b"
  } else {
    "#ffffff"
  };
  let css = gtk::CssProvider::new();
  css.load_from_data(format!("label {{background: {color}; color: {ink}; font-weight: 600; border-radius: 16px; padding: 4px 13px;}}").as_bytes()).map_err(|_| missing())?;
  label
    .style_context()
    .add_provider(&css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
  let hide = gtk::Button::with_label("Hide");
  hide.set_focus_on_click(false);
  let control = gtk::Button::with_label("Take control");
  control.set_focus_on_click(false);
  let status = gtk::Label::new(None);
  status.set_ellipsize(gtk::pango::EllipsizeMode::End);
  bar.pack_start(&label, false, true, 5);
  bar.pack_end(&hide, false, false, 3);
  bar.pack_end(&control, false, false, 0);
  bar.pack_end(&status, false, true, 4);
  let area = gtk::DrawingArea::new();
  area.set_visual(Some(visual.upcast_ref()));
  area.set_size_request(
    (width - 80).clamp(480, 1440),
    (height - 148).clamp(320, 900),
  );
  layout.pack_start(&bar, false, false, 0);
  layout.pack_start(&area, true, true, 0);
  window.add(&layout);
  // Realize the surface for -parent, without ever mapping the top-level.
  layout.show_all();
  window.realize();
  area.realize();
  let parent = area.window().ok_or_else(missing)?;
  parent.ensure_native();
  let xid = parent.downcast::<X11Window>().map_err(|_| missing())?.xid() as u32;
  display.sync();
  let width = area.allocated_width() * area.scale_factor();
  let height = area.allocated_height() * area.scale_factor();
  let weak = window.downgrade();
  hide.connect_clicked(move |_| {
    if let Some(window) = weak.upgrade() {
      window.hide();
    }
  });
  let close = window.connect_delete_event(|window, _| {
    window.hide();
    glib::Propagation::Stop
  });
  window.connect_is_active_notify(move |w| {
    if w.is_active() && w.is_mapped() {
      focus_display(xid);
    }
  });
  let (actions, mut incoming) = mpsc::unbounded_channel();
  let state = std::rc::Rc::new(std::cell::Cell::new(WindowControl::Available));
  let shown = state.clone();
  // A weak sender ensures that stopping the browser drops the last sender.
  let clicks = actions.downgrade();
  control.connect_clicked(move |button| {
    if let Some(sender) = clicks.upgrade() {
      button.set_sensitive(false);
      let _ = sender.send(Action::Control(shown.get()));
    }
  });
  glib::MainContext::default().spawn_local(async move {
    let mut changes = agent_console::changes();
    let mut labels = ControlLabels::default();
    loop {
      let mut failed = false;
      tokio::select! {
        action = incoming.recv() => match action {
          Some(Action::Show(text, translated)) => {
            labels = translated;
            hide.set_label(&text);
            window.show();
            window.present();
          }
          Some(Action::Hide) => window.hide(),
          Some(Action::Control(expected)) => {
            let result = tauri::async_runtime::spawn(change_control(profile_id.clone(), expected)).await;
            failed = !matches!(result, Ok(Ok(())));
          }
          None => break,
        },
        _ = changes.changed() => {}
      }
      let current = agent_console::window_control(&profile_id);
      state.set(current);
      let (text, hint) = match current {
        WindowControl::Available => (&labels.take, ""),
        WindowControl::Held => (&labels.resume, labels.held.as_str()),
        WindowControl::Help => (&labels.hand_back, labels.held.as_str()),
        WindowControl::AllPaused => (&labels.paused, ""),
      };
      control.set_label(&text.replace('\0', ""));
      control.set_sensitive(current != WindowControl::AllPaused);
      let hint = if failed { &labels.error } else { hint };
      status.set_text(&hint.replace('\0', ""));
      if current == WindowControl::Held {
        control.style_context().add_class("suggested-action");
      } else {
        control.style_context().remove_class("suggested-action");
      }
    }
    window.disconnect(close);
    window.close();
  });
  Ok(Host {
    xid,
    width,
    height,
    actions,
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn only_a_hex_color_enters_the_label_style() {
    let id = uuid::Uuid::new_v4();
    assert_eq!(label_color(Some("#abcdef"), &id), "#abcdef");
    assert_eq!(label_color(Some("#gggggg"), &id), label_color(None, &id));
    assert_eq!(
      label_color(Some("red; } label {"), &id),
      label_color(None, &id)
    );
  }

  #[test]
  fn each_private_display_has_a_separate_private_cookie() {
    use std::os::unix::fs::PermissionsExt;
    let a = authority().unwrap();
    let b = authority().unwrap();
    assert_eq!(
      a.as_file().metadata().unwrap().permissions().mode() & 0o077,
      0
    );
    assert_ne!(
      std::fs::read(a.path()).unwrap(),
      std::fs::read(b.path()).unwrap()
    );
  }
}
