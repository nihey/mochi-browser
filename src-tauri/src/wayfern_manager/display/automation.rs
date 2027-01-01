//! Give automation clients a loopback port whose lifetime is the private
//! display's. Chrome uses the HTTP Host header in its discovery replies, so
//! /json, /json/version and their WebSockets all go through the same gate.
//! Browser management (especially Stop) retains the original port.
use crate::agent_console;
use std::io;
use std::net::Ipv4Addr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::{JoinHandle, JoinSet};

pub(super) struct Automation {
  pub(super) port: u16,
  listener: JoinHandle<()>,
}

impl Drop for Automation {
  fn drop(&mut self) {
    // Dropping the JoinSet also closes existing connections, including paused ones.
    self.listener.abort();
  }
}

impl Automation {
  pub(super) fn start(profile_id: String, browser: u16) -> io::Result<Self> {
    let socket = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    socket.set_nonblocking(true)?;
    let port = socket.local_addr()?.port();
    let socket = TcpListener::from_std(socket)?;
    let listener = tokio::spawn(async move {
      let mut clients = JoinSet::new();
      loop {
        tokio::select! {
          Some(_) = clients.join_next(), if !clients.is_empty() => {}
          incoming = socket.accept(), if clients.len() < 128 => {
            let Ok((client, _)) = incoming else { break };
            clients.spawn(forward(profile_id.clone(), client, browser));
          }
        }
      }
    });
    Ok(Self { port, listener })
  }
}

async fn forward(profile_id: String, mut client: TcpStream, port: u16) -> io::Result<()> {
  let mut browser = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
  client.set_nodelay(true)?;
  browser.set_nodelay(true)?;
  let (mut from_client, mut to_client) = client.split();
  let (mut from_browser, mut to_browser) = browser.split();
  let commands = async {
    let mut changes = agent_console::changes();
    let mut bytes = vec![0; 16 * 1024];
    loop {
      let mut len = from_client.read(&mut bytes).await?;
      if len == 0 {
        return Ok(());
      }
      // Read again while paused to detect a client disconnect. Never replay
      // abandoned input. Bound the backlog if a client keeps sending.
      while agent_console::person_in_control(&profile_id) {
        if len == bytes.len() && len < 1024 * 1024 {
          bytes.resize(len * 2, 0);
        }
        tokio::select! {
          biased;
          n = from_client.read(&mut bytes[len..]) => {
            let n = n?;
            if n == 0 {
              return Ok(());
            }
            len += n;
          }
          _ = changes.changed() => {}
        }
      }
      to_browser.write_all(&bytes[..len]).await?;
    }
  };
  // Events and replies already in flight can still reach the client.
  tokio::select! {
    result = commands => result,
    result = tokio::io::copy(&mut from_browser, &mut to_client) => result.map(|_| ()),
  }
}
