//! Desktop front end.
//!
//! A thin bridge: every command forwards to [`ymsync::engine`], and engine
//! snapshots are pushed to the page as `snapshot` events. No playback or sync
//! logic lives here.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;
use ymsync::api::{self, Track, YandexMusic};
use ymsync::cache::{Cache, CachedTrack};
use ymsync::config::Config;
use ymsync::discover::{self, FoundRoom};
use ymsync::engine::{Command, Snapshot};
use ymsync_proto::RepeatMode;
use ymsync::import;
use ymsync::likes::Likes;
use ymsync::player::Player;
use ymsync::playlists::{self, Playlists};
use ymsync::session::{self, Session};
use ymsync_proto::TrackRef;

/// The session slot, shared with the task that watches the engine.
///
/// Shared rather than owned by the state on purpose: when the room closes, the
/// engine ends on its own, and *something* has to empty this slot. Before, only
/// the page was told, so the slot stayed full and every later connect answered
/// «уже подключено» for the rest of the run.
type SessionSlot = Arc<Mutex<Option<Session>>>;
type FunnelSlot = Arc<std::sync::Mutex<Option<ymsync::funnel::Funnel>>>;

struct AppState {
    /// What the window is working with. Written back to `config_path` whenever a
    /// connection succeeds, so a room is set up once rather than at every launch.
    config: std::sync::Mutex<Config>,
    config_path: PathBuf,
    /// Built on first use, then reused; searching does not need a connection.
    api: Mutex<Option<Arc<YandexMusic>>>,
    /// Opened on first use and kept: the window lists the offline library before
    /// anything connects, and the engine then plays out of that same cache.
    cache: Mutex<Option<Arc<Cache>>>,
    /// The account's «Мне нравится», read off the disk for the same reason: the
    /// list and the hearts drawn from it are on screen before anything connects.
    likes: Mutex<Option<Arc<Likes>>>,
    /// Playlists kept on this device, beside the downloads.
    playlists: Mutex<Option<Arc<Playlists>>>,
    /// The engine plus whatever it brought up — a hosted relay, the file server
    /// for cached tracks. Held whole so that disconnecting closes those ports.
    session: SessionSlot,
    /// The room's door to the internet, while this machine hosts with it open.
    funnel: FunnelSlot,
    /// Signing in to Tailscale, while it is under way.
    login: Arc<std::sync::Mutex<Option<ymsync::funnel::Login>>>,
    /// Tailscale is being downloaded and installed.
    installing: Arc<std::sync::atomic::AtomicBool>,
}

impl AppState {
    fn config(&self) -> Config {
        self.config.lock().expect("config mutex").clone()
    }

    /// The API client, if this machine has a token at all.
    ///
    /// Connecting does not need one: a room that plays what is on this disk works
    /// without an account, and the actions that do need Yandex report it.
    async fn api_if_any(&self) -> Result<Option<Arc<YandexMusic>>, String> {
        if self.config().yandex_token.trim().is_empty() {
            return Ok(None);
        }
        self.api().await.map(Some)
    }

    /// The API client, created on demand so the window can open even when no
    /// token is configured yet.
    async fn api(&self) -> Result<Arc<YandexMusic>, String> {
        let mut slot = self.api.lock().await;
        if let Some(api) = slot.as_ref() {
            return Ok(Arc::clone(api));
        }
        let config = self.config();
        let token = config.require_yandex_token().map_err(fail)?;
        let api = Arc::new(YandexMusic::new(token).map_err(fail)?);
        *slot = Some(Arc::clone(&api));
        Ok(api)
    }

    async fn cache(&self) -> Result<Arc<Cache>, String> {
        let mut slot = self.cache.lock().await;
        if let Some(cache) = slot.as_ref() {
            return Ok(Arc::clone(cache));
        }
        let cache = session::open_cache(&self.config()).map_err(fail)?;
        *slot = Some(Arc::clone(&cache));
        Ok(cache)
    }

    /// The stored «Мне нравится». Lives beside the downloads, so it needs the
    /// cache directory and nothing else — no token, no connection.
    async fn likes(&self) -> Result<Arc<Likes>, String> {
        let cache = self.cache().await?;
        let mut slot = self.likes.lock().await;
        if let Some(likes) = slot.as_ref() {
            return Ok(Arc::clone(likes));
        }
        let likes = session::open_likes(&cache);
        *slot = Some(Arc::clone(&likes));
        Ok(likes)
    }

    /// The playlists on this device. Like the likes, they need only the cache
    /// directory.
    async fn playlists(&self) -> Result<Arc<Playlists>, String> {
        let cache = self.cache().await?;
        let mut slot = self.playlists.lock().await;
        if let Some(playlists) = slot.as_ref() {
            return Ok(Arc::clone(playlists));
        }
        let playlists = Playlists::open(cache.directory());
        *slot = Some(Arc::clone(&playlists));
        Ok(playlists)
    }

    /// Remembers the settings a successful connection was made with.
    ///
    /// Reported rather than swallowed on failure: silently not saving a password
    /// looks exactly like saving it until the next launch asks for it again.
    fn remember(&self, config: Config) -> Result<(), String> {
        let path = self.config_path.clone();
        *self.config.lock().expect("config mutex") = config.clone();
        config.save(&path).map_err(fail)
    }
}

/// Anything the page needs before connecting.
#[derive(Serialize)]
struct Settings {
    relay: String,
    room: String,
    /// The room's password. Local to this machine and shown as typed: it is what
    /// you read out to whoever joins from the sofa.
    password: String,
    volume: f32,
    has_yandex_token: bool,
    config_path: String,
    /// This app will run the room's relay itself rather than dial one.
    hosting: bool,
    /// Address to advertise while hosting; empty means "work it out".
    advertise: String,
    /// A hosted room is also opened to the internet.
    internet: bool,
    /// The cloud server new rooms are made on; empty when there is none.
    cloud_url: String,
    /// Cached tracks will be offered to the rest of the room over the network.
    sharing: bool,
    cache_dir: String,
    /// 0 means no limit.
    cache_limit_bytes: u64,
    /// Everything that plays is kept, not only explicit downloads.
    auto_cache: bool,
    /// The name chosen for the room's list; empty when none was.
    name: String,
    /// What the room will actually be told — the chosen name or the computer's.
    display_name: String,
    /// The equaliser's five bands, in decibels.
    equalizer: Vec<f32>,
    /// The chosen sound card; empty follows Windows.
    output_device: String,
    /// The drift from the room is shown in the player bar.
    show_drift: bool,
    /// Playlists pinned to the home screen.
    pinned_playlists: Vec<api::PlaylistInfo>,
}

#[tauri::command]
fn settings(state: State<'_, AppState>) -> Settings {
    let cfg = state.config();
    Settings {
        relay: cfg.relay.clone(),
        room: cfg.room.clone(),
        password: cfg.room_token.clone(),
        volume: cfg.volume,
        has_yandex_token: !cfg.yandex_token.trim().is_empty(),
        config_path: state.config_path.display().to_string(),
        hosting: cfg.host.enabled,
        advertise: cfg.host.advertise.clone(),
        internet: cfg.host.internet,
        cloud_url: cfg.cloud_url.clone(),
        sharing: cfg.share.enabled,
        // A path that cannot be worked out is not worth failing the whole window
        // over: the panel simply shows no location.
        cache_dir: cfg
            .cache
            .directory()
            .map(|dir| dir.display().to_string())
            .unwrap_or_default(),
        cache_limit_bytes: cfg.cache.limit_bytes(),
        auto_cache: cfg.cache.auto,
        name: cfg.name.clone(),
        display_name: cfg.display_name(),
        equalizer: cfg.equalizer.clone(),
        output_device: cfg.output_device.clone(),
        show_drift: cfg.show_drift,
        pinned_playlists: cfg.pinned_playlists.clone(),
    }
}

/// Pins a playlist to the home screen, or unpins it. Answers with the pinned
/// list as it now stands.
#[tauri::command]
fn pin_playlist(
    playlist: api::PlaylistInfo,
    pinned: bool,
    state: State<'_, AppState>,
) -> Result<Vec<api::PlaylistInfo>, String> {
    let mut cfg = state.config();
    let same = |p: &api::PlaylistInfo| p.owner == playlist.owner && p.kind == playlist.kind;
    if pinned {
        // Pinning again refreshes the title, the cover and the count.
        match cfg.pinned_playlists.iter_mut().find(|p| same(p)) {
            Some(existing) => *existing = playlist,
            None => cfg.pinned_playlists.push(playlist),
        }
    } else {
        cfg.pinned_playlists.retain(|p| !same(p));
    }
    let list = cfg.pinned_playlists.clone();
    state.remember(cfg)?;
    Ok(list)
}

/// Puts a ym-sync cloud server up on the person's own Cloudflare account with
/// their API token, and keeps its address as the server new rooms are made on.
/// Progress comes as `cloud-deploy` events. The token is used for this and not
/// kept.
#[tauri::command]
async fn cloud_deploy(app: AppHandle, token: String, state: State<'_, AppState>) -> Result<String, String> {
    let worker = ymsync::cloudflare::Worker {
        module: include_bytes!("../../cloud/dist/index.js"),
        wasm: include_bytes!("../../cloud/dist/index_bg.wasm"),
    };
    let progress = app.clone();
    let url = ymsync::cloudflare::deploy(&token, worker, move |step| {
        let _ = progress.emit("cloud-deploy", step);
    })
    .await
    .map_err(|err| {
        let message = format!("{err:#}");
        let _ = app.emit("cloud-deploy", ymsync::cloudflare::DeployState::Failed { message: message.clone() });
        message
    })?;
    let mut cfg = state.config();
    cfg.cloud_url = url.clone();
    state.remember(cfg)?;
    Ok(url)
}

/// Remembers the cloud server new rooms are made on.
#[tauri::command]
fn set_cloud_url(url: String, state: State<'_, AppState>) -> Result<(), String> {
    let mut cfg = state.config();
    cfg.cloud_url = url.trim().trim_end_matches('/').to_string();
    state.remember(cfg)
}

/// Shows or hides the drift from the room in the player bar.
#[tauri::command]
fn set_show_drift(on: bool, state: State<'_, AppState>) -> Result<(), String> {
    let mut cfg = state.config();
    cfg.show_drift = on;
    state.remember(cfg)
}

/// The sound cards that can be played to right now.
#[tauri::command]
async fn audio_outputs() -> Result<Vec<String>, String> {
    // Off the window's thread: listing devices goes through COM.
    tokio::task::spawn_blocking(ymsync::player::output_devices)
        .await
        .map_err(fail)
}

/// Chooses the sound card. Heard at once, and kept for the next launch.
#[tauri::command]
fn set_audio_output(name: String, state: State<'_, AppState>) -> Result<(), String> {
    let name = name.trim().to_string();
    ymsync::player::set_output_device(&name);
    let mut cfg = state.config();
    cfg.output_device = name;
    state.remember(cfg)
}

/// Moves the volume, connected or not. `save` writes it to `config.toml`: the
/// page asks for that once the slider stops, not on every step of a drag.
#[tauri::command]
async fn set_volume(volume: f32, save: bool, state: State<'_, AppState>) -> Result<(), String> {
    let volume = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { return Ok(()) };
    if let Some(session) = state.session.lock().await.as_ref() {
        session.handle().send(Command::SetVolume(volume));
    }
    let mut cfg = state.config();
    if save {
        cfg.volume = volume;
        state.remember(cfg)
    } else {
        // Kept in memory at once, so a connect made mid-drag starts here.
        cfg.volume = volume;
        *state.config.lock().expect("config mutex") = cfg;
        Ok(())
    }
}

/// Moves the equaliser's bands. Heard at once while a room plays, and kept for
/// the next one.
#[tauri::command]
async fn set_equalizer(gains: Vec<f32>, state: State<'_, AppState>) -> Result<(), String> {
    let gains: Vec<f32> = gains
        .into_iter()
        .take(ymsync::eq::BANDS)
        .map(|gain| if gain.is_finite() { gain.clamp(-ymsync::eq::MAX_GAIN_DB, ymsync::eq::MAX_GAIN_DB) } else { 0.0 })
        .collect();
    if let Some(session) = state.session.lock().await.as_ref() {
        session.handle().send(Command::SetEqualizer(gains.clone()));
    }
    let mut cfg = state.config();
    cfg.equalizer = gains;
    state.remember(cfg)
}

/// What this device has played, newest first.
#[tauri::command]
async fn history(state: State<'_, AppState>) -> Result<Vec<ymsync::history::Played>, String> {
    let cache = state.cache().await?;
    Ok(tokio::task::spawn_blocking(move || ymsync::history::read(cache.directory()))
        .await
        .map_err(fail)?)
}

#[tauri::command]
async fn clear_history(state: State<'_, AppState>) -> Result<(), String> {
    let cache = state.cache().await?;
    ymsync::history::clear(cache.directory()).map_err(fail)
}

/// Tracks like `track_id`, for the «Похожие» page.
#[tauri::command]
async fn similar(track_id: String, state: State<'_, AppState>) -> Result<Vec<TrackRef>, String> {
    if playlists::is_own_file(&track_id) {
        return Err("это свой файл — похожие Яндекс подбирает только для своих треков".to_string());
    }
    let api = state.api().await?;
    let tracks = api.similar_tracks(track_id.trim()).await.map_err(fail)?;
    Ok(tracks.iter().map(Track::to_track_ref).collect())
}

/// Moves a queued track, for the whole room.
#[tauri::command]
async fn move_track(from: usize, to: usize, state: State<'_, AppState>) -> Result<(), String> {
    send(&state, Command::MoveTrack { from, to }).await
}

/// Saves the settings page. Everything takes effect at once: a running room
/// hears the new name, and the cache keeps to the new limit from the next track.
#[tauri::command]
async fn save_settings(
    name: String,
    cache_limit_gb: f64,
    auto_cache: bool,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let mut cfg = state.config();
    cfg.name = name.trim().to_string();
    cfg.cache.limit_gb = if cache_limit_gb.is_finite() {
        cache_limit_gb.max(0.0)
    } else {
        0.0
    };
    cfg.cache.auto = auto_cache;
    state.remember(cfg.clone())?;

    if let Some(cache) = state.cache.lock().await.as_ref() {
        cache.set_limit_bytes(cfg.cache.limit_bytes());
    }
    if let Some(session) = state.session.lock().await.as_ref() {
        session.handle().send(Command::SetName(cfg.display_name()));
        session.handle().send(Command::SetAutoCache(auto_cache));
    }
    Ok(settings(state))
}

/// Connects, optionally running the room's relay in this process.
///
/// The two buttons in the window are this one command: «Подключиться» dials
/// `relay`, «Хостить» binds a relay here and dials that instead. Hosting has to
/// be decided at this point because the relay is bound before the engine connects
/// to it.
///
/// Everything that worked is written back to `config.toml`, so the name and the
/// password of a room are typed once.
#[tauri::command]
async fn connect(
    app: AppHandle,
    host: bool,
    advertise: String,
    relay: String,
    room: String,
    password: String,
    internet: Option<bool>,
    state: State<'_, AppState>,
) -> Result<Snapshot, String> {
    let mut slot = state.session.lock().await;
    if slot.is_some() {
        return Err("уже подключено".to_string());
    }

    let room = room.trim().to_string();
    let password = password.trim().to_string();
    let relay = relay.trim().to_string();
    if password.is_empty() {
        return Err("введите пароль комнаты".to_string());
    }
    if !host && relay.is_empty() {
        return Err("вставьте ссылку на комнату или найдите её кнопкой «Найти в сети»".to_string());
    }

    let mut cfg = state.config();
    // The room's name comes with its link; only hosting keeps one of its own.
    if !room.is_empty() {
        cfg.room = room;
    }
    cfg.room_token = password;
    cfg.host.enabled = host;
    if let Some(internet) = internet {
        cfg.host.internet = internet;
    }
    if host {
        // Empty means «определи сам» rather than «оставь как было»: the field is
        // filled from the file, so what is in it now is what the user meant.
        cfg.host.advertise = advertise.trim().to_string();
    } else {
        cfg.relay = relay;
    }

    let api = state.api_if_any().await?;
    let cache = state.cache().await?;
    let likes = state.likes().await?;
    let volume = cfg.volume;
    // Opening the audio device blocks briefly.
    let player = tokio::task::spawn_blocking(move || Player::new(volume))
        .await
        .map_err(fail)?
        .map_err(fail)?;

    // Hosting the room and serving cached tracks are both set up here, in the
    // order the engine needs them.
    let session = session::start(&cfg, api, Arc::new(player), cache, likes)
        .await
        .map_err(fail)?;
    let snapshot = session.handle().snapshot();

    let open_to_internet = cfg.host.enabled && cfg.host.internet;
    let room_name = if cfg.room.trim().is_empty() { "home".to_string() } else { cfg.room.clone() };
    if let Err(err) = state.remember(cfg) {
        let _ = app.emit("notice", format!("не удалось сохранить настройки: {err}"));
    }
    if open_to_internet && let Some(port) = session.relay_port() {
        open_funnel(&app, &state.funnel, port, &room_name);
    }

    // Push every engine state change to the page, and hand the session back when
    // the engine stops — which is what happens when the room closes.
    let mut snapshots = session.handle().subscribe();
    let slot_for_watch = Arc::clone(&state.session);
    let funnel_for_watch = Arc::clone(&state.funnel);
    tauri::async_runtime::spawn(async move {
        while snapshots.changed().await.is_ok() {
            let snapshot = snapshots.borrow_and_update().clone();
            if app.emit("snapshot", snapshot).is_err() {
                break;
            }
        }
        // The engine is already gone; this closes the ports it brought up — the
        // hosted relay, the file server — so the next connect can bind them again.
        // A manual disconnect has already taken its session. Never tear down
        // the next room if its invitation was opened during shutdown.
        let mut slot = slot_for_watch.lock().await;
        if slot.as_ref().is_some_and(|s| snapshots.same_channel(&s.handle().subscribe())) {
            if let Some(session) = slot.take() {
                let _ = session.shutdown().await;
            }
            close_funnel(&app, &funnel_for_watch);
            let _ = app.emit("closed", ());
        }
    });

    *slot = Some(session);
    Ok(snapshot)
}

/// Opens the hosted relay to the internet and tells the page how it goes.
fn open_funnel(app: &AppHandle, slot: &FunnelSlot, port: u16, room: &str) {
    use ymsync::funnel::FunnelState;
    // What is handed out is a link to the room, not the bare address.
    let room = room.to_string();
    let as_link = move |state: FunnelState| match state {
        FunnelState::Ready { url } => FunnelState::Ready {
            url: ymsync::link::link_to(&url, &room),
        },
        other => other,
    };
    let funnel = ymsync::funnel::Funnel::start(port);
    let mut states = funnel.state();
    let _ = app.emit("internet", as_link(funnel.current()));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        while states.changed().await.is_ok() {
            let state = as_link(states.borrow_and_update().clone());
            if app.emit("internet", state).is_err() {
                break;
            }
        }
    });
    // Replacing an older one closes it.
    *slot.lock().expect("funnel mutex") = Some(funnel);
}

/// The room this machine hosts, by the name its link carries.
fn room_of(state: &AppState) -> String {
    let room = state.config().room;
    if room.trim().is_empty() { "home".to_string() } else { room }
}

fn close_funnel(app: &AppHandle, slot: &FunnelSlot) {
    if let Some(funnel) = slot.lock().expect("funnel mutex").take() {
        funnel.stop();
        let _ = app.emit("internet", ymsync::funnel::FunnelState::Stopped);
    }
}

/// Opens or closes the room to the internet while it is hosted here, and keeps
/// the choice for the next time.
#[tauri::command]
async fn set_internet(app: AppHandle, on: bool, state: State<'_, AppState>) -> Result<(), String> {
    let mut cfg = state.config();
    cfg.host.internet = on;
    state.remember(cfg)?;
    let port = state.session.lock().await.as_ref().and_then(Session::relay_port);
    match (on, port) {
        (true, Some(port)) => open_funnel(&app, &state.funnel, port, &room_of(&state)),
        _ => close_funnel(&app, &state.funnel),
    }
    Ok(())
}

/// Where the internet door stands, for a page that was reloaded.
#[tauri::command]
fn internet_state(state: State<'_, AppState>) -> Option<ymsync::funnel::FunnelState> {
    state.funnel.lock().expect("funnel mutex").as_ref().map(|funnel| funnel.current())
}

/// Where this machine stands with Tailscale: installed, running, signed in.
#[tauri::command]
async fn tailscale_account() -> Result<ymsync::funnel::Account, String> {
    tokio::task::spawn_blocking(ymsync::funnel::account)
        .await
        .map_err(fail)
}

/// Signs this machine in to Tailscale — or up: a new account is made on the
/// same page. The page opens in the browser by itself; progress comes to the
/// window as `tailscale-login` events. Once signed in, a room hosted here with
/// the internet switched on is opened again.
#[tauri::command]
async fn tailscale_login(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use ymsync::funnel::{Account, Login, LoginState};
    let account = tokio::task::spawn_blocking(ymsync::funnel::account)
        .await
        .map_err(fail)?;
    match account {
        Account::Ready { .. } => {
            let _ = app.emit("tailscale-login", LoginState::Done);
            return Ok(());
        }
        Account::NotInstalled { .. } => return Err("Tailscale не установлен".to_string()),
        Account::NotRunning => {
            return Err("Tailscale не запущен — откройте его из меню «Пуск»".to_string());
        }
        _ => {}
    }
    let login = Login::start(matches!(account, Account::Stopped { .. }));
    let mut states = login.state();
    // A new attempt replaces an older one, which is cancelled on the way out.
    *state.login.lock().expect("login mutex") = Some(login);

    let session = Arc::clone(&state.session);
    let funnel = Arc::clone(&state.funnel);
    let slot = Arc::clone(&state.login);
    let internet = state.config().host.internet;
    let room = room_of(&state);
    tauri::async_runtime::spawn(async move {
        let mut opened = false;
        loop {
            let now = states.borrow_and_update().clone();
            if let LoginState::Waiting { url } = &now
                && !opened
            {
                opened = true;
                let _ = open_external(url.clone());
            }
            let _ = app.emit("tailscale-login", now.clone());
            match now {
                LoginState::Done => {
                    slot.lock().expect("login mutex").take();
                    if internet && let Some(port) = session.lock().await.as_ref().and_then(Session::relay_port) {
                        open_funnel(&app, &funnel, port, &room);
                    }
                    break;
                }
                LoginState::Failed { .. } => {
                    slot.lock().expect("login mutex").take();
                    break;
                }
                _ => {}
            }
            if states.changed().await.is_err() {
                break;
            }
        }
    });
    Ok(())
}

/// Downloads Tailscale from its own site, checks it and runs its installer.
/// Progress comes to the window as `tailscale-install` events.
#[tauri::command]
fn tailscale_install(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    if state.installing.swap(true, Ordering::SeqCst) {
        return Err("Tailscale уже устанавливается".to_string());
    }
    let installing = Arc::clone(&state.installing);
    tauri::async_runtime::spawn(async move {
        ymsync::funnel::install(|progress| {
            let _ = app.emit("tailscale-install", progress);
        })
        .await;
        installing.store(false, Ordering::SeqCst);
    });
    Ok(())
}

/// Gives up a sign-in that was started and not finished.
#[tauri::command]
fn tailscale_login_cancel(state: State<'_, AppState>) {
    if let Some(login) = state.login.lock().expect("login mutex").take() {
        login.cancel();
    }
}

/// Opens one of Tailscale's pages in the browser: where to install it, where
/// to sign in, and where to allow Funnel. Nothing else is let through.
#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    let allowed = [
        "https://tailscale.com/",
        "https://login.tailscale.com/",
        "https://dash.cloudflare.com/",
    ];
    if !allowed.iter().any(|prefix| url.starts_with(prefix)) || url.chars().any(|c| c.is_whitespace() || c == '"') {
        return Err("эту ссылку приложение не открывает".to_string());
    }
    std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", &url])
        .spawn()
        .map(|_| ())
        .map_err(fail)
}

/// Saves the Yandex token typed into the window, checking it first.
///
/// Yandex is asked before anything is written, so a wrong token is caught while it
/// is still on screen instead of surfacing as a puzzling failure on connect. Only
/// an outright refusal counts against the token: when Yandex cannot be reached the
/// check is skipped and the token stored with a warning, because a machine with no
/// internet has to be configurable too — and an unreachable server says nothing
/// about whether the token is any good.
///
/// Returns what to tell the user: whose account it is, and whether it has Плюс.
#[tauri::command]
async fn save_token(token: String, state: State<'_, AppState>) -> Result<String, String> {
    accept_token(token, &state).await
}

async fn accept_token(token: String, state: &AppState) -> Result<String, String> {
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err("впишите токен — где его взять, написано в README".to_string());
    }

    let api = Arc::new(YandexMusic::new(&token).map_err(fail)?);
    let verdict = match api.account_status().await {
        Ok(status) => {
            let who = if status.account.display_name.is_empty() {
                status.account.login.clone()
            } else {
                status.account.display_name.clone()
            };
            let has_plus = status.plus.as_ref().is_some_and(|plus| plus.has_plus);
            if has_plus {
                format!("токен принят: {who}")
            } else {
                format!("токен принят: {who} — но у аккаунта нет Плюса, полные треки недоступны")
            }
        }
        // Yandex answered, and the answer was no: keep the field as typed.
        Err(err) if err.downcast_ref::<api::TokenRejected>().is_some() => {
            return Err(fail(err));
        }
        Err(err) => format!("токен сохранён, но проверить не удалось: {err:#}"),
    };

    let mut cfg = state.config();
    cfg.yandex_token = token;
    state.remember(cfg)?;
    // Reuse the client just built, and replace an older one: the window may have
    // been running with a token that has since expired.
    *state.api.lock().await = Some(api);
    Ok(verdict)
}

#[tauri::command]
async fn disconnect(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    close_funnel(&app, &state.funnel);
    if let Some(session) = state.session.lock().await.take() {
        session.shutdown().await.map_err(fail)?;
    }
    Ok(())
}

#[tauri::command]
async fn snapshot(state: State<'_, AppState>) -> Result<Option<Snapshot>, String> {
    Ok(state
        .session
        .lock()
        .await
        .as_ref()
        .map(|session| session.handle().snapshot()))
}

#[tauri::command]
async fn search(
    query: String,
    limit: usize,
    state: State<'_, AppState>,
) -> Result<Vec<TrackRef>, String> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let api = state.api().await?;
    let found = api
        .search_tracks(query.trim(), limit.clamp(1, 50))
        .await
        .map_err(fail)?;
    Ok(found.iter().map(Track::to_track_ref).collect())
}

/// Albums matching the query, for the row of cards above the tracks.
#[tauri::command]
async fn search_albums(
    query: String,
    limit: usize,
    state: State<'_, AppState>,
) -> Result<Vec<api::AlbumInfo>, String> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let api = state.api().await?;
    api.search_albums(query.trim(), limit.clamp(1, 30))
        .await
        .map_err(fail)
}

/// An album's tracks, in disc order, for the album page. Nothing is queued:
/// the page shows them first, and playing is a button there.
#[tauri::command]
async fn album_tracks(id: String, state: State<'_, AppState>) -> Result<Vec<TrackRef>, String> {
    let api = state.api().await?;
    let tracks = api.album_tracks(id.trim()).await.map_err(fail)?;
    Ok(tracks.iter().map(Track::to_track_ref).collect())
}

/// Resolves `kind`/`value` into tracks and queues them. Returns how many were
/// added; the wave reports 0, since it delivers as it goes.
#[tauri::command]
async fn play_source(
    kind: String,
    value: String,
    replace: bool,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    // A station of tracks like this one: the same machinery as the wave.
    if kind == "radio" {
        if playlists::is_own_file(&value) {
            return Err("радио подбирается только по трекам Яндекса".to_string());
        }
        send(
            &state,
            Command::PlayStation {
                id: format!("track:{}", value.trim()),
                replace,
            },
        )
        .await?;
        return Ok(0);
    }

    // The wave has no list to resolve: the engine follows the station itself.
    if kind == "wave" {
        send(
            &state,
            Command::PlayStation {
                id: api::WAVE_STATION.to_string(),
                replace,
            },
        )
        .await?;
        return Ok(0);
    }

    let api = state.api().await?;
    let tracks = match kind.as_str() {
        "track" => {
            let id = api::parse_track_id(&value).map_err(fail)?;
            vec![api.track(&id).await.map_err(fail)?]
        }
        "search" => {
            let found = api.search_tracks(value.trim(), 1).await.map_err(fail)?;
            if found.is_empty() {
                return Err(format!("по запросу «{value}» ничего не найдено"));
            }
            found
        }
        "album" => {
            let id = api::parse_album_id(&value).map_err(fail)?;
            api.album_tracks(&id).await.map_err(fail)?
        }
        "playlist" => {
            let (owner, number) = api::parse_playlist_ref(&value).map_err(fail)?;
            api.playlist_tracks(&owner, &number).await.map_err(fail)?
        }
        "likes" => api.liked_tracks().await.map_err(fail)?,
        other => return Err(format!("неизвестный источник: {other}")),
    };

    let queue: Vec<TrackRef> = tracks.iter().map(Track::to_track_ref).collect();
    let length = queue.len();
    send(&state, queue_command(queue, 0, replace)).await?;
    Ok(length)
}

/// Queues an explicit list, e.g. one row from the search results.
#[tauri::command]
async fn queue_tracks(
    tracks: Vec<TrackRef>,
    start: usize,
    replace: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if tracks.is_empty() {
        return Err("пустой список".to_string());
    }
    send(&state, queue_command(tracks, start, replace)).await
}

/// Puts tracks right after the one playing, for the whole room.
#[tauri::command]
async fn play_next(tracks: Vec<TrackRef>, state: State<'_, AppState>) -> Result<(), String> {
    if tracks.is_empty() {
        return Err("пустой список".to_string());
    }
    send(&state, Command::PlayNext { tracks }).await
}

/// The playlists for the collection: this device's first, then the account's.
///
/// The account's need Yandex; when it cannot be reached the local ones are still
/// shown, and only a collection with nothing at all reports the failure.
#[tauri::command]
async fn my_playlists(state: State<'_, AppState>) -> Result<Vec<api::PlaylistInfo>, String> {
    let mut all = state.playlists().await?.list();
    match state.api_if_any().await {
        Ok(Some(api)) => match api.my_playlists().await {
            Ok(found) => all.extend(found),
            Err(err) if all.is_empty() => return Err(fail(err)),
            Err(err) => tracing::info!("плейлисты аккаунта не загрузились: {err:#}"),
        },
        Ok(None) => {}
        Err(err) if all.is_empty() => return Err(err),
        Err(_) => {}
    }
    Ok(all)
}

/// Puts a track into a playlist: one on this device, or one of the account's.
/// Answers what to tell the listener.
#[tauri::command]
async fn add_to_playlist(
    owner: String,
    kind: String,
    track: TrackRef,
    state: State<'_, AppState>,
) -> Result<String, String> {
    if owner == playlists::LOCAL_OWNER {
        let added = state.playlists().await?.add(&kind, track).map_err(fail)?;
        return Ok(if added { "добавлено в плейлист" } else { "уже есть в этом плейлисте" }.to_string());
    }
    if playlists::is_own_file(&track.track_id) {
        return Err("свой файл нельзя добавить в плейлист Яндекса — только в плейлист на этом устройстве".to_string());
    }
    let api = state.api().await?;
    let added = api
        .add_to_playlist(&kind, &track.track_id, track.album_id.as_deref())
        .await
        .map_err(fail)?;
    Ok(if added { "добавлено в плейлист" } else { "уже есть в этом плейлисте" }.to_string())
}

/// An artist's page, for the artist of a track.
#[derive(Serialize)]
struct ArtistPage {
    artist: api::ArtistInfo,
    /// Most popular first.
    tracks: Vec<TrackRef>,
    /// Their own albums, newest first. Empty if Yandex would not say.
    albums: Vec<api::AlbumInfo>,
}

/// The page of whoever sings `track_id`.
#[tauri::command]
async fn artist_page(track_id: String, state: State<'_, AppState>) -> Result<ArtistPage, String> {
    if playlists::is_own_file(&track_id) {
        return Err("это свой файл — у Яндекса нет страницы его исполнителя".to_string());
    }
    let api = state.api().await?;
    let artist_id = api
        .artist_of(track_id.trim())
        .await
        .map_err(fail)?
        .ok_or_else(|| "Яндекс не знает исполнителя этого трека".to_string())?;
    let (page, albums) = tokio::join!(api.artist_page(&artist_id), api.artist_albums(&artist_id));
    let (artist, tracks) = page.map_err(fail)?;
    Ok(ArtistPage {
        artist,
        tracks: tracks.iter().map(Track::to_track_ref).collect(),
        // A page without its albums row is still the page.
        albums: albums.unwrap_or_default(),
    })
}

/// Makes a playlist on this device, optionally with a first track.
#[tauri::command]
async fn create_playlist(
    title: String,
    track: Option<TrackRef>,
    state: State<'_, AppState>,
) -> Result<api::PlaylistInfo, String> {
    let playlists = state.playlists().await?;
    let mut card = playlists.create(&title).map_err(fail)?;
    if let Some(track) = track {
        playlists.add(&card.kind, track).map_err(fail)?;
        card.track_count = 1;
    }
    Ok(card)
}

/// Deletes a playlist on this device. The account's are left to Yandex's apps.
#[tauri::command]
async fn delete_playlist(kind: String, state: State<'_, AppState>) -> Result<(), String> {
    state.playlists().await?.delete(&kind).map_err(fail)
}

/// Takes a track out of a playlist on this device.
#[tauri::command]
async fn remove_from_playlist(
    kind: String,
    track_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.playlists().await?.remove_track(&kind, &track_id).map_err(fail)
}

/// A playlist's tracks, for its page. Like an album's, nothing is queued here.
#[tauri::command]
async fn playlist_tracks(
    owner: String,
    kind: String,
    state: State<'_, AppState>,
) -> Result<Vec<TrackRef>, String> {
    if owner == playlists::LOCAL_OWNER {
        return state.playlists().await?.tracks(&kind).map_err(fail);
    }
    let api = state.api().await?;
    let tracks = api
        .playlist_tracks(owner.trim(), kind.trim())
        .await
        .map_err(fail)?;
    Ok(tracks.iter().map(Track::to_track_ref).collect())
}

/// The words of a track; `None` when Yandex has none.
#[tauri::command]
async fn lyrics(id: String, state: State<'_, AppState>) -> Result<Option<api::Lyrics>, String> {
    // An imported file is not Yandex's to know the words of.
    if playlists::is_own_file(&id) {
        return Ok(None);
    }
    let api = state.api().await?;
    api.lyrics(id.trim()).await.map_err(fail)
}

/// Where the login window starts: Yandex's own sign-in, for the client id the
/// Яндекс Музыка apps use, so the token it hands back works with the music API.
const LOGIN_URL: &str = "https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d";

/// The token in a redirect like `https://music.yandex.ru/#access_token=…&…`.
fn token_from_redirect(url: &tauri::Url) -> Option<String> {
    let fragment = url.fragment()?;
    fragment
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == "access_token")
        .map(|(_, value)| value.to_string())
        .filter(|token| !token.is_empty())
}

/// Opens Yandex's sign-in in a window of its own and takes the token from where
/// it sends the browser afterwards.
///
/// The password goes to Yandex's page and nowhere else; this app only ever sees
/// the token in the final redirect, which is caught before that page loads. The
/// outcome comes back to the main window as a `login` event.
#[tauri::command]
async fn yandex_login(app: AppHandle) -> Result<(), String> {
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    if let Some(window) = app.get_webview_window("login") {
        let _ = window.set_focus();
        return Ok(());
    }
    let url: tauri::Url = LOGIN_URL.parse().map_err(fail)?;
    // Both hooks look, because which of them sees the fragment varies by
    // webview; the flag makes sure the token is taken once.
    let taken = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let take = {
        let app = app.clone();
        move |url: &tauri::Url| -> bool {
            let Some(token) = token_from_redirect(url) else {
                return false;
            };
            if taken.swap(true, std::sync::atomic::Ordering::SeqCst) {
                return true;
            }
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(window) = app.get_webview_window("login") {
                    let _ = window.close();
                }
                let state = app.state::<AppState>();
                let outcome = accept_token(token, &state).await;
                let _ = app.emit("login", LoginOutcome::from(outcome));
            });
            true
        }
    };
    let take = Arc::new(take);
    let on_nav = Arc::clone(&take);
    let on_load = Arc::clone(&take);
    WebviewWindowBuilder::new(&app, "login", WebviewUrl::External(url))
        .title("Вход в Яндекс")
        .inner_size(480.0, 720.0)
        .on_navigation(move |url| !on_nav(url))
        .on_page_load(move |_, payload| {
            on_load(payload.url());
        })
        .build()
        .map_err(fail)?;
    Ok(())
}

/// What the main window is told when the login window is done.
#[derive(Clone, Serialize)]
struct LoginOutcome {
    ok: bool,
    message: String,
}

impl From<Result<String, String>> for LoginOutcome {
    fn from(outcome: Result<String, String>) -> Self {
        match outcome {
            Ok(message) => Self { ok: true, message },
            Err(message) => Self { ok: false, message },
        }
    }
}

fn queue_command(tracks: Vec<TrackRef>, start: usize, replace: bool) -> Command {
    if replace {
        Command::SetQueue { tracks, start }
    } else {
        Command::Enqueue { tracks }
    }
}

#[tauri::command]
async fn control(
    action: String,
    value: Option<f64>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let number = value.unwrap_or_default();
    let command = match action.as_str() {
        "toggle" => Command::TogglePause,
        "next" => Command::Next,
        "prev" => Command::Prev,
        "seek" => Command::SeekTo(number.max(0.0) as u64),
        "seek_by" => Command::SeekBy(number as i64),
        "volume" => Command::SetVolume(number as f32),
        "index" => Command::PlayIndex(number.max(0.0) as usize),
        "stop_wave" => Command::StopStation,
        "remove" => Command::RemoveTrack(number.max(0.0) as usize),
        "repeat" => Command::SetRepeat(match number as i64 {
            1 => RepeatMode::All,
            2 => RepeatMode::One,
            _ => RepeatMode::Off,
        }),
        "shuffle" => Command::SetShuffle(number != 0.0),
        other => return Err(format!("неизвестное действие: {other}")),
    };
    send(&state, command).await
}

/// Asks the local network which rooms are out there.
///
/// Needs no connection and no tokens: this is what you press *before* knowing
/// where to connect. Answering rooms name themselves and count their listeners —
/// getting in still needs the room's secret.
#[tauri::command]
async fn find_rooms(wait: u64) -> Result<Vec<FoundRoom>, String> {
    let wait = Duration::from_millis(wait.clamp(100, 5_000));
    discover::find_rooms(wait).await.map_err(fail)
}

/// What to offer while the listener is still typing.
///
/// Yandex's own suggest endpoint, which is what its apps draw their dropdown
/// from. Cheap enough for a keystroke, unlike a full search — and it needs no
/// room, only a token.
#[tauri::command]
async fn suggest(part: String, state: State<'_, AppState>) -> Result<api::Suggest, String> {
    let part = part.trim().to_string();
    if part.is_empty() {
        return Ok(api::Suggest::default());
    }
    let api = state.api().await?;
    api.suggest(&part).await.map_err(fail)
}

/// A newer release, as the window shows it.
#[derive(Serialize)]
struct UpdateInfo {
    version: String,
    /// The release notes, as written on GitHub.
    notes: Option<String>,
}

/// Asks GitHub whether a newer version is out.
///
/// `None` when this is the latest — and also when the check could not be made:
/// no internet, or no release published yet. Neither is worth a message on every
/// launch, so failures are logged and the window just says nothing.
#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    use tauri_plugin_updater::UpdaterExt;
    let updater = app.updater().map_err(fail)?;
    match updater.check().await {
        Ok(Some(update)) => Ok(Some(UpdateInfo {
            version: update.version.clone(),
            notes: update.body.clone(),
        })),
        Ok(None) => Ok(None),
        Err(err) => {
            tracing::info!("проверка обновлений не удалась: {err:#}");
            Ok(None)
        }
    }
}

/// Downloads the newer version, checks its signature, installs it and restarts.
///
/// The signature check is the plugin's, against the public key in
/// tauri.conf.json: a file that was not signed with this project's key is
/// refused before anything is installed. The room is left first, so the other
/// listeners see this device go rather than vanish mid-track.
#[tauri::command]
async fn install_update(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use tauri_plugin_updater::UpdaterExt;
    let update = app
        .updater()
        .map_err(fail)?
        .check()
        .await
        .map_err(fail)?
        .ok_or_else(|| "обновлений нет — уже последняя версия".to_string())?;

    let bytes = update.download(|_, _| {}, || {}).await.map_err(fail)?;

    // A room that will not close cleanly is no reason to stay on the old version.
    if let Some(session) = state.session.lock().await.take() {
        let _ = session.shutdown().await;
    }
    update.install(bytes).map_err(fail)?;
    app.restart();
}

/// Adds local audio files to this device's downloads.
///
/// Opens the system's file picker and imports whatever comes back: the tracks
/// then behave like anything else downloaded here — they play with no internet,
/// and the room's other devices can pull them over the local network.
///
/// Note that this cannot read what the Yandex Music app itself downloaded: that
/// app stores its offline tracks encrypted.
#[tauri::command]
async fn import_tracks(state: State<'_, AppState>) -> Result<String, String> {
    // Before the dialog: a cache that cannot open is better said up front.
    state.cache().await?;

    // The dialog is modal and blocking, so it does not belong on the async
    // runtime's threads.
    let picked = tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Выберите музыку")
            .add_filter("Аудио", ymsync::import::AUDIO_EXTENSIONS)
            .add_filter("Видео — возьму звук", ymsync::import::VIDEO_EXTENSIONS)
            .pick_files()
    })
    .await
    .map_err(fail)?;

    let Some(files) = picked else {
        // The picker was closed. Nothing to report and nothing went wrong.
        return Ok(String::new());
    };

    import_files(&state, files, false).await
}

/// Files dropped on the window: music goes into the downloads and into «Мне
/// нравится» at once, and a video gives up its sound track. Anything else
/// dropped along with them is skipped and counted.
#[tauri::command]
async fn import_dropped(paths: Vec<PathBuf>, state: State<'_, AppState>) -> Result<String, String> {
    let (files, other): (Vec<PathBuf>, Vec<PathBuf>) = paths.into_iter().partition(|path| {
        path.is_file()
            && path
                .file_name()
                .is_some_and(|name| import::importable(&name.to_string_lossy()))
    });
    if files.is_empty() {
        return Err("это не музыка и не видео — перетащите mp3, flac, m4a, ogg, wav, mp4, mkv или webm".to_string());
    }
    let report = import_files(&state, files, true).await?;
    Ok(if other.is_empty() {
        report
    } else {
        format!("{report} · пропущено не-музыки: {}", other.len())
    })
}

/// Brings files into the downloads and says how it went. With `like`, every one
/// of them is also put into «Мне нравится», which for a file of this device's
/// own needs no account.
async fn import_files(state: &State<'_, AppState>, files: Vec<PathBuf>, like: bool) -> Result<String, String> {
    let cache = state.cache().await?;
    let likes = state.likes().await?;
    let (added_any, report) = tokio::task::spawn_blocking(move || {
        let mut added = 0usize;
        let mut known = 0usize;
        let mut failed: Vec<String> = Vec::new();
        for file in files {
            match import::from_path(&cache, &file) {
                Ok(imported) => {
                    if like {
                        likes.like_local(&imported.track);
                    }
                    if imported.already_there {
                        known += 1;
                    } else {
                        added += 1;
                    }
                }
                Err(err) => failed.push(format!("{err:#}")),
            }
        }
        let mut parts = Vec::new();
        if added > 0 {
            parts.push(format!("добавлено: {added}"));
        }
        if known > 0 {
            parts.push(format!("уже было: {known}"));
        }
        if like && added + known > 0 {
            parts.push("и в «Мне нравится»".to_string());
        }
        if !failed.is_empty() {
            parts.push(format!("не вышло: {} ({})", failed.len(), failed.join("; ")));
        }
        let report = if parts.is_empty() {
            "ничего не выбрано".to_string()
        } else {
            parts.join(" · ")
        };
        (added > 0, report)
    })
    .await
    .map_err(fail)?;

    // The import went straight to the cache. A running engine keeps its own list
    // of what this peer can serve and re-reads it only when told; without this the
    // room would not hear about the new tracks until something else changed the
    // disk. No session is fine: the next one reads the disk when it starts.
    if added_any {
        let _ = send(state, Command::CacheChanged).await;
    }

    Ok(report)
}

/// Gives a downloaded track another title or artist, here and in «Мне
/// нравится». Only this device's lists change: a room that already queued the
/// track keeps the name it was queued under.
#[tauri::command]
async fn edit_track(
    id: String,
    title: String,
    artist: String,
    state: State<'_, AppState>,
) -> Result<TrackRef, String> {
    let cache = state.cache().await?;
    let likes = state.likes().await?;
    let track = tokio::task::spawn_blocking(move || {
        let track = cache.retitle(&id, &title, &artist)?;
        likes.rename(&track);
        anyhow::Ok(track)
    })
    .await
    .map_err(fail)?
    .map_err(fail)?;
    let _ = send(&state, Command::CacheChanged).await;
    Ok(track)
}

/// This device's offline library, newest first.
///
/// Answers with no connection and no internet: the metadata was stored beside the
/// audio precisely so this list can exist without asking Yandex anything.
#[tauri::command]
async fn library(state: State<'_, AppState>) -> Result<Vec<CachedTrack>, String> {
    Ok(state.cache().await?.tracks())
}

/// Keeps these tracks on this device. Queued, one at a time, behind playback.
#[tauri::command]
async fn download(tracks: Vec<TrackRef>, state: State<'_, AppState>) -> Result<(), String> {
    if tracks.is_empty() {
        return Err("нечего скачивать".to_string());
    }
    send(&state, Command::Download { tracks }).await
}

/// This account's «Мне нравится», as last read.
///
/// Off the disk, like the offline library: no connection, no internet, and the
/// hearts on every list are drawn from this.
#[tauri::command]
async fn likes(state: State<'_, AppState>) -> Result<Vec<TrackRef>, String> {
    let likes = state.likes().await?;
    Ok(likes.tracks().as_ref().clone())
}

/// Re-reads «Мне нравится» from Yandex. Returns how many there are.
#[tauri::command]
async fn refresh_likes(state: State<'_, AppState>) -> Result<usize, String> {
    let api = state.api().await?;
    state.likes().await?.refresh(&api).await.map_err(fail)
}

/// Puts a track into «Мне нравится», or takes it out.
///
/// Yandex first, then the stored list — so a refusal leaves the heart where it
/// was rather than lighting it up locally and lying until the next refresh.
/// Likes belong to this account, not to the room: nobody else's app changes.
#[tauri::command]
async fn like(
    track: TrackRef,
    liked: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let api = if ymsync::likes::is_local(&track.track_id) {
        None
    } else {
        Some(state.api().await?)
    };
    state
        .likes()
        .await?
        .set(api.as_deref(), &track, liked)
        .await
        .map_err(fail)
}

#[tauri::command]
async fn cancel_downloads(state: State<'_, AppState>) -> Result<(), String> {
    send(&state, Command::CancelDownloads).await
}

/// Deletes a track from this device.
///
/// Goes through the engine while connected, because deleting also drops the track
/// from the download queue and withdraws it from what the room is offered. With no
/// session there is neither, so the cache is edited directly — otherwise the
/// library panel would be read-only until you connect.
#[tauri::command]
async fn forget(id: String, state: State<'_, AppState>) -> Result<(), String> {
    let connected = state.session.lock().await.is_some();
    if connected {
        return send(&state, Command::Forget { track_id: id }).await;
    }

    let cache = state.cache().await?;
    tokio::task::spawn_blocking(move || cache.remove(&id))
        .await
        .map_err(fail)?
        .map_err(fail)
}

async fn send(state: &State<'_, AppState>, command: Command) -> Result<(), String> {
    match state.session.lock().await.as_ref() {
        Some(session) => {
            session.handle().send(command);
            Ok(())
        }
        None => Err("нет подключения к релею".to_string()),
    }
}

/// Errors cross the IPC boundary as text, so keep the whole `anyhow` chain.
fn fail<E: std::fmt::Display>(err: E) -> String {
    format!("{err:#}")
}

/// The keyboard's media keys — play/pause, next, previous — anywhere in the
/// system, not only while this window has the focus. The volume keys are left
/// to Windows: they are the system's volume, and taking them would be rude.
fn media_keys() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    use tauri_plugin_global_shortcut::{Code, ShortcutState};
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let command = match shortcut.key {
                Code::MediaPlayPause => Command::TogglePause,
                Code::MediaTrackNext => Command::Next,
                Code::MediaTrackPrevious => Command::Prev,
                _ => return,
            };
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AppState>();
                if let Some(session) = state.session.lock().await.as_ref() {
                    session.handle().send(command);
                }
            });
        })
        .build()
}

// A launch may arrive before the webview has installed its listener. The
// event only wakes it up; the actual credential is taken exactly once.
struct PendingInvite(std::sync::Mutex<Option<String>>);

#[tauri::command]
fn take_invite(pending: State<'_, PendingInvite>) -> Option<String> {
    pending.0.lock().expect("invitation mutex").take()
}

#[tauri::command]
fn parse_invite(link: String) -> Result<ymsync::invite::Invitation, String> {
    ymsync::invite::parse(&link).map_err(String::from)
}

#[tauri::command]
fn create_invite(link: String, state: State<'_, AppState>) -> Result<String, String> {
    let cfg = state.config();
    ymsync::invite::create(&link, &cfg.room, &cfg.room_token).map_err(String::from)
}

fn launch_invite(args: impl IntoIterator<Item = String>) -> Option<String> {
    args.into_iter().skip(1).find(|arg| arg.starts_with("ymsync://"))
}

fn main() {
    tracing_subscriber::fmt()
        .with_target(false)
        .without_time()
        .init();

    let (config, config_path) = match Config::load(None) {
        Ok(pair) => pair,
        Err(err) => {
            // A broken config must not stop the window from opening: the page
            // shows the problem and where to fix it.
            tracing::error!("{err:#}");
            (
                Config::default(),
                Config::default_path().unwrap_or_default(),
            )
        }
    };

    ymsync::player::set_output_device(&config.output_device);

    tauri::Builder::default()
        .manage(PendingInvite(std::sync::Mutex::new(launch_invite(std::env::args()))))
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if let Some(link) = launch_invite(args) {
                let pending = app.state::<PendingInvite>();
                *pending.0.lock().expect("invitation mutex") = Some(link);
                let _ = app.emit_to("main", "invitation", ());
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(media_keys())
        .setup(move |app| {
            app.manage(AppState {
                config: std::sync::Mutex::new(config),
                config_path,
                api: Mutex::new(None),
                cache: Mutex::new(None),
                likes: Mutex::new(None),
                playlists: Mutex::new(None),
                session: SessionSlot::default(),
                funnel: FunnelSlot::default(),
                login: Default::default(),
                installing: Default::default(),
            });
            // Another player may own a media key. Register individually after
            // plugin setup so that a conflict cannot block an invitation.
            use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut};
            for key in [Code::MediaPlayPause, Code::MediaTrackNext, Code::MediaTrackPrevious] {
                if let Err(err) = app.global_shortcut().register(Shortcut::new(None, key)) {
                    tracing::warn!("медиаклавиша {key:?} недоступна: {err}");
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            settings,
            take_invite,
            parse_invite,
            create_invite,
            connect,
            save_token,
            disconnect,
            snapshot,
            search,
            search_albums,
            album_tracks,
            suggest,
            play_source,
            queue_tracks,
            control,
            library,
            likes,
            refresh_likes,
            like,
            download,
            cancel_downloads,
            forget,
            find_rooms,
            import_tracks,
            check_update,
            install_update,
            save_settings,
            play_next,
            my_playlists,
            playlist_tracks,
            lyrics,
            yandex_login,
            add_to_playlist,
            create_playlist,
            delete_playlist,
            remove_from_playlist,
            artist_page,
            set_equalizer,
            audio_outputs,
            set_audio_output,
            set_volume,
            set_show_drift,
            set_cloud_url,
            cloud_deploy,
            import_dropped,
            pin_playlist,
            set_internet,
            internet_state,
            open_external,
            tailscale_account,
            tailscale_login,
            tailscale_login_cancel,
            tailscale_install,
            edit_track,
            history,
            clear_history,
            similar,
            move_track
        ])
        .run(tauri::generate_context!())
        .expect("не удалось запустить окно");
}
