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
use std::path::{Path, PathBuf};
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

/// A `tailscale` command running in the background, its output read line by
/// line into a state the window can show.
struct Watched<S> {
    child: Arc<Mutex<Option<Child>>>,
    state: watch::Receiver<S>,
}

/// What to make of a command's output, and of its end.
struct Reading<S> {
    line: fn(&str) -> Option<S>,
    /// The process ended by itself: what it said last, and its exit code.
    exit: fn(&str, Option<i32>) -> S,
    /// It could not even start.
    spawn_error: fn(String) -> S,
}

fn run_watched<S: Clone + Send + Sync + 'static>(
    binary: &Path,
    args: &[String],
    initial: S,
    reading: Reading<S>,
) -> Watched<S> {
    let (tx, rx) = watch::channel(initial);
    let child = Arc::new(Mutex::new(None));

    let mut command = Command::new(binary);
    command
        .args(args)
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
            let _ = tx.send((reading.spawn_error)(err.to_string()));
            return Watched { child, state: rx };
        }
    };

    let tx = Arc::new(tx);
    let tail: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let on_line = reading.line;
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
                tracing::debug!(target: "tailscale", "{line}");
                if let Some(state) = on_line(&line) {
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

    tie_to_app(&spawned);
    *child.lock().expect("tailscale mutex") = Some(spawned);

    // When the process ends, say how — unless it was told to.
    let watched = Arc::clone(&child);
    let on_exit = reading.exit;
    std::thread::spawn(move || {
        for reader in readers {
            let _ = reader.join();
        }
        let status = match watched.lock().expect("tailscale mutex").take() {
            // Stopped on purpose: `stop` took the child away.
            None => return,
            Some(mut child) => child.wait().ok(),
        };
        let said = tail.lock().map(|tail| tail.join(" ")).unwrap_or_default();
        let _ = tx.send(on_exit(&said, status.and_then(|s| s.code())));
    });

    Watched { child, state: rx }
}

impl<S: Clone> Watched<S> {
    fn stop(&self) {
        if let Some(mut child) = self.child.lock().expect("tailscale mutex").take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl<S> Drop for Watched<S> {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.child.lock()
            && let Some(mut child) = slot.take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Ties a child to the app's lifetime: on Windows, through a job object that
/// ends it when the app's last handle to the job goes — when the app closes,
/// crashes or is killed. Elsewhere `Drop` is all there is.
fn tie_to_app(child: &Child) {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use std::sync::OnceLock;
        static JOB: OnceLock<Option<Mutex<win32job::Job>>> = OnceLock::new();
        let job = JOB.get_or_init(|| {
            let job = win32job::Job::create().ok()?;
            let mut info = win32job::ExtendedLimitInfo::new();
            info.limit_kill_on_job_close();
            job.set_extended_limit_info(&info).ok()?;
            Some(Mutex::new(job))
        });
        if let Some(job) = job
            && let Ok(job) = job.lock()
            && let Err(err) = job.assign_process(child.as_raw_handle() as isize)
        {
            tracing::warn!("could not tie tailscale to the app: {err}");
        }
    }
    #[cfg(not(windows))]
    let _ = child;
}

/// Ends Funnels this app started in an earlier run and left behind. Only ours:
/// the command line has to be exactly the one [`Funnel::start`] uses.
fn end_stale_funnels() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let script = format!(
            "Get-CimInstance Win32_Process -Filter \"Name='tailscale.exe'\" |              Where-Object {{ $_.CommandLine -like '*funnel --https={PUBLIC_PORT} http://127.0.0.1:*' }} |              ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }}"
        );
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(0x0800_0000)
            .status();
    }
}

fn not_installed<S>(make: impl FnOnce(String, Option<String>) -> S) -> S {
    make(
        "Tailscale не установлен — поставьте его, затем войдите здесь же".to_string(),
        Some(DOWNLOAD_URL.to_string()),
    )
}

pub struct Funnel {
    inner: Watched<FunnelState>,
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
        let Some(binary) = binary else {
            let (_, state) = watch::channel(not_installed(|message, help| FunnelState::Failed { message, help }));
            return Self {
                inner: Watched {
                    child: Arc::new(Mutex::new(None)),
                    state,
                },
            };
        };
        // A Funnel left running by an earlier run of the app — one killed
        // rather than closed, before it tied its children to itself — holds
        // the port, and a new one is refused with «listener already exists».
        end_stale_funnels();
        let args = [
            "funnel".to_string(),
            format!("--https={PUBLIC_PORT}"),
            format!("http://127.0.0.1:{local_port}"),
        ];
        let inner = run_watched(
            &binary,
            &args,
            FunnelState::Starting,
            Reading {
                line: read_line,
                exit: failure,
                spawn_error: |err| FunnelState::Failed {
                    message: format!("не удалось запустить Tailscale: {err}"),
                    help: Some(DOWNLOAD_URL.to_string()),
                },
            },
        );
        Self { inner }
    }

    pub fn state(&self) -> watch::Receiver<FunnelState> {
        self.inner.state.clone()
    }

    pub fn current(&self) -> FunnelState {
        self.inner.state.borrow().clone()
    }

    /// Closes the tunnel. The room stays up on the local network.
    pub fn stop(&self) {
        self.inner.stop();
    }
}

// ---------- the Tailscale account ----------

/// Where this machine stands with Tailscale, for the line beside the switch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Account {
    NotInstalled { url: String },
    /// Installed, but its background service is not running.
    NotRunning,
    /// Running, but nobody has signed in on this machine.
    NeedsLogin,
    /// Signed in, but switched off in Tailscale's own menu.
    Stopped { login: String },
    Ready { login: String },
    Unknown { message: String },
}

/// Asks `tailscale status` where this machine stands. Blocking: a short
/// command, but a command — call it off the window's thread.
pub fn account() -> Account {
    let Some(binary) = tailscale_binary() else {
        return Account::NotInstalled {
            url: DOWNLOAD_URL.to_string(),
        };
    };
    let mut command = Command::new(binary);
    command.args(["status", "--json"]).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    match command.output() {
        Ok(output) => read_status(
            &String::from_utf8_lossy(&output.stdout),
            &String::from_utf8_lossy(&output.stderr),
        ),
        Err(err) => Account::Unknown {
            message: format!("не удалось спросить Tailscale: {err}"),
        },
    }
}

/// `tailscale status --json`, or why it did not answer.
fn read_status(stdout: &str, stderr: &str) -> Account {
    let Ok(status) = serde_json::from_str::<serde_json::Value>(stdout) else {
        let said = format!("{stdout} {stderr}").to_lowercase();
        if said.contains("doesn't appear to be running") || said.contains("failed to connect") || said.contains("is tailscale running") {
            return Account::NotRunning;
        }
        if said.contains("logged out") || said.contains("needslogin") {
            return Account::NeedsLogin;
        }
        return Account::Unknown {
            message: stderr.trim().chars().take(200).collect(),
        };
    };
    let login = status["Self"]["UserID"]
        .as_u64()
        .map(|id| id.to_string())
        .and_then(|id| status["User"][id.as_str()]["LoginName"].as_str().map(str::to_string))
        .or_else(|| status["CurrentTailnet"]["Name"].as_str().map(str::to_string))
        .unwrap_or_default();
    match status["BackendState"].as_str().unwrap_or_default() {
        "Running" => Account::Ready { login },
        "Stopped" => Account::Stopped { login },
        "NeedsLogin" | "NoState" | "NeedsMachineAuth" => Account::NeedsLogin,
        other => Account::Unknown {
            message: format!("Tailscale в состоянии «{other}»"),
        },
    }
}

/// How signing in is going.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum LoginState {
    Starting,
    /// The page to sign in — or sign up — on. The window opens it.
    Waiting { url: String },
    Done,
    Failed { message: String, help: Option<String> },
}

/// Signing this machine in to Tailscale. A new account is made on the same
/// page, by signing in with Google, Microsoft, GitHub or Apple: Tailscale has
/// no separate sign-up.
pub struct Login {
    inner: Watched<LoginState>,
}

impl Login {
    /// `tailscale login` when nobody is signed in; `tailscale up` when somebody
    /// is but Tailscale was switched off.
    pub fn start(switched_off: bool) -> Self {
        Self::start_with(tailscale_binary(), switched_off)
    }

    fn start_with(binary: Option<PathBuf>, switched_off: bool) -> Self {
        let Some(binary) = binary else {
            let (_, state) = watch::channel(not_installed(|message, help| LoginState::Failed { message, help }));
            return Self {
                inner: Watched {
                    child: Arc::new(Mutex::new(None)),
                    state,
                },
            };
        };
        let args = [if switched_off { "up" } else { "login" }.to_string()];
        let inner = run_watched(
            &binary,
            &args,
            LoginState::Starting,
            Reading {
                line: |line| {
                    let url = line
                        .split_whitespace()
                        .find(|word| word.starts_with("https://login.tailscale.com/"))?;
                    Some(LoginState::Waiting { url: url.to_string() })
                },
                exit: |said, code| match code {
                    Some(0) => LoginState::Done,
                    _ => LoginState::Failed {
                        message: if said.is_empty() {
                            "вход не завершён".to_string()
                        } else {
                            format!("вход не завершён: {said}")
                        },
                        help: None,
                    },
                },
                spawn_error: |err| LoginState::Failed {
                    message: format!("не удалось запустить Tailscale: {err}"),
                    help: Some(DOWNLOAD_URL.to_string()),
                },
            },
        );
        Self { inner }
    }

    pub fn state(&self) -> watch::Receiver<LoginState> {
        self.inner.state.clone()
    }

    pub fn cancel(&self) {
        self.inner.stop();
    }
}

// ---------- installing Tailscale ----------

/// Tailscale's own package site: the index, the installers, their checksums.
const PACKAGES: &str = "https://pkgs.tailscale.com/stable/";

/// Who must have signed the installer, as Windows reads its signature.
const SIGNER: &str = "Tailscale Inc";

/// How installing Tailscale is going.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum InstallState {
    Checking,
    Downloading { done: u64, total: u64, version: String },
    Verifying,
    /// The Windows installer runs; it asks for administrator rights itself.
    Installing,
    Done,
    Failed { message: String },
}

/// Downloads the current Tailscale for this machine from Tailscale's own site,
/// checks it, and runs its installer. Windows only.
///
/// Checked twice before it runs: the SHA-256 Tailscale publishes beside it,
/// which catches a damaged download, and the Windows signature, which must be
/// valid and Tailscale's — what makes it Tailscale's installer and nobody
/// else's, whatever happened on the way.
pub async fn install(report: impl Fn(InstallState)) {
    report(InstallState::Checking);
    match install_steps(&report).await {
        Ok(()) => report(InstallState::Done),
        Err(err) => report(InstallState::Failed {
            message: format!("{err:#}"),
        }),
    }
}

async fn install_steps(report: &impl Fn(InstallState)) -> anyhow::Result<()> {
    use anyhow::{Context, bail};
    let path = download_verified(report).await?;

    report(InstallState::Installing);
    let installer = path.clone();
    let code = tokio::task::spawn_blocking(move || {
        Command::new("msiexec")
            .arg("/i")
            .arg(&installer)
            .args(["/passive", "/norestart"])
            .status()
            .map(|status| status.code())
    })
    .await
    .context("установщик")?
    .context("не удалось запустить установщик Windows")?;
    let _ = std::fs::remove_file(&path);
    match code {
        Some(0) | Some(3010) => Ok(()),
        Some(1602) => bail!("установка отменена"),
        Some(1618) => bail!("Windows уже что-то устанавливает — попробуйте через минуту"),
        Some(code) => bail!("установщик Windows завершился с кодом {code}"),
        None => bail!("установщик Windows прервался"),
    }
}

/// The current installer, downloaded and checked; see [`install`].
async fn download_verified(report: &impl Fn(InstallState)) -> anyhow::Result<PathBuf> {
    use anyhow::{Context, bail};
    use sha2::{Digest, Sha256};
    use std::io::Write;

    if !cfg!(windows) {
        bail!("сама ставлю Tailscale только на Windows — возьмите его на {DOWNLOAD_URL}");
    }
    let http = crate::api::client_builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
        .context("HTTP-клиент")?;

    let index: serde_json::Value = http
        .get(format!("{PACKAGES}?mode=json"))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .context("сайт Tailscale не ответил")?
        .json()
        .await
        .context("сайт Tailscale ответил непонятно")?;
    let arch = windows_arch();
    let name = index["MSIs"][arch]
        .as_str()
        .with_context(|| format!("на сайте Tailscale нет установщика для {arch}"))?
        .to_string();
    let safe = name.ends_with(".msi")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if !safe {
        bail!("странное имя установщика: {name}");
    }
    let version = index["MSIsVersion"].as_str().unwrap_or_default().to_string();

    let expected = http
        .get(format!("{PACKAGES}{name}.sha256"))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .context("не удалось получить контрольную сумму установщика")?
        .text()
        .await?
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("контрольная сумма установщика в странном виде");
    }

    let dir = std::env::temp_dir().join("ymsync-tailscale");
    std::fs::create_dir_all(&dir).context("временная папка")?;
    let path = dir.join(&name);
    let mut response = http
        .get(format!("{PACKAGES}{name}"))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .context("не удалось скачать Tailscale")?;
    let total = response.content_length().unwrap_or(0);
    let mut file = std::fs::File::create(&path).context("не удалось сохранить установщик")?;
    let mut hasher = Sha256::new();
    let mut done = 0u64;
    let mut reported = 0u64;
    report(InstallState::Downloading { done, total, version: version.clone() });
    while let Some(chunk) = response.chunk().await.context("загрузка оборвалась")? {
        file.write_all(&chunk)?;
        hasher.update(&chunk);
        done += chunk.len() as u64;
        if done - reported >= 1024 * 1024 || done == total {
            reported = done;
            report(InstallState::Downloading { done, total, version: version.clone() });
        }
    }
    file.flush()?;
    drop(file);

    report(InstallState::Verifying);
    let actual = hex::encode(hasher.finalize());
    if actual != expected {
        let _ = std::fs::remove_file(&path);
        bail!("установщик скачался с ошибкой: контрольная сумма не сошлась");
    }
    let checked = path.clone();
    tokio::task::spawn_blocking(move || verify_signature(&checked))
        .await
        .context("проверка подписи")??;

    Ok(path)
}

/// The installer for this processor, as Tailscale's index names it.
fn windows_arch() -> &'static str {
    let native = std::env::var("PROCESSOR_ARCHITEW6432")
        .or_else(|_| std::env::var("PROCESSOR_ARCHITECTURE"))
        .unwrap_or_default()
        .to_ascii_uppercase();
    if native.contains("ARM64") {
        "arm64"
    } else if native == "X86" {
        "x86"
    } else {
        "amd64"
    }
}

/// Asks Windows whether the file carries a valid signature by Tailscale.
fn verify_signature(path: &Path) -> anyhow::Result<()> {
    use anyhow::{Context, bail};
    let literal = path.display().to_string().replace('\'', "''");
    let script = format!(
        "$s = Get-AuthenticodeSignature -LiteralPath '{literal}'; \
         \"$($s.Status)|$($s.SignerCertificate.Subject)\""
    );
    let mut command = Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().context("не удалось проверить подпись установщика")?;
    let said = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let (status, subject) = said.split_once('|').unwrap_or((said.as_str(), ""));
    if status != "Valid" || !subject.contains(SIGNER) {
        bail!("подпись установщика не Tailscale ({said}) — ставить не стану");
    }
    Ok(())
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
        ("нужен вход в Tailscale на этом ПК".to_string(), Some("login".to_string()))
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
        assert!(message.contains("вход"));
        let FunnelState::Failed { message, .. } =
            failure("failed to connect to local Tailscale daemon; is Tailscale running?", Some(1))
        else {
            panic!()
        };
        assert!(message.contains("не запущен"));
    }

    #[test]
    fn the_account_is_read_from_status() {
        let running = r#"{"BackendState":"Running","Self":{"UserID":42,"DNSName":"desk.tail1234.ts.net."},"User":{"42":{"LoginName":"me@gmail.com"}}}"#;
        assert_eq!(read_status(running, ""), Account::Ready { login: "me@gmail.com".to_string() });
        let stopped = r#"{"BackendState":"Stopped","CurrentTailnet":{"Name":"me@gmail.com"}}"#;
        assert_eq!(read_status(stopped, ""), Account::Stopped { login: "me@gmail.com".to_string() });
        assert_eq!(read_status(r#"{"BackendState":"NeedsLogin"}"#, ""), Account::NeedsLogin);
        assert_eq!(
            read_status("", "failed to connect to local tailscaled; it doesn't appear to be running"),
            Account::NotRunning
        );
    }

    /// Signing in: the page to open comes from the output, and a clean exit
    /// means it is done.
    #[test]
    fn a_stand_in_login_hands_out_the_page_and_finishes() {
        let dir = std::env::temp_dir().join(format!("ymsync-login-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = if cfg!(windows) {
            let path = dir.join("tailscale.cmd");
            std::fs::write(
                &path,
                "@echo off\r\necho.\r\necho To authenticate, visit:\r\necho.\r\necho https://login.tailscale.com/a/1a2b3c\r\nping -n 2 127.0.0.1 >nul\r\necho Success.\r\nexit /b 0\r\n",
            )
            .unwrap();
            path
        } else {
            let path = dir.join("tailscale");
            std::fs::write(&path, "#!/bin/sh\necho 'To authenticate, visit:'\necho '  https://login.tailscale.com/a/1a2b3c'\nsleep 1\necho Success.\n").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            path
        };
        let login = Login::start_with(Some(script), false);
        let mut state = login.state();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let seen = runtime.block_on(async {
            let mut seen = Vec::new();
            let _ = tokio::time::timeout(std::time::Duration::from_secs(15), async {
                loop {
                    let now = state.borrow_and_update().clone();
                    if !seen.contains(&now) {
                        seen.push(now.clone());
                    }
                    if matches!(now, LoginState::Done | LoginState::Failed { .. }) {
                        break;
                    }
                    if state.changed().await.is_err() {
                        break;
                    }
                }
            })
            .await;
            seen
        });
        assert!(
            seen.contains(&LoginState::Waiting { url: "https://login.tailscale.com/a/1a2b3c".to_string() }),
            "{seen:?}"
        );
        assert_eq!(seen.last(), Some(&LoginState::Done), "{seen:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Fetches the real installer from Tailscale's site and checks it — the
    /// checksum and the Windows signature — without installing anything:
    /// `cargo test -p ymsync real_installer -- --ignored`.
    #[test]
    #[ignore]
    fn the_real_installer_passes_the_checks() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let path = runtime
            .block_on(download_verified(&|state| {
                if !matches!(state, InstallState::Downloading { .. }) {
                    println!("{state:?}");
                }
            }))
            .expect("downloaded and verified");
        println!("{} — {} bytes", path.display(), std::fs::metadata(&path).unwrap().len());
        // And a file that is not Tailscale's is refused.
        let fake = path.with_file_name("not-tailscale.msi");
        std::fs::write(&fake, b"not an installer").unwrap();
        assert!(verify_signature(&fake).is_err());
        let _ = std::fs::remove_file(&fake);
        let _ = std::fs::remove_file(&path);
    }

    /// Leaves a Funnel running and exits, as an app that is killed would; the
    /// shell around it then checks the child is gone. Windows only:
    /// `cargo test -p ymsync left_behind -- --ignored --nocapture`.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn a_funnel_left_behind_dies_with_the_app() {
        let dir = std::env::temp_dir().join("ymsync-funnel-orphan");
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("tailscale.cmd");
        std::fs::write(&script, "@echo off\r\necho https://desk.tail1234.ts.net:8443/\r\nping -n 120 127.0.0.1 >nul\r\n").unwrap();
        let funnel = Funnel::start_with(Some(script), 8787);
        let pid = funnel.inner.child.lock().unwrap().as_ref().map(|child| child.id()).unwrap();
        println!("CHILD_PID={pid}");
        let wait: u64 = std::env::var("YMSYNC_ORPHAN_WAIT").ok().and_then(|w| w.parse().ok()).unwrap_or(1);
        std::thread::sleep(std::time::Duration::from_secs(wait));
        // No stop, no drop: the process just ends — or is killed while waiting.
        std::mem::forget(funnel);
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
        assert!(funnel.inner.child.lock().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
