//! Materialize only the bundled protection code, never scripts from a
//! downloaded profile. The cache can be deleted without rotating a profile.
use super::WayfernManager;
use crate::app_dirs;
use axum::{response::Html, routing::get, Router};
use serde_json::json;
use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;
use uuid::Uuid;

const MANIFEST: &str = include_str!("../../../mochi-protection/manifest.json");
const SCRIPT: &str = include_str!("../../../mochi-protection/protection.js");

pub(super) fn prepare(profile: Uuid) -> io::Result<String> {
  prepare_in(&app_dirs::cache_dir().join("mochi-protection"), profile)
}

fn prepare_in(root: &Path, profile: Uuid) -> io::Result<String> {
  // Version this derivation separately from the application. A profile rename,
  // browser restart or application update must not rotate its protection.
  let seed = blake3::derive_key("Mochi Browser site protection v1", profile.as_bytes());
  let dir = root.join(blake3::hash(&seed).to_hex().as_str());
  let location = dir
    .to_str()
    .filter(|s| !s.contains(','))
    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Unsupported extension folder"))?;
  app_dirs::create_private_dir(root)?;
  app_dirs::create_private_dir(&dir)?;
  let (prefix, suffix) = SCRIPT
    .split_once("/*PROFILE_SEED*/ []")
    .ok_or_else(|| io::Error::other("Missing protection template marker"))?;
  let script = format!("{prefix}{}{suffix}", serde_json::to_string(&seed)?);
  for (name, content) in [
    ("protection.js", script.as_str()),
    ("manifest.json", MANIFEST),
  ] {
    // Replace any stale file, including symlinks, without following it.
    let mut file = tempfile::NamedTempFile::new_in(&dir)?;
    file.write_all(content.as_bytes())?;
    file.persist(dir.join(name))?;
  }
  Ok(location.to_string())
}

// Some Chromium builds ignore --load-extension. Verify a real document
// before opening launch URLs. A hidden frame on the initial blank page
// keeps the probe out of history. Its loopback server only serves constant
// HTML and is dropped with the check, including on timeout or cancellation.
pub(super) async fn ready(manager: &WayfernManager, page: &str) -> bool {
  let Ok(listener) = tokio::net::TcpListener::bind("127.0.0.1:0").await else {
    return false;
  };
  let Ok(address) = listener.local_addr() else {
    return false;
  };
  let probe = Router::new().route(
    "/",
    get(|| async { Html(include_str!("../../../mochi-protection/check.html")) }),
  );
  let expression = include_str!("../../../mochi-protection/check.js")
    .replace("LOOPBACK_ADDRESS", &address.to_string());
  let check = async {
    let result = manager
      .send_cdp_command(
        page,
        "Runtime.evaluate",
        json!({
          "expression": expression, "awaitPromise": true, "returnByValue": true
        }),
      )
      .await;
    result.is_ok_and(|response| response["result"]["value"] == true)
  };
  tokio::select! {
    _ = async { axum::serve(listener, probe).await } => false,
    _ = tokio::time::sleep(Duration::from_secs(6)) => false,
    ready = check => ready,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn regenerating_the_extension_preserves_the_seed_and_clones_get_their_own() {
    let root = tempfile::tempdir().unwrap();
    let id = Uuid::new_v4();
    let read = |profile| {
      let path = prepare_in(root.path(), profile).unwrap();
      std::fs::read_to_string(Path::new(&path).join("protection.js")).unwrap()
    };
    let first = read(id);
    assert!(!first.contains("/*PROFILE_SEED*/"));
    assert!(!first.contains(&id.to_string()));
    assert_eq!(first, read(id));
    assert_ne!(first, read(Uuid::new_v4()));
  }

  #[test]
  fn local_browser_choices_round_trip_but_unknown_browsers_are_not_local() {
    use crate::browser::LocalEngine;
    for engine in [
      LocalEngine::SystemChromium,
      LocalEngine::SystemBrave,
      LocalEngine::MochiChromium,
    ] {
      assert_eq!(LocalEngine::from_key(engine.key()), Some(engine));
      assert_eq!(
        serde_json::from_value::<LocalEngine>(engine.key().into()).unwrap(),
        engine
      );
    }
    assert_eq!(LocalEngine::from_key("wayfern"), None);
    assert_eq!(LocalEngine::from_key("unknown"), None);
  }
}
