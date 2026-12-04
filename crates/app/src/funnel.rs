//! A room hosted here, reachable from the internet through Tailscale Funnel.
//!
//! The relay listens on this machine. Funnel gives it a public `https://` name
//! under `ts.net` and carries the traffic over a connection Tailscale itself
//! opens outwards — so no public address, no port forwarding, and it works
//! behind the provider's NAT. Only the room's traffic goes this way: the music
//! still comes from Yandex to each listener directly.
//!
//! Funnel runs in the foreground, as a child process. Its configuration lives
//! exactly as long as that process: when the room closes or the app quits —
//! or crashes — the room stops being public. Nothing is left behind in the
//! user's Tailscale settings.
//!
//! The public port is 8443 rather than 443, so a Funnel the user already runs
//! for something else on 443 is left alone.

use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tokio::sync::watch;

/// The public port Funnel listens on; Funnel allows 443, 8443 and 10000.
pub const PUBLIC_PORT: u16 = 8443;

/// Where to download Tailscale, for the message when it is missing.
pub const DOWNLOAD_URL: &str = "https://tailscale.com/download";

/// How far along the tunnel is, as the window shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum FunnelState {
    Starting,
    /// Funnel is not allowed on this tailnet yet; the user has to say yes once,
    /// on Tailscale's page. The tunnel comes up by itself afterwards.
    NeedsApproval { url: String },
    /// The address to give the others.
    Ready { url: String },
    Failed { message: String, help: Option<String> },
    Stopped,
}

pub struct Funnel {
    child: Arc<Mutex<Option<Child>>>,
    state: watch::Receiver<FunnelState>,
}

impl Funnel {
    /// Opens the relay on `local_port` to the internet.
    ///
    /// Never fails outright: a missing Tailscale or a refusal is a state the
    /// window shows, while the room itself keeps working on the local network.
    pub fn start(local_port: u16) -> Self {
        Self::start_with(tailscale_binary(), local_port)
    }

    /// [`Funnel::start`] with the `tailscale` to run given, for tests.
    fn start_with(binary: Option<PathBuf>, local_port: u16) -> Self {
        let (tx, rx) = watch::channel(FunnelState::Starting);
        let child = Arc::new(Mutex::new(None));
        let Some(binary) = binary else {
            let _ = tx.send(FunnelState::Failed {
                message: "Tailscale не установлен — поставьте его и войдите в аккаунт".to_string(),
                help: Some(DOWNLOAD_URL.to_string()),
            });
            return Self { child, state: rx };
        };

        let mut command = Command::new(&binary);
        command
            .arg("funnel")
            .arg(format!("--https={PUBLIC_PORT}"))
            .arg(format!("http://127.0.0.1:{local_port}"))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // No console window flashing up behind the app.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }

        let mut spawned = match command.spawn() {
            Ok(spawned) => spawned,
            Err(err) => {
                let _ = tx.send(FunnelState::Failed {
                    message: format!("не удалось запустить Tailscale: {err}"),
                    help: Some(DOWNLOAD_URL.to_string()),
                });
                return Self { child, state: rx };
            }
        };

        let tx = Arc::new(tx);
        let tail: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let readers: Vec<std::thread::JoinHandle<()>> = [
            spawned.stdout.take().map(|out| Box::new(out) as Box<dyn Read + Send>),
            spawned.stderr.take().map(|err| Box::new(err) as Box<dyn Read + Send>),
        ]
        .into_iter()
        .flatten()
        .map(|stream| {
            let tx = Arc::clone(&tx);
            let tail = Arc::clone(&tail);
            std::thread::spawn(move || {
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    tracing::debug!(target: "funnel", "{line}");
                    if let Some(state) = read_line(&line) {
                        let _ = tx.send(state);
                    } else if !line.trim().is_empty()
                        && let Ok(mut tail) = tail.lock()
                    {
                        tail.push(line.trim().to_string());
                        if tail.len() > 6 {
                            tail.remove(0);
                        }
                    }
                }
            })
        })
        .collect();

        *child.lock().expect("funnel mutex") = Some(spawned);

        // When the process ends, say why — unless it was told to.
        let watched = Arc::clone(&child);
        std::thread::spawn(move || {
            for reader in readers {
                let _ = reader.join();
            }
            let status = match watched.lock().expect("funnel mutex").as_mut() {
                // Stopped on purpose: `stop` took the child away.
                None => return,
                Some(child) => child.wait().ok(),
            };
            let said = tail.lock().map(|tail| tail.join(" ")).unwrap_or_default();
            let _ = tx.send(failure(&said, status.and_then(|s| s.code())));
        });

        Self { child, state: rx }
    }

    pub fn state(&self) -> watch::Receiver<FunnelState> {
        self.state.clone()
    }

    pub fn current(&self) -> FunnelState {
        self.state.borrow().clone()
    }

    /// Closes the tunnel. The room stays up on the local network.
    pub fn stop(&self) {
        if let Some(mut child) = self.child.lock().expect("funnel mutex").take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Funnel {
    fn drop(&mut self) {
        self.stop();
    }
}

/// `tailscale`, from an explicit override, the PATH, or where the Windows
/// installer puts it.
fn tailscale_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("YMSYNC_TAILSCALE") {
        return Some(PathBuf::from(path));
    }
    let exe = if cfg!(windows) { "tailscale.exe" } else { "tailscale" };
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(exe);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let installed = PathBuf::from(r"C:\Program Files\Tailscale\tailscale.exe");
    (cfg!(windows) && installed.is_file()).then_some(installed)
}

/// What a line of Funnel's output says, if anything.
fn read_line(line: &str) -> Option<FunnelState> {
    let url = line
        .split_whitespace()
        .find(|word| word.starts_with("https://"))
        .map(|word| word.trim_end_matches(['.', ',', ')']));
    let url = url?;
    if url.contains("login.tailscale.com") || url.contains("tailscale.com/") && !url.contains(".ts.net") {
        return Some(FunnelState::NeedsApproval { url: url.to_string() });
    }
    if url.contains(".ts.net") {
        // The relay speaks WebSocket; Funnel terminates TLS, so it is `wss`.
        let address = url.trim_end_matches('/').replacen("https://", "wss://", 1);
        return Some(FunnelState::Ready { url: address });
    }
    None
}

/// Why the process ended, in words a listener can act on.
fn failure(said: &str, code: Option<i32>) -> FunnelState {
    let lower = said.to_lowercase();
    let (message, help) = if lower.contains("logged out") || lower.contains("needslogin") || lower.contains("not logged in") {
        ("войдите в Tailscale на этом ПК — и включите доступ ещё раз".to_string(), None)
    } else if lower.contains("is tailscale running") || lower.contains("failed to connect to local tailscale") {
        ("Tailscale не запущен — откройте его и включите доступ ещё раз".to_string(), None)
    } else if lower.contains("https") && lower.contains("not enabled") {
        (
            "в Tailscale выключены HTTPS-сертификаты — включите их в DNS-настройках сети".to_string(),
            Some("https://login.tailscale.com/admin/dns".to_string()),
        )
    } else if said.is_empty() {
        (format!("Tailscale Funnel остановился (код {})", code.map_or("?".to_string(), |c| c.to_string())), None)
    } else {
        (format!("Tailscale Funnel остановился: {said}"), None)
    };
    FunnelState::Failed { message, help }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_public_address_becomes_a_websocket_url() {
        assert_eq!(
            read_line("https://desk.tail1234.ts.net:8443/"),
            Some(FunnelState::Ready {
                url: "wss://desk.tail1234.ts.net:8443".to_string()
            })
        );
        assert_eq!(read_line("|-- proxy http://127.0.0.1:8787"), None);
        assert_eq!(read_line("Press Ctrl+C to exit."), None);
    }

    #[test]
    fn a_tailnet_without_funnel_asks_for_approval() {
        let line = "Funnel is not enabled on your tailnet. To enable, visit: https://login.tailscale.com/f/funnel?node=abc";
        assert_eq!(
            read_line(line),
            Some(FunnelState::NeedsApproval {
                url: "https://login.tailscale.com/f/funnel?node=abc".to_string()
            })
        );
    }

    #[test]
    fn failures_are_told_in_words() {
        let FunnelState::Failed { message, .. } = failure("Logged out.", Some(1)) else { panic!() };
        assert!(message.contains("войдите"));
        let FunnelState::Failed { message, .. } =
            failure("failed to connect to local Tailscale daemon; is Tailscale running?", Some(1))
        else {
            panic!()
        };
        assert!(message.contains("не запущен"));
    }

    /// Runs a stand-in for `tailscale` that prints what the real one does, and
    /// checks the tunnel comes up and goes away with the process.
    #[test]
    fn a_stand_in_tailscale_brings_the_room_online() {
        let dir = std::env::temp_dir().join(format!("ymsync-funnel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = if cfg!(windows) {
            let path = dir.join("tailscale.cmd");
            std::fs::write(
                &path,
                "@echo off\r\necho Available on the internet:\r\necho.\r\necho https://desk.tail1234.ts.net:8443/\r\necho ^|-- proxy %3\r\nping -n 30 127.0.0.1 >nul\r\n",
            )
            .unwrap();
            path
        } else {
            let path = dir.join("tailscale");
            std::fs::write(
                &path,
                "#!/bin/sh\necho 'Available on the internet:'\necho 'https://desk.tail1234.ts.net:8443/'\nsleep 30\n",
            )
            .unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            path
        };
        let funnel = Funnel::start_with(Some(script), 8787);
        let mut state = funnel.state();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(10), state.wait_for(|s| matches!(s, FunnelState::Ready { .. })))
                .await
                .expect("ready in time")
                .expect("state");
        });
        assert_eq!(
            funnel.current(),
            FunnelState::Ready {
                url: "wss://desk.tail1234.ts.net:8443".to_string()
            }
        );
        funnel.stop();
        assert!(funnel.child.lock().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
