"use strict";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const el = (id) => document.getElementById(id);
const ui = {
  setup: el("setup"),
  tokenLine: el("token-line"),
  token: el("token"),
  saveToken: el("save-token"),
  roomLink: el("room-link"),
  roomLinkText: el("room-link-text"),
  roomLinkCopy: el("room-link-copy"),
  cloudUrl: el("cloud-url"),
  cloudCreate: el("cloud-create"),
  ownServer: el("own-server"),
  cfToken: el("cf-token"),
  cfDeploy: el("cf-deploy"),
  cfProgress: el("cf-progress"),
  pwDialog: el("pw-dialog"),
  pwTitle: el("pw-title"),
  pwInput: el("pw-input"),
  pwHint: el("pw-hint"),
  pwError: el("pw-error"),
  pwOk: el("pw-ok"),
  pwCancel: el("pw-cancel"),
  pwForm: el("pw-form"),
  relay: el("relay"),
  advertise: el("advertise"),
  connect: el("connect"),
  host: el("host"),
  disconnect: el("disconnect"),
  status: el("status"),
  hosting: el("hosting"),
  findRooms: el("find-rooms"),
  rooms: el("rooms"),
  wave: el("wave"),
  wavePlay: el("wave-play"),
  likesTile: el("likes-tile"),
  likesTileMeta: el("likes-tile-meta"),
  offlineTile: el("offline-tile"),
  offlineTileMeta: el("offline-tile-meta"),
  query: el("query"),
  clearQuery: el("clear-query"),
  suggest: el("suggest"),
  find: el("find"),
  results: el("results"),
  queue: el("queue"),
  main: document.querySelector(".main"),
  queueCount: el("queue-count"),
  navQueue: el("nav-queue"),
  dlTrack: el("dl-track"),
  dlQueue: el("dl-queue"),
  dlCancel: el("dl-cancel"),
  library: el("library"),
  libCount: el("lib-count"),
  libHint: el("lib-hint"),
  libPlay: el("lib-play"),
  libQueue: el("lib-queue"),
  libRefresh: el("lib-refresh"),
  libImport: el("lib-import"),
  libDownload: el("lib-download"),
  libArt: el("lib-art"),
  libTitle: el("lib-title"),
  tabs: el("tabs"),
  nav: el("nav"),
  albumsBlock: el("albums-block"),
  albums: el("albums"),
  albumBack: el("album-back"),
  albumCover: el("album-cover"),
  albumTitle: el("album-title"),
  albumMeta: el("album-meta"),
  albumPlay: el("album-play"),
  albumQueue: el("album-queue"),
  albumTracks: el("album-tracks"),
  update: el("update"),
  updateTitle: el("update-title"),
  updateMeta: el("update-meta"),
  sideRoom: el("side-room"),
  sideDot: el("side-dot"),
  sideRoomName: el("side-room-name"),
  sideRoomMeta: el("side-room-meta"),
  heart: el("heart"),
  cover: el("cover"),
  title: el("title"),
  artist: el("artist"),
  subtitle: el("subtitle"),
  nowCover: el("now-cover"),
  nowBackdrop: el("now-backdrop"),
  nowTitle: el("now-title"),
  nowArtist: el("now-artist"),
  prev: el("prev"),
  toggle: el("toggle"),
  next: el("next"),
  seek: el("seek"),
  position: el("position"),
  duration: el("duration"),
  volume: el("volume"),
  volumeLevel: el("volume-level"),
  drift: el("drift"),
  toast: el("toast"),
  albumEyebrow: el("album-eyebrow"),
  albumNext: el("album-next"),
  playlists: el("playlists"),
  shuffle: el("shuffle"),
  repeat: el("repeat"),
  lyricsBtn: el("lyrics-btn"),
  lyrics: el("lyrics"),
  lyricsTitle: el("lyrics-title"),
  lyricsArtist: el("lyrics-artist"),
  lyricsCover: el("lyrics-cover"),
  lyricsWriters: el("lyrics-writers"),
  listenersCard: el("listeners-card"),
  listeners: el("listeners"),
  rename: el("rename"),
  login: el("login"),
  setName: el("set-name"),
  setNameHint: el("set-name-hint"),
  setAccount: el("set-account"),
  setLogin: el("set-login"),
  setToken: el("set-token"),
  setSaveToken: el("set-save-token"),
  setLimit: el("set-limit"),
  setAuto: el("set-auto"),
  setOutput: el("set-output"),
  internet: el("internet"),
  internetText: el("internet-text"),
  internetAction: el("internet-action"),
  internetOn: el("internet-on"),
  tsAccount: el("ts-account"),
  tsText: el("ts-text"),
  tsAction: el("ts-action"),
  tsCancel: el("ts-cancel"),
  tiles: el("tiles"),
  albumPin: el("album-pin"),
  dropOverlay: el("drop-overlay"),
  editDialog: el("edit-dialog"),
  editTitle: el("edit-title"),
  editArtist: el("edit-artist"),
  editCancel: el("edit-cancel"),
  setDrift: el("set-drift"),
  setDir: el("set-dir"),
  setSave: el("set-save"),
  setPath: el("set-path"),
  albumDelete: el("album-delete"),
  ownBadge: el("own-badge"),
  addPl: el("add-pl"),
  plMenu: el("pl-menu"),
  plList: el("pl-list"),
  plNewName: el("pl-new-name"),
  plNew: el("pl-new"),
  artistBack: el("artist-back"),
  artistPhoto: el("artist-photo"),
  artistName: el("artist-name"),
  artistMeta: el("artist-meta"),
  artistPlay: el("artist-play"),
  artistNext: el("artist-next"),
  artistQueue: el("artist-queue"),
  artistTracks: el("artist-tracks"),
  artistCount: el("artist-count"),
  albumRadio: el("album-radio"),
  libClear: el("lib-clear"),
  artistAlbumsBlock: el("artist-albums-block"),
  artistAlbums: el("artist-albums"),
  similarBtn: el("similar-btn"),
  eq: el("eq"),
  eqPresets: el("eq-presets"),
};

/// The equaliser's bands, as the sliders label them.
const EQ_BANDS = ["60 Гц", "230 Гц", "910 Гц", "3,6 кГц", "14 кГц"];
const EQ_PRESETS = {
  flat: [0, 0, 0, 0, 0],
  bass: [6, 4, 0, -1, -1],
  vocal: [-2, 0, 3, 3, 0],
  treble: [-1, -1, 0, 3, 5],
};

/// The owner a playlist on this device reports; see `playlists.rs`.
const LOCAL_OWNER = "local";

/// One of the listener's own imported files, not a Yandex track — `import`
/// names them so.
function isOwn(track) {
  return Boolean(track?.track_id?.startsWith("local_"));
}

/// «1 873 455», the way a Russian reader groups digits.
function fmtCount(value) {
  return Number(value).toLocaleString("ru-RU");
}

/// How much has to be typed before the search runs by itself. Below this, only
/// Enter searches: two letters match half the catalogue and every keystroke would
/// be a wasted request.
const LIVE_SEARCH_FROM = 3;

/// How long to wait after the last keystroke before asking. Long enough that
/// typing a word is one request rather than six, short enough not to feel slow.
const TYPING_PAUSE_MS = 180;

/// Sources that are whole collections of their own: nothing to type in.
const SELF_CONTAINED = new Set(["wave", "likes"]);

/// Where the album view puts a download whose album name has not been fetched.
const UNNAMED_ALBUM = "без названия альбома";

/// How the collection page heads each of its three views.
const TAB_HEADS = {
  all: { title: "Скачанное", art: "", icon: "i-download" },
  likes: { title: "Мне нравится", art: "likes", icon: "i-heart" },
  albums: { title: "По альбомам", art: "albums", icon: "i-library" },
  playlists: { title: "Плейлисты", art: "albums", icon: "i-queue" },
  history: { title: "История", art: "", icon: "i-history" },
};

/// The order the repeat button steps through, and how it says each.
const REPEAT_NEXT = { off: 1, all: 2, one: 0 };
const REPEAT_TITLES = {
  off: "повтор выключен — для всей комнаты",
  all: "повтор очереди — для всей комнаты",
  one: "повтор трека — для всей комнаты",
};

let connected = false;
let latest = null;
let results = [];
/// Albums the last search found, shown as cards above the tracks.
let albumResults = [];
/// The album page: what is open, its tracks once they arrive, and which request
/// they belong to, so a slow answer for an album left behind is not drawn.
let albumTracks = [];
let albumToken = 0;
/// The dropdown's best guess, kept so pressing it can open an album.
let suggestBest = null;
let queueKey = "";
let dragging = false;
let toastTimer = null;
let volumeTimer = null;
let volumeSaveTimer = null;
/// The sound card saved in the settings; empty follows Windows.
let outputDevice = "";
/// Playlists pinned to the home screen, as config.toml keeps them.
let pinned = [];
/// The drift badge in the player bar; off unless asked for in the settings.
let showDrift = false;
let typingTimer = null;
/// The room being raised right now, if any; see [`withRoom`].
let raising = null;
/// Answers that arrive out of order must not overwrite a newer query's: each
/// request carries the number of the keystroke it belongs to.
let searchToken = 0;
let suggestToken = 0;
/// Which line of the dropdown the arrow keys are on; -1 is the field itself.
let suggestIndex = -1;
/// This device's downloads, and where they live. Known before connecting.
let library = [];
let libraryRevision = -1;
let cacheDir = "";
let cacheLimit = 0;
let autoCache = false;
/// This account's «Мне нравится», read off the disk — so it is on screen, and its
/// hearts are drawn, with no internet.
let likes = [];
let likedIds = new Set();
let likesRevision = -1;
/// Which view of the library is on screen: all / likes / albums.
let tab = "all";
/// Ids that cost no internet: on this disk, or on somebody else's in the room.
let cachedIds = new Set();
let lanIds = new Set();
/// What the room was called when we joined it, for the sidebar.
let roomName = "";
/// The room this machine hosts, and the last password used; both from the
/// settings, neither on screen any more: a link names the room, and the
/// password is asked for in a window.
let savedRoom = "home";
let savedPassword = "";
/// The link the room was entered by, to hand out.
let currentLink = "";
let internetLink = "";

function renderRoomLinks() {
  const externalRoom = /^(?:https|wss):\/\//i.test(currentLink);
  const showLocal = Boolean(currentLink && !internetLink && !externalRoom);
  ui.roomLink.classList.toggle("hidden", !currentLink || Boolean(internetLink));
  ui.roomLinkText.classList.toggle("hidden", !showLocal);
  ui.roomLinkCopy.classList.toggle("hidden", !showLocal);
  ui.roomLinkText.textContent = showLocal ? "ссылка для друзей: " + currentLink : "";
}

/// A link to a room at a relay's or a cloud server's address.
function linkTo(base, room) {
  return `${base.trim().replace(/\/+$/, "")}/r/${encodeURIComponent(room)}`;
}

/// The room a link names, if it names one.
function roomInLink(link) {
  const match = /\/r\/([^/?#]+)/.exec(link);
  if (!match) return "";
  try {
    return decodeURIComponent(match[1]);
  } catch {
    return match[1];
  }
}

/// Asks for a room's password in a window. Resolves to the password, or null
/// when the window is closed without one.
function askPassword({ title, hint = "", value = "", error = "", button = "Войти" }) {
  ui.pwTitle.textContent = title;
  ui.pwHint.textContent = hint;
  ui.pwError.textContent = error;
  ui.pwError.classList.toggle("hidden", !error);
  ui.pwOk.textContent = button;
  ui.pwInput.value = value;
  ui.pwDialog.showModal();
  ui.pwInput.select();
  return new Promise((resolve) => {
    const done = (answer) => {
      ui.pwForm.removeEventListener("submit", onSubmit);
      ui.pwCancel.removeEventListener("click", onCancel);
      ui.pwDialog.removeEventListener("cancel", onCancel);
      ui.pwDialog.close();
      resolve(answer);
    };
    const onSubmit = (event) => {
      event.preventDefault();
      const password = ui.pwInput.value.trim();
      if (password) done(password);
    };
    const onCancel = (event) => {
      event?.preventDefault?.();
      done(null);
    };
    ui.pwForm.addEventListener("submit", onSubmit);
    ui.pwCancel.addEventListener("click", onCancel);
    ui.pwDialog.addEventListener("cancel", onCancel);
  });
}

/// Whether a refusal was about the password, so it is worth asking again.
function wrongPassword(error) {
  return /неверный пароль|unauthorized|bad room token/i.test(String(error));
}
/// The cover last drawn in the player, so a snapshot four times a second does not
/// reload the same picture.
let coverKey = null;
/// The account's playlists, fetched the first time their tab is opened.
let playlists = null;
/// The page the album/playlist view goes back to.
let albumReturn = "home";
/// The playlist on the album page, when it is one; `null` for an album.
let openPlaylistCard = null;
/// The artist page: its tracks, which request they answer, and where back goes.
let artistTracks = [];
let artistToken = 0;
let beforeArtist = "home";
/// What this device has played, newest first, and the revision it was read at.
let played = [];
let historyRevision = -1;
/// The track whose «Похожие» page is open, for the radio button there.
let similarTo = null;
/// The queue row being moved with the mouse, while it is.
let queueDrag = null;
let eqTimer = null;
/// The words on the lyrics page: whose they are, and the timed lines if any.
let lyricsFor = null;
let lyricsLines = [];
let lyricsToken = 0;
/// The line lit up last, so a snapshot four times a second does not restyle all.
let lyricsLit = -1;
/// The page that was open before the lyrics, for the button to go back to.
let beforeLyrics = "home";

function fmt(ms) {
  const total = Math.max(0, Math.floor((ms || 0) / 1000));
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

/** Binary units, to match what the file manager beside this window says. */
function fmtSize(bytes) {
  const mib = (bytes || 0) / (1024 * 1024);
  return mib >= 1024 ? `${(mib / 1024).toFixed(1)} ГиБ` : `${mib.toFixed(1)} МиБ`;
}

/** «1 трек», «3 трека», «25 треков». */
function tracksWord(count) {
  const tens = count % 100;
  const ones = count % 10;
  if (tens >= 11 && tens <= 14) return `${count} треков`;
  if (ones === 1) return `${count} трек`;
  if (ones >= 2 && ones <= 4) return `${count} трека`;
  return `${count} треков`;
}

function toast(message) {
  console.error(message);
  ui.toast.textContent = message;
  ui.toast.classList.remove("hidden");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => ui.toast.classList.add("hidden"), 20000);
}

/** Invokes a command, surfacing failures as a toast instead of throwing. */
async function call(command, args) {
  try {
    return await invoke(command, args);
  } catch (err) {
    toast(String(err));
    return null;
  }
}

/// For commands that answer with nothing: `null` is their success, so it cannot
/// double as the failure `call` reports with.
async function attempt(command, args) {
  try {
    await invoke(command, args);
    return true;
  } catch (err) {
    toast(String(err));
    return false;
  }
}

// ---------- drawing helpers ----------

const SVG = "http://www.w3.org/2000/svg";

/** One icon from the sprite in index.html. */
function icon(name) {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("class", "i");
  const use = document.createElementNS(SVG, "use");
  use.setAttribute("href", `#${name}`);
  svg.append(use);
  return svg;
}

/** Swaps the icon inside a button that holds one. */
function setIcon(node, name) {
  const use = node.querySelector("use");
  if (use && use.getAttribute("href") !== `#${name}`) use.setAttribute("href", `#${name}`);
}

/// Yandex's image CDN: the only place a cover is fetched from.
const COVER_HOST = "avatars.yandex.net";

/// Yandex hands out a template, `avatars.yandex.net/…/%%`, and each screen asks
/// for the size it draws. Tracks downloaded before covers were stored have none,
/// and neither does anything with no internet — those get the placeholder.
///
/// Anything not on Yandex's CDN is refused here as well as by the CSP: the
/// template arrives inside tracks that any peer in the room can hand over, and
/// the phone has no CSP to fall back on, so both clients hold the same line.
function coverUrl(track, size) {
  const uri = track?.cover_uri?.trim();
  if (!uri) return null;
  const path = uri.replace(/^(https?:)?\/\//i, "");
  if (!path.startsWith(`${COVER_HOST}/`)) return null;
  return `https://${path.replace("%%", `${size}x${size}`)}`;
}

/// Fills a cover box: the picture when there is one, a note glyph otherwise —
/// and the glyph again if the picture fails, which it will with no internet.
function fillCover(box, track, size) {
  const url = coverUrl(track, size);
  const glyph = icon("i-note");
  box.replaceChildren(glyph);
  if (!url) return;
  const img = new Image();
  img.alt = "";
  img.loading = "lazy";
  img.decoding = "async";
  img.src = url;
  img.addEventListener("error", () => img.remove());
  box.append(img);
}

/** Keeps a slider's filled part in step with its value. */
function paintRange(input) {
  const span = Number(input.max) - Number(input.min) || 1;
  input.style.setProperty("--fill", `${((input.value - input.min) / span) * 100}%`);
}

/// A password for a room nobody asked to name.
///
/// The relay refuses a room without one, and stopping to ask for a password when
/// somebody pressed «Моя волна» would be silly — so one is made up and written to
/// the settings, where the room page shows it to whoever wants to join.
function newPassword() {
  const alphabet = "abcdefghijkmnpqrstuvwxyz23456789";
  const bytes = crypto.getRandomValues(new Uint8Array(12));
  return [...bytes].map((byte) => alphabet[byte % alphabet.length]).join("");
}

/// Runs an action in a room, holding one on this PC if there is none.
///
/// Playing something is the point of the app, so it is not gated behind setting
/// a room up first: the room is what the app needs, not what the listener asked
/// for, and it can be made without asking anything.
async function withRoom(action) {
  if (connected) return action();

  // One raise at a time, shared by everybody who asked while it was under way.
  // The search fires by itself after a pause in typing, so a second request
  // landing mid-connect is the normal case, not a corner: it waits for the same
  // room rather than starting another and being told «уже подключено».
  if (!raising) raising = raiseRoom().finally(() => (raising = null));
  if (!(await raising)) return;
  return action();
}

/// The room-raising half of [`withRoom`]. Answers whether there is a room now.
async function raiseRoom() {
  if (!savedPassword) savedPassword = newPassword();

  const snapshot = await call("connect", {
    host: true,
    internet: ui.internetOn.checked,
    advertise: ui.advertise.value,
    relay: ui.relay.value,
    room: savedRoom,
    password: savedPassword,
  });
  if (!snapshot) {
    // Something is wrong with the settings — the room page is where it is fixed.
    showView("room");
    return false;
  }

  roomName = "на этом ПК";
  currentLink = snapshot.hosting ?? "";
  setConnected(true);
  render(snapshot);
  toast("комната поднята на этом ПК");
  return true;
}

/** Puts tracks in the room's queue, raising the room first if need be. */
function queueTracks(tracks, replace = false) {
  if (!tracks.length) return;
  return withRoom(() => call("queue_tracks", { tracks, start: 0, replace }));
}

/// Plays a list from the track that was pressed, as any music player does: the
/// list becomes the queue, so «next» goes on through it and «previous» goes back.
/// Adding to the queue without interrupting is the row's own «в очередь» button.
function playFrom(tracks, index) {
  if (!tracks.length) return;
  return withRoom(() => call("queue_tracks", { tracks, start: index, replace: true }));
}

// ---------- play buttons of lists ----------

/// The round «играть» buttons of an album, an artist and the collection, and the
/// list each one plays. The one that started what is playing now shows a pause
/// and pauses it; pressed again it resumes rather than starting over.
const listPlays = [];
/// The button the room's current queue was started from.
let playingFrom = null;

function bindListPlay(button, tracks, start) {
  listPlays.push({ button, tracks });
  button.addEventListener("click", async () => {
    if (ownsPlayback(button, tracks)) {
      call("control", { action: "toggle" });
      return;
    }
    playingFrom = button;
    await start();
  });
}

function ownsPlayback(button, tracks) {
  const id = latest?.track?.track_id;
  return playingFrom === button && Boolean(id) && tracks().some((track) => track.track_id === id);
}

function paintListPlays(snapshot) {
  for (const { button, tracks } of listPlays) {
    const on = snapshot.playing && ownsPlayback(button, tracks);
    setIcon(button, on ? "i-pause" : "i-play");
    button.title = ownsPlayback(button, tracks) ? (on ? "пауза" : "продолжить") : "играть всё";
  }
  setIcon(ui.wavePlay, snapshot.station && snapshot.playing ? "i-pause" : "i-play");
}

// ---------- search ----------

function hideSuggest() {
  ui.suggest.classList.add("hidden");
  ui.suggest.replaceChildren();
  ui.query.setAttribute("aria-expanded", "false");
  suggestIndex = -1;
}

/// The dropdown Yandex draws while you type: its best guess, then the queries.
function renderSuggest(found) {
  const rows = [];

  suggestBest = found.best ?? null;
  if (found.best) {
    const best = found.best;
    const row = document.createElement("button");
    row.type = "button";
    row.className = "suggest-best";
    row.dataset.query = best.query;

    const art = document.createElement("span");
    art.className = best.kind === "artist" ? "art round" : "art";
    fillCover(art, best, 100);

    const text = document.createElement("span");
    text.className = "meta";
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = best.name;
    const kind = document.createElement("span");
    kind.className = "kind";
    kind.textContent = best.subtitle
      ? `${KINDS[best.kind] ?? best.kind} · ${best.subtitle}`
      : (KINDS[best.kind] ?? best.kind);
    text.append(name, kind);

    row.append(art, text);
    rows.push(row);
    if (found.suggestions.length) rows.push(document.createElement("hr"));
  }

  for (const line of found.suggestions) {
    const row = document.createElement("button");
    row.type = "button";
    row.className = "suggest-line";
    row.dataset.query = line;
    const text = document.createElement("span");
    text.textContent = line;
    row.append(icon("i-search"), text);
    rows.push(row);
  }

  if (!rows.length) {
    hideSuggest();
    return;
  }
  ui.suggest.replaceChildren(...rows);
  ui.suggest.classList.remove("hidden");
  ui.query.setAttribute("aria-expanded", "true");
  suggestIndex = -1;
}

/// What the row under the name says.
const KINDS = { artist: "исполнитель", album: "альбом", track: "трек" };

/** Runs the search itself. `token` guards against a stale answer landing late. */
/// Searching raises a room first, as on the phone: whatever is found is about
/// to be played, and playing needs one. The suggestions do not — they are only
/// words under the field.
async function runSearch(query, token) {
  // Albums alongside the tracks. They need no room — nothing plays until one is
  // opened and pressed — so they are not held up while one is raised.
  call("search_albums", { query, limit: 12 }).then((albums) => {
    if (token !== searchToken || !albums) return;
    albumResults = albums;
    renderAlbumCards();
  });

  const found = await withRoom(() => call("search", { query, limit: 30 }));
  if (token !== searchToken || !found) return;
  results = found;
  renderResults();
  return found;
}

// ---------- albums ----------

/// «Год · N треков», leaving out whatever Yandex did not say.
function albumFacts(album) {
  return [album.artist, album.year, album.track_count ? tracksWord(album.track_count) : null]
    .filter(Boolean)
    .join(" · ");
}

function renderAlbumCards() {
  ui.albumsBlock.classList.toggle("hidden", albumResults.length === 0);
  ui.albums.replaceChildren(
    ...albumResults.map((album) => {
      const card = document.createElement("button");
      card.type = "button";
      card.className = "album-card";
      card.title = `открыть альбом «${album.title}»`;

      const art = document.createElement("span");
      art.className = "art";
      fillCover(art, album, 200);

      const name = document.createElement("span");
      name.className = "album-name";
      name.textContent = album.title;
      const by = document.createElement("span");
      by.className = "album-by";
      by.textContent = [album.artist, album.year].filter(Boolean).join(" · ");

      card.append(art, name, by);
      card.addEventListener("click", () => openAlbum(album));
      return card;
    }),
  );
}

/// Opens an album's page. The head is drawn at once from what the card already
/// knows; the tracks follow from Yandex.
async function openAlbum(album) {
  hideSuggest();
  const from = document.querySelector(".view:not(.hidden)")?.dataset.view;
  albumReturn = from && from !== "album" ? from : "home";
  openPlaylistCard = null;
  similarTo = null;
  ui.albumDelete.classList.add("hidden");
  ui.albumRadio.classList.add("hidden");
  ui.albumPin.classList.add("hidden");
  ui.albumEyebrow.textContent = "Альбом";
  const mine = ++albumToken;
  albumTracks = [];
  ui.albumTitle.textContent = album.title;
  ui.albumMeta.textContent = albumFacts(album);
  fillCover(ui.albumCover, album, 400);
  setAlbumButtons(false);
  ui.albumTracks.replaceChildren(emptyRow("загружаю треки…"));
  showView("album");

  const tracks = await call("album_tracks", { id: album.id });
  if (mine !== albumToken) return;
  if (!tracks) {
    ui.albumTracks.replaceChildren(emptyRow("не удалось загрузить альбом"));
    return;
  }
  albumTracks = tracks;
  if (!album.track_count) ui.albumMeta.textContent = albumFacts({ ...album, track_count: tracks.length });
  renderAlbumTracks();
}

/// One of the account's playlists, on the same page an album gets.
async function openPlaylist(playlist, from = "library") {
  albumReturn = from;
  openPlaylistCard = playlist;
  similarTo = null;
  ui.albumRadio.classList.add("hidden");
  const local = playlist.owner === LOCAL_OWNER;
  ui.albumDelete.classList.toggle("hidden", !local);
  ui.albumPin.classList.remove("hidden");
  paintPinButton();
  ui.albumEyebrow.textContent = local ? "Плейлист на устройстве" : "Плейлист";
  const mine = ++albumToken;
  albumTracks = [];
  ui.albumTitle.textContent = playlist.title;
  ui.albumMeta.textContent = playlist.track_count ? tracksWord(playlist.track_count) : "";
  fillCover(ui.albumCover, playlist, 400);
  setAlbumButtons(false);
  ui.albumTracks.replaceChildren(emptyRow("загружаю треки…"));
  showView("album");

  const tracks = await call("playlist_tracks", { owner: playlist.owner, kind: playlist.kind });
  if (mine !== albumToken) return;
  if (!tracks) {
    ui.albumTracks.replaceChildren(emptyRow("не удалось загрузить плейлист"));
    return;
  }
  albumTracks = tracks;
  ui.albumMeta.textContent = tracksWord(tracks.length);
  renderAlbumTracks();
  // A pinned tile shows the count it had when pinned; this keeps it honest.
  const tile = pinned.find((one) => samePlaylist(one, playlist));
  if (tile && tile.track_count !== tracks.length) {
    const list = await call("pin_playlist", { playlist: { ...tile, track_count: tracks.length }, pinned: true });
    if (list) {
      pinned = list;
      renderPinned();
    }
  }
}

function samePlaylist(a, b) {
  return Boolean(a && b) && a.owner === b.owner && a.kind === b.kind;
}

function paintPinButton() {
  const on = pinned.some((one) => samePlaylist(one, openPlaylistCard));
  setIcon(ui.albumPin, "i-pin");
  ui.albumPin.querySelector("span").textContent = on ? "Открепить" : "Закрепить";
  ui.albumPin.classList.toggle("on", on);
  ui.albumPin.title = on ? "убрать плитку с главного экрана" : "плитка этого плейлиста на главном экране";
}

ui.albumPin.addEventListener("click", async () => {
  const card = openPlaylistCard;
  if (!card) return;
  const on = !pinned.some((one) => samePlaylist(one, card));
  const playlist = {
    owner: card.owner,
    kind: String(card.kind),
    title: card.title,
    track_count: albumTracks.length || card.track_count || 0,
    cover_uri: card.cover_uri ?? null,
  };
  const list = await call("pin_playlist", { playlist, pinned: on });
  if (!list) return;
  pinned = list;
  paintPinButton();
  renderPinned();
  toast(on ? `«${card.title}» на главном экране` : `«${card.title}» откреплён`);
});

/// Pinned playlists as tiles on the home screen, after «Мне нравится» and
/// «Скачанное».
function renderPinned() {
  for (const old of ui.tiles.querySelectorAll(".tile.pinned")) old.remove();
  for (const playlist of pinned) {
    const tile = document.createElement("button");
    tile.type = "button";
    tile.className = "tile pinned";
    tile.title = `открыть плейлист «${playlist.title}»`;
    const art = document.createElement("span");
    art.className = "tile-art cover";
    fillCover(art, playlist, 200);
    const text = document.createElement("span");
    text.className = "tile-text";
    const title = document.createElement("span");
    title.className = "tile-title";
    const name = document.createElement("span");
    name.className = "tile-name";
    name.textContent = playlist.title;
    const chev = icon("i-chevron");
    chev.classList.add("chev");
    title.append(name, chev);
    const meta = document.createElement("span");
    meta.className = "tile-meta";
    const count = playlist.track_count ? tracksWord(playlist.track_count) : "плейлист";
    meta.textContent = playlist.owner === LOCAL_OWNER ? `на устройстве · ${count}` : count;
    text.append(title, meta);
    tile.append(art, text);
    tile.addEventListener("click", () => openPlaylist(playlist, "home"));
    ui.tiles.append(tile);
  }
}

function setAlbumButtons(enabled) {
  for (const node of [ui.albumPlay, ui.albumQueue, ui.albumNext]) node.disabled = !enabled;
}

function renderAlbumTracks() {
  setAlbumButtons(albumTracks.length > 0);
  if (!albumTracks.length) {
    ui.albumTracks.replaceChildren(emptyRow("здесь нет доступных треков"));
    return;
  }
  const local = openPlaylistCard?.owner === LOCAL_OWNER;
  ui.albumTracks.replaceChildren(
    ...albumTracks.map((track, index) =>
      trackItem(track, index, {
        current: false,
        onClick: () => playFrom(albumTracks, index),
        // A playlist on this device is edited here; the account's are not.
        extra: local ? removeFromPlaylistButton(track) : undefined,
      }),
    ),
  );
}

bindListPlay(ui.albumPlay, () => albumTracks, () => playFrom(albumTracks, 0));
ui.albumQueue.addEventListener("click", async () => {
  ui.albumQueue.disabled = true;
  const done = await withRoom(() =>
    attempt("queue_tracks", { tracks: albumTracks, start: 0, replace: false }),
  );
  ui.albumQueue.disabled = false;
  if (done) toast(`в очереди: «${ui.albumTitle.textContent}»`);
});
ui.albumNext.addEventListener("click", async () => {
  ui.albumNext.disabled = true;
  const done = await withRoom(() => attempt("play_next", { tracks: albumTracks }));
  ui.albumNext.disabled = false;
  if (done) toast(`следующим: «${ui.albumTitle.textContent}»`);
});
ui.albumBack.addEventListener("click", () => showView(albumReturn));

function removeFromPlaylistButton(track) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "drop";
  button.append(icon("i-close"));
  button.title = "убрать из плейлиста";
  button.addEventListener("click", async () => {
    const card = openPlaylistCard;
    if (!card) return;
    if (!(await attempt("remove_from_playlist", { kind: card.kind, trackId: track.track_id }))) return;
    albumTracks = albumTracks.filter((one) => one.track_id !== track.track_id);
    ui.albumMeta.textContent = tracksWord(albumTracks.length);
    playlists = null;
    renderAlbumTracks();
  });
  return button;
}

ui.albumDelete.addEventListener("click", async () => {
  const card = openPlaylistCard;
  if (!card || !confirm(`Удалить плейлист «${card.title}» с этого устройства?`)) return;
  if (!(await attempt("delete_playlist", { kind: card.kind }))) return;
  if (pinned.some((one) => samePlaylist(one, card))) {
    pinned = (await call("pin_playlist", { playlist: { ...card, kind: String(card.kind) }, pinned: false })) ?? pinned;
    renderPinned();
  }
  toast(`плейлист «${card.title}» удалён`);
  playlists = null;
  selectTab("playlists");
  showView("library");
});

/// What pressing a line of the dropdown does: an album opens, anything else is
/// searched for.
function pickSuggestion(row) {
  if (row.classList.contains("suggest-best") && suggestBest?.album) {
    openAlbum(suggestBest.album);
    return;
  }
  searchFor(row.dataset.query);
}

/// Everything that happens on a keystroke: the dropdown, and — once there is
/// enough typed — the search itself.
function onTyping() {
  const query = ui.query.value.trim();
  ui.clearQuery.classList.toggle("hidden", !ui.query.value);
  clearTimeout(typingTimer);

  if (query.length < LIVE_SEARCH_FROM) {
    // Not enough to go on: the dropdown closes and nothing is asked for. Enter
    // still searches for whatever is typed.
    hideSuggest();
    return;
  }

  typingTimer = setTimeout(async () => {
    const mine = ++suggestToken;
    const search = ++searchToken;
    runSearch(query, search);

    const found = await call("suggest", { part: query });
    // Another keystroke has already been sent: that answer is the current one.
    if (mine !== suggestToken || !found) return;
    if (document.activeElement === ui.query) renderSuggest(found);
  }, TYPING_PAUSE_MS);
}

/** Searches for exactly this, from Enter or from a line of the dropdown. */
function searchFor(query) {
  if (!query) return;
  ui.query.value = query;
  ui.clearQuery.classList.remove("hidden");
  clearTimeout(typingTimer);
  hideSuggest();
  runSearch(query, ++searchToken);
}

// ---------- navigation ----------

function showView(name) {
  for (const view of document.querySelectorAll(".view")) {
    view.classList.toggle("hidden", view.dataset.view !== name);
  }
  // An album page is reached from the home page's search, so that is where the
  // menu says you are.
  const section = name === "album" ? albumReturn : name === "artist" ? beforeArtist : name;
  if (name !== "lyrics") ui.lyricsBtn.classList.remove("on");
  for (const item of ui.nav.querySelectorAll(".nav-item")) {
    item.classList.toggle("current", item.dataset.view === section);
  }
  document.querySelector(".main").scrollTop = 0;
  // Headphones come and go: the list is read again each time the page opens.
  if (name === "settings") refreshOutputs();
  // So does Tailscale: installed, started, signed in since the last look.
  if (name === "room") refreshTailscale();
}

ui.nav.addEventListener("click", (event) => {
  const item = event.target.closest(".nav-item");
  if (item) showView(item.dataset.view);
});
ui.sideRoom.addEventListener("click", () => showView("room"));
ui.cover.addEventListener("click", () => showView("queue"));
// A tile is a way into a list, as a playlist card is anywhere else. Playing is
// the round button on the collection page.
ui.likesTile.addEventListener("click", () => {
  selectTab("likes");
  showView("library");
});
ui.offlineTile.addEventListener("click", () => {
  selectTab("all");
  showView("library");
});

// ---------- state ----------

function setConnected(value) {
  connected = value;
  // The way into a room is only interesting when you are not in one: while
  // connected the room page carries the room's state instead.
  ui.setup.classList.toggle("hidden", value);
  ui.disconnect.classList.toggle("hidden", !value);

  // Protocol 3 has no roles: everyone in the room may drive it.
  // Only what needs something already playing is turned off. Everything that
  // starts music stays live: pressing it raises a room on this PC first.
  for (const node of [ui.prev, ui.toggle, ui.next, ui.seek, ui.dlTrack, ui.dlQueue, ui.shuffle, ui.repeat]) {
    node.disabled = !value;
  }
  ui.listenersCard.classList.toggle("hidden", !value);
  updateLibraryButtons();

  if (!value) {
    latest = null;
    queueKey = "";
    coverKey = null;
    libraryRevision = -1;
    likesRevision = -1;
    cachedIds = new Set();
    lanIds = new Set();
    ui.connect.textContent = "Подключиться";
    ui.host.textContent = "Хостить";
    ui.connect.disabled = false;
    ui.host.disabled = false;
    ui.status.className = "status";
    ui.status.textContent = "не подключено";
    ui.sideDot.className = "dot";
    ui.sideRoomName.textContent = "не подключено";
    ui.sideRoomMeta.textContent = "нажмите, чтобы войти в комнату";
    ui.drift.classList.add("hidden");
    ui.wave.classList.add("hidden");
    ui.hosting.classList.add("hidden");
    ui.roomLink.classList.add("hidden");
    currentLink = "";
    ui.dlCancel.classList.add("hidden");
    ui.queue.replaceChildren(emptyRow("Очередь пуста — поставьте что-нибудь с главной"));
    ui.queueCount.textContent = "";
    ui.navQueue.textContent = "";
    ui.title.textContent = "—";
    ui.artist.textContent = "";
    ui.subtitle.textContent = "";
    ui.nowTitle.textContent = "Тишина";
    ui.nowArtist.textContent = "поставьте что-нибудь в очередь";
    ui.nowBackdrop.style.backgroundImage = "";
    fillCover(ui.cover, null, 100);
    fillCover(ui.nowCover, null, 400);
    document.body.classList.remove("playing");
    setIcon(ui.toggle, "i-play");
    renderModes(null);
    ui.listeners.replaceChildren();
    ui.seek.value = 0;
    paintRange(ui.seek);
    ui.position.textContent = "0:00";
    ui.duration.textContent = "0:00";
    updateHeart();
  }
}

/// Playing the library means queueing it into the room, so it needs both the
/// tracks and a connection.
function updateLibraryButtons() {
  const usable = visibleTracks().length > 0;
  ui.libPlay.disabled = !usable;
  ui.libQueue.disabled = !usable;
  // «Мне нравится» is the one view here that is not already on this disk.
  const missing = tab === "likes" ? likes.filter((track) => !cachedIds.has(track.track_id)).length : 0;
  ui.libDownload.classList.toggle("hidden", tab !== "likes");
  ui.libDownload.disabled = missing === 0;
  ui.libDownload.title = missing
    ? `скачать на этот компьютер: ${tracksWord(missing)}`
    : "всё из «Мне нравится» уже скачано";
  ui.libRefresh.title =
    tab === "likes"
      ? "перечитать «Мне нравится» с Яндекса"
      : "перечитать папку с треками";
}

/// The heart beside the title in the player. The engine says whether the track
/// playing right now is liked, so this agrees with the phone's notification.
function updateHeart() {
  const track = latest?.track;
  const liked = latest?.track_liked ?? false;
  ui.heart.className = liked ? "heart on" : "heart";
  setIcon(ui.heart, liked ? "i-heart" : "i-heart-outline");
  ui.heart.title = liked ? "убрать из «Мне нравится»" : "в «Мне нравится»";
  ui.heart.disabled = !track;
  ui.addPl.disabled = !track;
}

function renderQueueAndResults() {
  if (latest) renderQueue(latest);
  renderResults();
}

/// Where a track would come from, when that costs no internet.
function origin(trackId) {
  if (cachedIds.has(trackId)) {
    return { icon: "i-disk", cls: "mark disk", title: "есть на этом устройстве" };
  }
  if (lanIds.has(trackId)) {
    return { icon: "i-lan", cls: "mark lan", title: "есть у кого-то в комнате" };
  }
  return null;
}

function emptyRow(text) {
  const item = document.createElement("li");
  item.className = "empty";
  item.textContent = text;
  return item;
}

/// The playing row's equaliser.
function equaliser() {
  const eq = document.createElement("span");
  eq.className = "eq";
  eq.append(document.createElement("span"), document.createElement("span"), document.createElement("span"));
  return eq;
}

/// Rows are real buttons: keyboard-reachable, and assistive tech (and UI
/// automation) can activate them, which a bare `li` with a click handler cannot.
///
/// Every row carries a heart, because the track you want to keep is as likely to
/// be one you are queueing as the one already playing. It sits outside the row's
/// own button: a button inside a button is not valid, and not clickable either.
function trackItem(track, index, { current, onClick, trailing, extra, queueable = true, showAdder = false }) {
  const item = document.createElement("li");
  if (current) item.className = "current";

  const entry = document.createElement("button");
  entry.type = "button";
  entry.className = "entry";

  const number = document.createElement("span");
  number.className = "num";
  number.textContent = String(index + 1);

  const art = document.createElement("span");
  art.className = "art";
  fillCover(art, track, 100);
  const overlay = document.createElement("span");
  overlay.className = "overlay";
  overlay.append(current ? equaliser() : icon("i-play"));
  art.append(overlay);

  const meta = document.createElement("span");
  meta.className = "meta";
  const name = document.createElement("span");
  name.className = "name";
  name.textContent = track.title;
  const by = document.createElement("span");
  by.className = "by";
  if (isOwn(track)) {
    const badge = document.createElement("span");
    badge.className = "own-badge";
    badge.title = "свой файл — не из Яндекс Музыки";
    badge.append(icon("i-file"));
    by.append(badge);
  }
  by.append(track.artist);
  // In the room's queue, who put it there.
  if (showAdder && track.added_by) {
    const adder = document.createElement("span");
    adder.className = "adder";
    adder.textContent = ` · поставил(а) ${track.added_by}`;
    by.append(adder);
  }
  meta.append(name, by);

  const flag = origin(track.track_id);
  const mark = document.createElement("span");
  mark.className = flag ? flag.cls : "mark";
  if (flag) {
    mark.append(icon(flag.icon));
    mark.title = flag.title;
  }

  const time = document.createElement("span");
  time.className = "time";
  time.textContent = trailing ?? fmt(track.duration_ms);

  entry.append(number, art, meta, mark, time);
  entry.addEventListener("click", onClick);
  item.append(entry);
  // Pressing the row plays it; this adds it to the end without interrupting.
  // Not on the queue's own rows, where every track is already queued.
  if (queueable) item.append(playNextButton(track), queueButton(track));
  // A like is Yandex's; an own file keeps the column, without the button.
  item.append(heartButton(track));
  if (extra) item.append(extra);
  return item;
}

/// «В очередь»: shown on hover, like the heart beside it.
function queueButton(track) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "enqueue";
  button.append(icon("i-add"));
  button.title = "добавить в очередь";
  button.addEventListener("click", async () => {
    button.disabled = true;
    // `attempt`, not `call`: the command answers with nothing, so only a
    // true/false tells success from a refusal.
    const done = await withRoom(() =>
      attempt("queue_tracks", { tracks: [track], start: 0, replace: false }),
    );
    button.disabled = false;
    if (done) toast(`в очереди: ${track.artist} — ${track.title}`);
  });
  return button;
}

/// «Играть следующим»: right after the current track, for the whole room.
function playNextButton(track) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "enqueue";
  button.append(icon("i-playnext"));
  button.title = "играть следующим";
  button.addEventListener("click", async () => {
    button.disabled = true;
    const done = await withRoom(() => attempt("play_next", { tracks: [track] }));
    button.disabled = false;
    if (done) toast(`следующим: ${track.artist} — ${track.title}`);
  });
  return button;
}

/// The heart, drawn from the stored «Мне нравится».
///
/// Yandex is asked first and the list is re-read after, so a refusal leaves the
/// heart where it was instead of lighting up and lying until the next refresh.
function heartButton(track) {
  const liked = likedIds.has(track.track_id);
  const button = document.createElement("button");
  button.type = "button";
  button.className = liked ? "heart on" : "heart";
  button.append(icon(liked ? "i-heart" : "i-heart-outline"));
  button.title = liked ? "убрать из «Мне нравится»" : "в «Мне нравится»";
  button.addEventListener("click", async () => {
    button.disabled = true;
    const done = await attempt("like", { track, liked: !liked });
    button.disabled = false;
    if (done) await refreshLikes();
  });
  return button;
}

function renderQueue(snapshot) {
  // Not under a row being dragged; drawn once it is let go.
  if (queueDrag?.active) {
    queueKey = null;
    return;
  }
  const count = snapshot.queue.length;
  ui.queueCount.textContent = count ? `· ${tracksWord(count)}` : "";
  ui.navQueue.textContent = count ? String(count) : "";
  if (!count) {
    ui.queue.replaceChildren(emptyRow("Очередь пуста — поставьте что-нибудь с главной"));
    return;
  }
  ui.queue.replaceChildren(
    ...snapshot.queue.map((track, index) => {
      const current = index === snapshot.index;
      const item = trackItem(track, index, {
        current,
        onClick: () => call("control", { action: "index", value: index }),
        queueable: false,
        showAdder: true,
        // The playing track is skipped, not removed.
        extra: current ? undefined : removeFromQueueButton(index),
      });
      makeDraggable(item, index);
      return item;
    }),
  );
  const current = ui.queue.children[snapshot.index];
  if (current) current.scrollIntoView({ block: "nearest" });
}

function removeFromQueueButton(index) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "drop";
  button.append(icon("i-close"));
  button.title = "убрать из очереди";
  button.addEventListener("click", () => call("control", { action: "remove", value: index }));
  return button;
}

/// Reordering the queue with the mouse.
///
/// Pointer events rather than HTML drag and drop: in the Windows webview the
/// window's own file drop swallows the HTML kind, so rows marked `draggable`
/// never moved. Here the row follows the cursor, the others make room, and
/// letting go asks the relay to move the track — the playing one keeps playing
/// wherever it lands.
function makeDraggable(item, index) {
  item.addEventListener("pointerdown", (event) => {
    if (event.button !== 0 || queueDrag) return;
    // The heart and the cross are buttons of their own; the row itself is not.
    const button = event.target.closest("button");
    if (button && !button.classList.contains("entry")) return;
    queueDrag = {
      item,
      from: index,
      to: index,
      pointer: event.pointerId,
      startY: event.clientY,
      clientY: event.clientY,
      startScroll: ui.main.scrollTop,
      active: false,
      rows: [],
      height: 0,
      scrollTimer: null,
    };
  });
}

/// Starts moving once the pointer has gone a few pixels: a plain click on a row
/// still plays it.
function beginQueueDrag(drag) {
  drag.active = true;
  drag.item.setPointerCapture?.(drag.pointer);
  const rows = [...ui.queue.children];
  // Positions are taken once, before anything moves, and corrected for
  // scrolling afterwards: transformed rows would report where they are drawn.
  drag.rows = rows.map((row) => {
    const rect = row.getBoundingClientRect();
    return { row, mid: rect.top + rect.height / 2 };
  });
  const rect = drag.item.getBoundingClientRect();
  const next = rows[drag.from + 1] ?? rows[drag.from - 1];
  drag.height = next ? Math.abs(next.getBoundingClientRect().top - rect.top) : rect.height;
  ui.queue.classList.add("reordering");
  drag.item.classList.add("dragging");
  document.body.classList.add("queue-dragging");
  drag.scrollTimer = setInterval(() => autoScrollQueue(drag), 16);
}

/// Where the dragged row would land, and the rows around it moved to show it.
function layoutQueueDrag(drag) {
  const scrolled = ui.main.scrollTop - drag.startScroll;
  const y = drag.clientY + scrolled;
  drag.item.style.transform = `translateY(${y - drag.startY}px)`;

  let to = 0;
  for (const { row, mid } of drag.rows) {
    if (row !== drag.item && mid < y) to += 1;
  }
  drag.to = to;

  drag.rows.forEach(({ row }, i) => {
    if (row === drag.item) return;
    let shift = 0;
    if (drag.from < to && i > drag.from && i <= to) shift = -drag.height;
    if (drag.from > to && i >= to && i < drag.from) shift = drag.height;
    row.style.transform = shift ? `translateY(${shift}px)` : "";
  });
}

/// Near the top or bottom edge, the list scrolls by itself, faster the closer
/// the cursor is, so a long queue can be crossed in one drag.
function autoScrollQueue(drag) {
  const box = ui.main.getBoundingClientRect();
  const edge = 56;
  let step = 0;
  if (drag.clientY < box.top + edge) step = -Math.ceil((box.top + edge - drag.clientY) / 4);
  else if (drag.clientY > box.bottom - edge) step = Math.ceil((drag.clientY - (box.bottom - edge)) / 4);
  if (!step) return;
  const before = ui.main.scrollTop;
  ui.main.scrollTop += step;
  if (ui.main.scrollTop !== before) layoutQueueDrag(drag);
}

function endQueueDrag(commit) {
  const drag = queueDrag;
  queueDrag = null;
  if (!drag?.active) return;
  clearInterval(drag.scrollTimer);
  drag.item.releasePointerCapture?.(drag.pointer);
  ui.queue.classList.remove("reordering");
  drag.item.classList.remove("dragging");
  document.body.classList.remove("queue-dragging");
  for (const { row } of drag.rows) row.style.transform = "";

  // The click that ends a drag is not a request to play the row.
  const swallow = (event) => {
    event.stopPropagation();
    event.preventDefault();
  };
  window.addEventListener("click", swallow, { capture: true, once: true });
  setTimeout(() => window.removeEventListener("click", swallow, { capture: true }), 0);

  if (commit && drag.to !== drag.from) {
    // Shown at once; the room's answer redraws the list with fresh numbers.
    const rows = [...ui.queue.children].filter((row) => row !== drag.item);
    ui.queue.insertBefore(drag.item, rows[drag.to] ?? null);
    call("move_track", { from: drag.from, to: drag.to });
  }
  // Anything that arrived meanwhile was held back; draw it now.
  queueKey = null;
  if (latest && !(commit && drag.to !== drag.from)) renderQueue(latest);
}

window.addEventListener("pointermove", (event) => {
  const drag = queueDrag;
  if (!drag || event.pointerId !== drag.pointer) return;
  drag.clientY = event.clientY;
  if (!drag.active) {
    if (Math.abs(event.clientY - drag.startY) < 6) return;
    beginQueueDrag(drag);
  }
  event.preventDefault();
  layoutQueueDrag(drag);
});
window.addEventListener("pointerup", (event) => {
  if (queueDrag && event.pointerId === queueDrag.pointer) endQueueDrag(true);
});
window.addEventListener("pointercancel", () => endQueueDrag(false));
window.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && queueDrag?.active) endQueueDrag(false);
});
// Covers are images, and the webview would start dragging them as files.
ui.queue.addEventListener("dragstart", (event) => event.preventDefault());

function renderResults() {
  ui.results.replaceChildren(
    ...results.map((track, index) =>
      trackItem(track, index, {
        current: false,
        onClick: () => playFrom(results, index),
      }),
    ),
  );
}

/// The library page, in whichever of its three views is on screen.
///
/// Two of them are this device's disk — flat, and grouped by album — and one is
/// «Мне нравится» from the account. All three are drawn from lists already in
/// memory, so switching tabs asks nothing of anybody.
function renderLibrary() {
  const head = TAB_HEADS[tab];
  ui.libTitle.textContent = head.title;
  ui.libArt.className = `playlist-art ${head.art}`;
  setIcon(ui.libArt, head.icon);

  const onHistory = tab === "history";
  ui.libClear.classList.toggle("hidden", !onHistory);
  ui.libImport.classList.toggle("hidden", onHistory || tab === "playlists");
  const onPlaylists = tab === "playlists";
  ui.playlists.classList.toggle("hidden", !onPlaylists);
  ui.library.classList.toggle("hidden", onPlaylists);
  for (const node of [ui.libPlay, ui.libQueue]) node.classList.toggle("hidden", onPlaylists);

  if (onPlaylists) {
    renderPlaylists();
  } else if (onHistory) {
    renderHistory();
  } else if (tab === "likes") {
    renderLikes();
  } else if (tab === "albums") {
    renderAlbums();
  } else {
    renderDownloads();
  }
  updateLibraryButtons();
  updateLibraryHint();
  updateTiles();
}

/// The flat list of downloads. Rows carry a delete of their own, because this is
/// the one list where the tracks belong to this device rather than to the room.
function renderDownloads() {
  if (!library.length) {
    ui.library.replaceChildren(emptyRow("Здесь пока пусто — скачивайте треки со страницы очереди"));
    return;
  }
  ui.library.replaceChildren(
    ...library.map((entry, index) =>
      trackItem(entry, index, {
        current: false,
        trailing: fmtSize(entry.bytes),
        onClick: () => playFrom(library, index),
        extra: rowActions(entry),
      }),
    ),
  );
}

/// «Мне нравится» from the account, newest first. Marked rows are the ones that
/// are also on this disk and so cost no internet.
function renderLikes() {
  if (!likes.length) {
    ui.library.replaceChildren(emptyRow("Список пуст или ещё не загружен"));
    return;
  }
  ui.library.replaceChildren(
    ...likes.map((track, index) =>
      trackItem(track, index, {
        current: false,
        onClick: () => playFrom(likes, index),
      }),
    ),
  );
}

/// What this device played, newest first, with when.
function renderHistory() {
  if (!played.length) {
    ui.library.replaceChildren(emptyRow("Здесь появится всё, что играло"));
    return;
  }
  const tracks = played.map((played) => played.track);
  ui.library.replaceChildren(
    ...played.map((played, index) =>
      trackItem(played.track, index, {
        current: false,
        trailing: whenPlayed(played.at_ms),
        onClick: () => playFrom(tracks, index),
      }),
    ),
  );
}

/// «14:05» today, «вчера», or the date.
function whenPlayed(ms) {
  const then = new Date(ms);
  const now = new Date();
  const day = (date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  const days = Math.round((day(now) - day(then)) / 86_400_000);
  if (days === 0) return then.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" });
  if (days === 1) return "вчера";
  return then.toLocaleDateString("ru-RU", { day: "numeric", month: "short" });
}

async function refreshHistory() {
  const found = await call("history");
  if (!found) return;
  played = found;
  if (tab === "history") renderLibrary();
}

ui.libClear.addEventListener("click", async () => {
  if (!confirm("Очистить историю на этом устройстве?")) return;
  if (await attempt("clear_history")) {
    played = [];
    renderLibrary();
  }
});

/// The account's playlists as cards; a card opens the playlist's page. Fetched
/// the first time the tab is opened, since unlike the rest this needs Yandex.
function renderPlaylists() {
  if (playlists === null) {
    ui.playlists.replaceChildren(emptyNote("загружаю плейлисты…"));
    loadPlaylists();
    return;
  }
  if (!playlists.length) {
    ui.playlists.replaceChildren(emptyNote("Плейлистов пока нет — создайте его кнопкой «в плейлист» у играющего трека"));
    return;
  }
  ui.playlists.replaceChildren(
    ...playlists.map((playlist) => {
      const card = document.createElement("button");
      card.type = "button";
      card.className = "album-card";
      card.title = `открыть плейлист «${playlist.title}»`;
      const art = document.createElement("span");
      art.className = "art";
      fillCover(art, playlist, 200);
      const name = document.createElement("span");
      name.className = "album-name";
      name.textContent = playlist.title;
      const by = document.createElement("span");
      by.className = "album-by";
      by.textContent =
        playlist.owner === LOCAL_OWNER
          ? `на устройстве · ${tracksWord(playlist.track_count)}`
          : tracksWord(playlist.track_count);
      card.append(art, name, by);
      card.addEventListener("click", () => openPlaylist(playlist));
      return card;
    }),
  );
}

let loadingPlaylists = false;
async function loadPlaylists() {
  if (loadingPlaylists) return;
  loadingPlaylists = true;
  const found = await call("my_playlists");
  loadingPlaylists = false;
  playlists = found ?? [];
  if (!found) {
    ui.playlists.replaceChildren(emptyNote("не удалось загрузить — нужен интернет и вход в Яндекс; ↻ — повторить"));
    playlists = null;
    return;
  }
  if (tab === "playlists") renderLibrary();
}

function emptyNote(text) {
  const note = document.createElement("p");
  note.className = "hint";
  note.textContent = text;
  return note;
}

/// The downloads grouped by album, with a header per album that queues the whole
/// of it. An album with no name yet is one whose title has not been fetched —
/// that needs an internet connection, and the hint below says so.
function renderAlbums() {
  const nodes = [];
  for (const group of albumGroups()) {
    const header = document.createElement("li");
    header.className = "group";

    const button = document.createElement("button");
    button.type = "button";
    button.className = "group-entry";

    const art = document.createElement("span");
    art.className = "art";
    fillCover(art, group.tracks.find((entry) => entry.cover_uri) ?? null, 100);

    const name = document.createElement("span");
    name.className = "group-name";
    name.textContent = group.name;

    const count = document.createElement("span");
    count.className = "group-count";
    count.textContent = tracksWord(group.tracks.length);

    button.append(art, name, count);
    // The album header plays the album, like an album card anywhere else.
    button.title = "играть альбом";
    button.addEventListener("click", () => playFrom(group.tracks, 0));

    const size = document.createElement("span");
    size.className = "time";
    size.textContent = fmtSize(group.tracks.reduce((sum, entry) => sum + entry.bytes, 0));

    header.append(button, size);
    nodes.push(header);

    group.tracks.forEach((entry, index) => {
      nodes.push(
        trackItem(entry, index, {
          current: false,
          onClick: () => playFrom(group.tracks, index),
          extra: rowActions(entry),
        }),
      );
    });
  }
  ui.library.replaceChildren(...(nodes.length ? nodes : [emptyRow("Здесь пока пусто")]));
}

/// Downloads by album: named albums first in alphabetical order, then everything
/// whose album name is not known yet, in one group at the end.
///
/// One group, not one per album id: without a name they would all be headed
/// «без названия альбома», and fourteen identical headers say less than a single
/// pile does. The name arrives with the next connection and they sort themselves.
function albumGroups() {
  const groups = new Map();
  for (const entry of library) {
    const key = entry.album || UNNAMED_ALBUM;
    if (!groups.has(key)) groups.set(key, { name: key, tracks: [] });
    groups.get(key).tracks.push(entry);
  }
  return [...groups.values()].sort((a, b) => {
    const unnamed = (group) => (group.name === UNNAMED_ALBUM ? 1 : 0);
    return unnamed(a) - unnamed(b) || a.name.localeCompare(b.name, "ru");
  });
}

/// What a row on this disk offers besides playing: a new name, and deletion.
function rowActions(entry) {
  const actions = document.createDocumentFragment();
  actions.append(editButton(entry), dropButton(entry));
  return actions;
}

function editButton(entry) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "enqueue edit";
  button.append(icon("i-edit"));
  button.title = "изменить название и исполнителя";
  button.addEventListener("click", () => openEditor(entry));
  return button;
}

/// The track the open editor is for.
let editing = null;

function openEditor(entry) {
  editing = entry;
  ui.editTitle.value = entry.title ?? "";
  ui.editArtist.value = entry.artist === "неизвестный исполнитель" ? "" : (entry.artist ?? "");
  ui.editDialog.showModal();
  ui.editTitle.select();
}

ui.editCancel.addEventListener("click", () => ui.editDialog.close());
ui.editDialog.addEventListener("submit", async (event) => {
  event.preventDefault();
  if (!editing) return;
  const title = ui.editTitle.value.trim();
  if (!title) {
    ui.editTitle.focus();
    return;
  }
  const saved = await call("edit_track", { id: editing.track_id, title, artist: ui.editArtist.value.trim() });
  if (!saved) return;
  ui.editDialog.close();
  editing = null;
  toast(`теперь: ${saved.artist} — ${saved.title}`);
  await Promise.all([refreshLibrary(), refreshLikes()]);
});

/// Deleting a download. Only for rows that are on this disk: a like is not a file.
function dropButton(entry) {
  const drop = document.createElement("button");
  drop.type = "button";
  drop.className = "drop";
  drop.append(icon("i-close"));
  drop.title = "удалить с этого устройства";
  drop.addEventListener("click", async () => {
    await call("forget", { id: entry.track_id });
    await refreshLibrary();
  });
  return drop;
}

/// What «Играть» and «В очередь» act on: whatever the open tab is showing.
function visibleTracks() {
  if (tab === "playlists") return [];
  if (tab === "history") return played.map((played) => played.track);
  if (tab === "likes") return likes;
  if (tab === "albums") return albumGroups().flatMap((group) => group.tracks);
  return library;
}

function updateLibraryHint() {
  if (tab === "history") {
    ui.libCount.textContent = played.length ? tracksWord(played.length) : "";
    ui.libHint.textContent = "что играло на этом устройстве, последнее сверху";
    return;
  }
  if (tab === "playlists") {
    ui.libCount.textContent = playlists?.length ? `${playlists.length} шт.` : "";
    ui.libHint.textContent = "свои плейлисты аккаунта Яндекса";
    return;
  }
  if (tab === "likes") {
    const marked = likes.filter((track) => cachedIds.has(track.track_id)).length;
    ui.libCount.textContent = likes.length ? `${tracksWord(likes.length)} · ${marked} на этом устройстве` : "";
    ui.libHint.textContent = likes.length
      ? "плейлист с Яндекса — отмеченные значком играют без интернета"
      : "нажмите ↻, когда будет интернет";
    return;
  }

  const total = library.reduce((sum, entry) => sum + entry.bytes, 0);
  const size = cacheLimit ? `${fmtSize(total)} из ${fmtSize(cacheLimit)}` : fmtSize(total);
  ui.libCount.textContent = library.length ? `${tracksWord(library.length)} · ${size}` : "";
  const kept = autoCache ? "сохраняется всё, что играет" : "сохраняется только скачанное";
  if (!library.length) {
    ui.libHint.textContent = `кнопки «Трек» и «Всю очередь» на странице очереди оставляют музыку здесь · ${cacheDir}`;
    return;
  }
  // Missing album names are the one thing this view cannot work around on its
  // own: they are fetched when there is a connection and then live on disk.
  const unnamed = library.filter((entry) => !entry.album).length;
  const albums =
    tab === "albums" && unnamed
      ? ` · у ${unnamed} трек(ов) название альбома ещё не загружено, нужен интернет`
      : "";
  ui.libHint.textContent = `${kept}${albums} · ${cacheDir}`;
}

/// The counts on the home page's two tiles.
function updateTiles() {
  ui.likesTileMeta.textContent = likes.length ? tracksWord(likes.length) : "пока пусто";
  ui.offlineTileMeta.textContent = library.length
    ? `${tracksWord(library.length)} · ${fmtSize(library.reduce((sum, entry) => sum + entry.bytes, 0))}`
    : "пока пусто";
}

function selectTab(name) {
  tab = name;
  for (const node of ui.tabs.querySelectorAll(".tab")) {
    node.classList.toggle("current", node.dataset.tab === name);
  }
  renderLibrary();
}

/** Re-reads what is on disk. Works with no connection and no internet. */
async function refreshLibrary() {
  const tracks = await call("library");
  if (!tracks) return;

  library = tracks;
  cachedIds = new Set(tracks.map((entry) => entry.track_id));
  renderLibrary();
}

/** Re-reads the stored «Мне нравится». No network: this is the list on disk. */
async function refreshLikes() {
  const tracks = await call("likes");
  if (!tracks) return;

  likes = tracks;
  likedIds = new Set(tracks.map((track) => track.track_id));
  // Every list draws hearts from this, so all of them are now stale.
  renderQueueAndResults();
  renderLibrary();
  updateHeart();
}

/// The player bar's left end and the queue page's hero: both show the track.
function renderNow(track) {
  ui.title.textContent = track ? track.title : "—";
  ui.artist.textContent = track ? track.artist : "";
  ui.artist.disabled = !track || isOwn(track);
  ui.ownBadge.classList.toggle("hidden", !isOwn(track));
  ui.nowTitle.textContent = track ? track.title : "Тишина";
  ui.nowArtist.textContent = track ? track.artist : "поставьте что-нибудь в очередь";

  const key = track ? `${track.track_id}|${track.cover_uri ?? ""}` : "";
  if (key === coverKey) return;
  coverKey = key;
  fillCover(ui.cover, track, 100);
  fillCover(ui.nowCover, track, 400);
  const backdrop = coverUrl(track, 200);
  ui.nowBackdrop.style.backgroundImage = backdrop ? `url("${backdrop}")` : "";
}

function render(snapshot) {
  latest = snapshot;
  // Recomputed before anything is drawn: both lists mark their rows with it.
  cachedIds = new Set(snapshot.cached || []);
  lanIds = new Set(snapshot.on_lan || []);

  renderNow(snapshot.track);
  updateHeart();
  renderModes(snapshot);
  renderListeners(snapshot.listeners || []);
  followLyrics(snapshot);

  const place = snapshot.queue.length ? `${snapshot.index + 1} из ${snapshot.queue.length}` : "";
  // Loaded here but held at the start until every device has it too.
  const note = snapshot.loading
    ? "загрузка…"
    : snapshot.waiting
      ? "ждём, пока трек загрузится у всех…"
      : (snapshot.notice || "");
  const fetching = snapshot.downloading
    ? snapshot.download_queue > 0
      ? `скачиваю, ещё ${snapshot.download_queue}`
      : "скачиваю"
    : "";
  ui.subtitle.textContent = [place, note, fetching].filter(Boolean).join(" · ");
  ui.dlCancel.classList.toggle("hidden", snapshot.download_queue === 0);

  document.body.classList.toggle("playing", Boolean(snapshot.playing));
  setIcon(ui.toggle, snapshot.playing ? "i-pause" : "i-play");
  paintListPlays(snapshot);
  ui.position.textContent = snapshot.loading || snapshot.waiting ? "…" : fmt(snapshot.position_ms);
  ui.duration.textContent = fmt(snapshot.duration_ms);
  if (!dragging) {
    ui.seek.value = snapshot.duration_ms
      ? Math.round((snapshot.position_ms / snapshot.duration_ms) * 1000)
      : 0;
    paintRange(ui.seek);
  }

  const rtt = snapshot.rtt_ms === null ? "?" : snapshot.rtt_ms;
  const offset = snapshot.offset_ms === null ? "?" : snapshot.offset_ms;
  const sharing = snapshot.sharing_peers ? ` · раздают ${snapshot.sharing_peers}` : "";
  ui.status.textContent =
    `участников ${snapshot.peers} · rtt ${rtt} мс · смещение ${offset} мс${sharing}`;
  ui.status.className = `status ${snapshot.connected ? "live" : "broken"}`;

  ui.sideDot.className = `dot ${snapshot.connected ? "live" : "broken"}`;
  ui.sideRoomName.textContent = roomName || "комната";
  ui.sideRoomMeta.textContent = snapshot.connected
    ? `участников ${snapshot.peers}${snapshot.hosting ? " · здесь" : ""}`
    : "связь потеряна · переподключаюсь…";

  // The address others must type in, and the reason this app has no `relay` of
  // its own to show while hosting.
  if (snapshot.hosting) {
    ui.hosting.classList.remove("hidden");
    ui.hosting.textContent = "комната на этом ПК";
    currentLink = snapshot.hosting;
  } else {
    ui.hosting.classList.add("hidden");
  }
  renderRoomLinks();

  // The station is a room-wide setting, but only its feeder can refill it, so
  // say which of the two we are looking at.
  if (snapshot.station) {
    ui.wave.classList.remove("hidden");
    ui.wave.textContent = snapshot.feeding ? "Волна играет · выключить" : "Волну ведёт другое устройство";
    ui.wave.disabled = !snapshot.feeding;
  } else {
    ui.wave.classList.add("hidden");
  }

  const drift = snapshot.drift_ms;
  if (!showDrift || drift === null || drift === undefined) {
    ui.drift.classList.add("hidden");
  } else {
    const magnitude = Math.abs(drift);
    ui.drift.className = `drift ${magnitude < 100 ? "good" : magnitude < 300 ? "warn" : "bad"}`;
    ui.drift.textContent = `рассинхрон ${drift > 0 ? "+" : ""}${drift} мс`;
    ui.drift.title = "насколько это устройство отстаёт от комнаты или опережает её";
  }

  // Rebuilding 85 list items four times a second would fight the scrollbar. The
  // cache revision is in the key because a finished download changes the marks
  // on rows that have not otherwise moved.
  const key = [
    snapshot.queue.length,
    snapshot.queue_revision,
    snapshot.index,
    snapshot.queue[0]?.track_id ?? "",
    snapshot.cache_revision,
    lanIds.size,
  ].join("|");
  if (key !== queueKey) {
    queueKey = key;
    renderQueue(snapshot);
    renderResults();
  }

  if (snapshot.history_revision !== historyRevision) {
    historyRevision = snapshot.history_revision;
    refreshHistory();
  }

  // A download that finished changed the disk, so the library page is stale.
  if (snapshot.cache_revision !== libraryRevision) {
    libraryRevision = snapshot.cache_revision;
    refreshLibrary();
  }

  // And the same for «Мне нравится»: the engine re-reads it on connecting and
  // bumps this whenever it changes, here or on Yandex.
  if (snapshot.liked_revision !== likesRevision) {
    likesRevision = snapshot.liked_revision;
    refreshLikes();
  }
}

/// Shuffle and repeat are the room's, so the buttons show what the room has.
function renderModes(snapshot) {
  const repeat = snapshot?.repeat ?? "off";
  ui.repeat.classList.toggle("on", repeat !== "off");
  setIcon(ui.repeat, repeat === "one" ? "i-repeat-one" : "i-repeat");
  ui.repeat.title = REPEAT_TITLES[repeat] ?? REPEAT_TITLES.off;
  ui.repeat.dataset.mode = repeat;
  const shuffled = Boolean(snapshot?.shuffle);
  ui.shuffle.classList.toggle("on", shuffled);
  ui.shuffle.title = shuffled ? "перемешано — нажмите, чтобы выключить" : "перемешать — для всей комнаты";
}

ui.repeat.addEventListener("click", () =>
  call("control", { action: "repeat", value: REPEAT_NEXT[ui.repeat.dataset.mode ?? "off"] ?? 1 }),
);
ui.shuffle.addEventListener("click", () =>
  call("control", { action: "shuffle", value: latest?.shuffle ? 0 : 1 }),
);

let listenersKey = "";
/// Who is in the room, by the names they chose.
function renderListeners(listeners) {
  const key = listeners.map((one) => `${one.you ? "*" : ""}${one.name}`).join("\n");
  if (key === listenersKey) return;
  listenersKey = key;
  ui.listeners.replaceChildren(
    ...listeners.map((one) => {
      const item = document.createElement("li");
      const avatar = document.createElement("span");
      avatar.className = "avatar";
      avatar.textContent = (one.name || "?").trim().charAt(0).toUpperCase() || "?";
      const name = document.createElement("span");
      name.className = "listener-name";
      name.textContent = one.name || "без имени";
      item.append(avatar, name);
      if (one.you) {
        const you = document.createElement("span");
        you.className = "chip";
        you.textContent = "вы";
        item.append(you);
      }
      return item;
    }),
  );
}

ui.rename.addEventListener("click", () => {
  showView("settings");
  ui.setName.focus();
});

// ---------- lyrics ----------

ui.lyricsBtn.addEventListener("click", () => {
  const open = !document.querySelector('.view[data-view="lyrics"]').classList.contains("hidden");
  if (open) {
    showView(beforeLyrics);
    return;
  }
  const current = document.querySelector(".view:not(.hidden)");
  beforeLyrics = current?.dataset.view ?? "home";
  showView("lyrics");
  ui.lyricsBtn.classList.add("on");
  loadLyrics(latest?.track ?? null);
});

/// Fetches the words of a track, once per track.
async function loadLyrics(track) {
  const id = track?.track_id ?? null;
  if (id === lyricsFor) return;
  lyricsFor = id;
  lyricsLines = [];
  lyricsLit = -1;
  const mine = ++lyricsToken;
  ui.lyricsTitle.textContent = track ? track.title : "Тишина";
  ui.lyricsArtist.textContent = track ? track.artist : "";
  ui.lyricsWriters.textContent = "";
  fillCover(ui.lyricsCover, track, 200);
  if (!track) {
    ui.lyrics.replaceChildren(emptyNote("сейчас ничего не играет"));
    return;
  }
  ui.lyrics.replaceChildren(emptyNote("ищу текст…"));
  let found = null;
  try {
    found = await invoke("lyrics", { id });
  } catch (err) {
    if (mine !== lyricsToken) return;
    ui.lyrics.replaceChildren(emptyNote(`не удалось загрузить текст: ${err}`));
    lyricsFor = null;
    return;
  }
  if (mine !== lyricsToken) return;
  if (!found) {
    ui.lyrics.replaceChildren(emptyNote("у этого трека нет текста"));
    return;
  }
  ui.lyricsWriters.textContent = found.writers?.length ? `Авторы: ${found.writers.join(", ")}` : "";
  if (found.synced) {
    lyricsLines = found.lines;
    ui.lyrics.classList.add("synced");
    ui.lyrics.replaceChildren(
      ...found.lines.map((line) => {
        const row = document.createElement("button");
        row.type = "button";
        row.className = "lyric";
        row.textContent = line.text || "♪";
        row.title = "перейти к этому месту";
        row.addEventListener("click", () => call("control", { action: "seek", value: line.at_ms }));
        return row;
      }),
    );
  } else {
    ui.lyrics.classList.remove("synced");
    const text = document.createElement("div");
    text.className = "lyrics-text";
    text.textContent = found.text;
    ui.lyrics.replaceChildren(text);
  }
  if (latest) followLyrics(latest);
}

/// Keeps the lyrics page on the track playing and the line being sung.
function followLyrics(snapshot) {
  if (document.querySelector('.view[data-view="lyrics"]').classList.contains("hidden")) return;
  const id = snapshot.track?.track_id ?? null;
  if (id !== lyricsFor) {
    loadLyrics(snapshot.track ?? null);
    return;
  }
  if (!lyricsLines.length) return;
  let lit = -1;
  for (let i = 0; i < lyricsLines.length && lyricsLines[i].at_ms <= snapshot.position_ms; i++) lit = i;
  if (lit === lyricsLit) return;
  const rows = ui.lyrics.children;
  rows[lyricsLit]?.classList.remove("lit");
  lyricsLit = lit;
  const row = rows[lit];
  if (row) {
    row.classList.add("lit");
    row.scrollIntoView({ block: "center", behavior: "smooth" });
  }
}

// ---------- settings ----------

/// Fills the settings page from what the backend says is saved.
function fillSettings(settings) {
  ui.setName.value = settings.name;
  ui.setNameHint.textContent = settings.name
    ? "Так вас видят остальные в комнате."
    : `Пусто — будет «${settings.display_name}».`;
  ui.setLimit.value = settings.cache_limit_bytes ? +(settings.cache_limit_bytes / 1024 ** 3).toFixed(2) : 0;
  ui.setAuto.checked = settings.auto_cache;
  renderEqualizer(settings.equalizer ?? []);
  outputDevice = settings.output_device ?? "";
  showDrift = Boolean(settings.show_drift);
  ui.setDrift.checked = showDrift;
  refreshOutputs();
  ui.setDir.textContent = settings.cache_dir ? `папка: ${settings.cache_dir}` : "";
  ui.setPath.textContent = settings.config_path ? `файл настроек: ${settings.config_path}` : "";
  setAccount(settings.has_yandex_token);
}

/// Fills the output list: Windows' choice first, then every device there is,
/// and the saved one even while it is unplugged, so the choice stays visible.
async function refreshOutputs() {
  const devices = (await call("audio_outputs")) ?? [];
  const options = [new Option("Как в Windows", "")];
  for (const name of devices) options.push(new Option(name, name));
  if (outputDevice && !devices.includes(outputDevice)) {
    options.push(new Option(`${outputDevice} — не подключено`, outputDevice));
  }
  ui.setOutput.replaceChildren(...options);
  ui.setOutput.value = outputDevice;
}

ui.setOutput.addEventListener("change", async () => {
  const name = ui.setOutput.value;
  if (!(await attempt("set_audio_output", { name }))) {
    ui.setOutput.value = outputDevice;
    return;
  }
  outputDevice = name;
  toast(name ? `звук идёт в «${name}»` : "звук идёт туда же, куда у Windows");
});

ui.setDrift.addEventListener("change", async () => {
  const on = ui.setDrift.checked;
  if (!(await attempt("set_show_drift", { on }))) {
    ui.setDrift.checked = showDrift;
    return;
  }
  showDrift = on;
  if (latest) render(latest);
  else ui.drift.classList.add("hidden");
});

function setAccount(signedIn) {
  ui.setAccount.textContent = signedIn ? "вход выполнен" : "вход не выполнен — поиск, волна и «Мне нравится» недоступны";
  ui.setAccount.className = `status ${signedIn ? "live" : "broken"}`;
  ui.setLogin.innerHTML = "";
  ui.setLogin.append(icon("i-user"), signedIn ? "Войти в другой аккаунт" : "Войти через Яндекс");
  ui.tokenLine.classList.toggle("hidden", signedIn);
}

ui.setSave.addEventListener("click", async () => {
  ui.setSave.disabled = true;
  const saved = await call("save_settings", {
    name: ui.setName.value,
    cacheLimitGb: Number(ui.setLimit.value) || 0,
    autoCache: ui.setAuto.checked,
  });
  ui.setSave.disabled = false;
  if (!saved) return;
  fillSettings(saved);
  cacheLimit = saved.cache_limit_bytes;
  autoCache = saved.auto_cache;
  renderLibrary();
  toast("настройки сохранены");
});
ui.setName.addEventListener("keydown", (event) => {
  if (event.key === "Enter") ui.setSave.click();
});

/// Opens Yandex's own sign-in in a window of its own; the result comes back as
/// a `login` event.
async function login() {
  await call("yandex_login");
}
ui.login.addEventListener("click", login);
ui.setLogin.addEventListener("click", login);

listen("login", (event) => {
  const { ok, message } = event.payload;
  toast(message);
  if (!ok) return;
  setAccount(true);
  playlists = null;
  if (tab === "playlists") renderLibrary();
}).catch(() => {});

/// The token field on the settings page, for whoever has one already.
ui.setSaveToken.addEventListener("click", async () => {
  if (!ui.setToken.value.trim()) return;
  ui.setSaveToken.disabled = true;
  const verdict = await call("save_token", { token: ui.setToken.value });
  ui.setSaveToken.disabled = false;
  if (verdict === null) return;
  ui.setToken.value = "";
  setAccount(true);
  toast(verdict);
});

// ---------- add to playlist ----------

/// The menu under the playlist button in the player: the playlists to add the
/// playing track to, and a field for a new one on this device.
async function openPlaylistMenu() {
  const track = latest?.track;
  if (!track) return;
  ui.plMenu.classList.remove("hidden");
  ui.plList.replaceChildren(emptyNote("загружаю плейлисты…"));
  if (playlists === null) {
    const found = await call("my_playlists");
    playlists = found ?? [];
  }
  renderPlaylistMenu(track);
}

function renderPlaylistMenu(track) {
  if (!playlists.length) {
    ui.plList.replaceChildren(emptyNote("плейлистов пока нет — создайте первый ниже"));
    return;
  }
  ui.plList.replaceChildren(
    ...playlists.map((playlist) => {
      const local = playlist.owner === LOCAL_OWNER;
      const row = document.createElement("button");
      row.type = "button";
      row.className = "pl-item";
      const name = document.createElement("span");
      name.textContent = playlist.title;
      const where = document.createElement("span");
      where.className = "dim";
      where.textContent = local ? "на устройстве" : "Яндекс";
      row.append(name, where);
      // Yandex takes only its own tracks into its playlists.
      if (!local && isOwn(track)) {
        row.disabled = true;
        row.title = "свой файл можно добавить только в плейлист на устройстве";
      }
      row.addEventListener("click", async () => {
        const message = await call("add_to_playlist", { owner: playlist.owner, kind: playlist.kind, track });
        if (message === null) return;
        toast(`${message}: «${playlist.title}»`);
        closePlaylistMenu();
        playlists = null;
      });
      return row;
    }),
  );
}

function closePlaylistMenu() {
  ui.plMenu.classList.add("hidden");
  ui.plNewName.value = "";
}

ui.addPl.addEventListener("click", (event) => {
  event.stopPropagation();
  if (ui.plMenu.classList.contains("hidden")) openPlaylistMenu();
  else closePlaylistMenu();
});
ui.plMenu.addEventListener("click", (event) => event.stopPropagation());
document.addEventListener("click", () => closePlaylistMenu());
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") closePlaylistMenu();
});

ui.plNew.addEventListener("click", async () => {
  const track = latest?.track;
  const title = ui.plNewName.value.trim();
  if (!track || !title) return;
  const card = await call("create_playlist", { title, track });
  if (!card) return;
  toast(`создан плейлист «${card.title}» с этим треком`);
  closePlaylistMenu();
  playlists = null;
  if (tab === "playlists") renderLibrary();
});
ui.plNewName.addEventListener("keydown", (event) => {
  if (event.key === "Enter") ui.plNew.click();
});

// ---------- artist ----------

/// The page of whoever sings `track`: the portrait and the numbers at once, the
/// tracks once Yandex answers.
async function openArtist(track) {
  if (!track || isOwn(track)) return;
  const current = document.querySelector(".view:not(.hidden)")?.dataset.view;
  if (current && current !== "artist") beforeArtist = current;
  const mine = ++artistToken;
  artistTracks = [];
  ui.artistName.textContent = track.artist;
  ui.artistMeta.textContent = "";
  ui.artistCount.textContent = "";
  ui.artistAlbumsBlock.classList.add("hidden");
  ui.artistPhoto.replaceChildren(icon("i-user"));
  for (const node of [ui.artistPlay, ui.artistNext, ui.artistQueue]) node.disabled = true;
  ui.artistTracks.replaceChildren(emptyRow("загружаю…"));
  showView("artist");

  const page = await call("artist_page", { trackId: track.track_id });
  if (mine !== artistToken) return;
  if (!page) {
    ui.artistTracks.replaceChildren(emptyRow("не удалось загрузить страницу исполнителя"));
    return;
  }
  const { artist, tracks } = page;
  ui.artistName.textContent = artist.name;
  fillCover(ui.artistPhoto, artist, 400);
  ui.artistMeta.textContent = [
    artist.monthly_listeners ? `${fmtCount(artist.monthly_listeners)} слушателей за месяц` : null,
    artist.likes ? `${fmtCount(artist.likes)} в «Мне нравится»` : null,
    artist.track_count ? tracksWord(artist.track_count) : null,
  ]
    .filter(Boolean)
    .join(" · ");
  const albums = page.albums ?? [];
  ui.artistAlbumsBlock.classList.toggle("hidden", albums.length === 0);
  ui.artistAlbums.replaceChildren(
    ...albums.map((album) => {
      const card = document.createElement("button");
      card.type = "button";
      card.className = "album-card";
      card.title = `открыть альбом «${album.title}»`;
      const art = document.createElement("span");
      art.className = "art";
      fillCover(art, album, 200);
      const name = document.createElement("span");
      name.className = "album-name";
      name.textContent = album.title;
      const by = document.createElement("span");
      by.className = "album-by";
      by.textContent = [album.year, album.track_count ? tracksWord(album.track_count) : null].filter(Boolean).join(" · ");
      card.append(art, name, by);
      card.addEventListener("click", () => openAlbum(album));
      return card;
    }),
  );
  artistTracks = tracks;
  ui.artistCount.textContent = tracks.length ? `· ${tracks.length}` : "";
  for (const node of [ui.artistPlay, ui.artistNext, ui.artistQueue]) node.disabled = !tracks.length;
  ui.artistTracks.replaceChildren(
    ...(tracks.length
      ? tracks.map((one, index) =>
          trackItem(one, index, { current: false, onClick: () => playFrom(artistTracks, index) }),
        )
      : [emptyRow("у исполнителя нет доступных треков")]),
  );
}

ui.artist.addEventListener("click", () => openArtist(latest?.track));
ui.nowArtist.addEventListener("click", () => openArtist(latest?.track));
ui.artistBack.addEventListener("click", () => showView(beforeArtist));
bindListPlay(ui.artistPlay, () => artistTracks, () => playFrom(artistTracks, 0));
ui.artistNext.addEventListener("click", async () => {
  const done = await withRoom(() => attempt("play_next", { tracks: artistTracks }));
  if (done) toast(`следующим: ${ui.artistName.textContent}`);
});
ui.artistQueue.addEventListener("click", async () => {
  const done = await withRoom(() => attempt("queue_tracks", { tracks: artistTracks, start: 0, replace: false }));
  if (done) toast(`в очереди: ${ui.artistName.textContent}`);
});

// ---------- similar ----------

/// Tracks like the one playing, on the album page — with «Радио по треку» for an
/// endless stream of them.
async function openSimilar(track) {
  if (!track || isOwn(track)) return;
  const from = document.querySelector(".view:not(.hidden)")?.dataset.view;
  albumReturn = from && from !== "album" ? from : "home";
  openPlaylistCard = null;
  similarTo = track;
  ui.albumDelete.classList.add("hidden");
  ui.albumRadio.classList.remove("hidden");
  ui.albumEyebrow.textContent = "Похожие";
  const mine = ++albumToken;
  albumTracks = [];
  ui.albumTitle.textContent = track.title;
  ui.albumMeta.textContent = track.artist;
  fillCover(ui.albumCover, track, 400);
  setAlbumButtons(false);
  ui.albumTracks.replaceChildren(emptyRow("подбираю похожие…"));
  showView("album");

  const tracks = await call("similar", { trackId: track.track_id });
  if (mine !== albumToken) return;
  if (!tracks) {
    ui.albumTracks.replaceChildren(emptyRow("не удалось подобрать похожие"));
    return;
  }
  albumTracks = tracks;
  ui.albumMeta.textContent = `${track.artist} · ${tracksWord(tracks.length)}`;
  renderAlbumTracks();
}

ui.similarBtn.addEventListener("click", () => openSimilar(latest?.track));
ui.albumRadio.addEventListener("click", async () => {
  const track = similarTo;
  if (!track) return;
  const length = await withRoom(() => call("play_source", { kind: "radio", value: track.track_id, replace: true }));
  if (typeof length === "number") toast(`радио по треку «${track.title}» включено`);
});

// ---------- equalizer ----------

function renderEqualizer(gains) {
  ui.eq.replaceChildren(
    ...EQ_BANDS.map((label, index) => {
      const band = document.createElement("label");
      band.className = "eq-band";
      const value = document.createElement("span");
      value.className = "eq-value";
      const slider = document.createElement("input");
      slider.type = "range";
      slider.min = "-12";
      slider.max = "12";
      slider.step = "1";
      slider.value = String(Math.round(gains[index] ?? 0));
      slider.dataset.band = String(index);
      const show = () => {
        const db = Number(slider.value);
        value.textContent = `${db > 0 ? "+" : ""}${db} дБ`;
        paintRange(slider);
      };
      show();
      slider.addEventListener("input", () => {
        show();
        sendEqualizer();
      });
      const name = document.createElement("span");
      name.className = "eq-label";
      name.textContent = label;
      band.append(value, slider, name);
      return band;
    }),
  );
}

function equalizerGains() {
  return [...ui.eq.querySelectorAll("input")].map((slider) => Number(slider.value));
}

/// Sliders fire continuously; only a settled position is sent and saved.
function sendEqualizer() {
  clearTimeout(eqTimer);
  eqTimer = setTimeout(() => call("set_equalizer", { gains: equalizerGains() }), 150);
}

ui.eqPresets.addEventListener("click", (event) => {
  const preset = EQ_PRESETS[event.target.closest("[data-preset]")?.dataset.preset];
  if (!preset) return;
  renderEqualizer(preset);
  sendEqualizer();
});

// ---------- keys ----------

// In the window: ↑/↓ the volume, Ctrl+→/← the next and previous track. The
// media keys work everywhere — the backend listens for them system-wide.
document.addEventListener("keydown", (event) => {
  if (typingInto(event.target) || event.altKey || event.metaKey) return;
  if (!event.ctrlKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
    event.preventDefault();
    const step = event.key === "ArrowUp" ? 5 : -5;
    ui.volume.value = String(Math.max(0, Math.min(100, Number(ui.volume.value) + step)));
    ui.volume.dispatchEvent(new Event("input"));
    toast(`громкость ${ui.volume.value}%`);
    return;
  }
  if (event.ctrlKey && connected && (event.key === "ArrowRight" || event.key === "ArrowLeft")) {
    event.preventDefault();
    call("control", { action: event.key === "ArrowRight" ? "next" : "prev" });
  }
});

/// Joins a room, or holds it here. The two buttons differ only in `host`.
async function enter(button, host, { creating = false, invitation = null } = {}) {
  const link = ui.relay.value.trim();
  if (!host && !invitation && (link.startsWith("ymsync:") || link.includes("/invite#"))) {
    return openInvite(link);
  }
  if (!host && !link) {
    toast("вставьте ссылку на комнату");
    ui.relay.focus();
    return;
  }
  let error = "";
  // After a refusal the window shows what was typed, so a typo can be fixed.
  let typed = null;
  for (;;) {
    const password = invitation?.password ?? await askPassword(
      host
        ? {
            title: "Пароль для комнаты",
            hint: "Для входа по обычному адресу нужен пароль. Кнопка «Пригласить» включает его в ссылку.",
            value: savedPassword || newPassword(),
            button: "Поднять комнату",
          }
        : creating
          ? {
              title: "Пароль для новой комнаты",
              hint: "После создания нажмите «Пригласить», чтобы отправить ссылку с паролем.",
              value: typed ?? newPassword(),
              button: "Создать",
              error,
            }
          : {
              title: "Пароль комнаты",
              hint: "Его сообщает тот, кто дал ссылку.",
              value: typed ?? savedPassword,
              error,
            },
    );
    if (password === null) return;
    typed = password;

    ui.connect.disabled = true;
    ui.host.disabled = true;
    ui.cloudCreate.disabled = true;
    const label = button.textContent;
    button.textContent = host ? "Поднимаю…" : "Подключаюсь…";
    let snapshot = null;
    let failure = "";
    try {
      snapshot = await invoke("connect", {
        host,
        internet: ui.internetOn.checked,
        advertise: ui.advertise.value,
        relay: link,
        room: host ? savedRoom : "",
        password,
      });
    } catch (err) {
      failure = String(err);
    }
    button.textContent = label;
    ui.cloudCreate.disabled = false;

    if (snapshot) {
      savedPassword = password;
      roomName = host ? "на этом ПК" : roomInLink(link) || "комната";
      currentLink = host ? snapshot.hosting ?? "" : link;
      setConnected(true);
      render(snapshot);
      // Whoever hosts or creates stays here: this is where the link to hand
      // out appears.
      if (!host && !creating) showView("home");
      return;
    }
    setConnected(false);
    if (!host && wrongPassword(failure)) {
      invitation = null;
      error = "Неверный пароль — проверьте и попробуйте ещё раз.";
      continue;
    }
    toast(failure);
    return;
  }
}

ui.connect.addEventListener("click", () => enter(ui.connect, false));

/// A new room on the cloud server: a fresh id, a password, and in.
ui.cloudCreate.addEventListener("click", () => {
  const base = ui.cloudUrl.value.trim();
  if (!base) {
    toast("впишите адрес облачного сервера");
    ui.cloudUrl.focus();
    return;
  }
  const alphabet = "abcdefghijkmnpqrstuvwxyz23456789";
  const id = [...crypto.getRandomValues(new Uint8Array(10))].map((b) => alphabet[b % alphabet.length]).join("");
  ui.relay.value = linkTo(base, id);
  enter(ui.cloudCreate, false, { creating: true });
});
ui.cloudUrl.addEventListener("change", () => call("set_cloud_url", { url: ui.cloudUrl.value }));

// Cloudflare's own pages, for the two steps only a person can take.
for (const button of ui.ownServer.querySelectorAll("[data-open]")) {
  button.addEventListener("click", () => call("open_external", { url: button.dataset.open }));
}

/// Puts a cloud server up on the person's own Cloudflare account.
ui.cfDeploy.addEventListener("click", async () => {
  const token = ui.cfToken.value.trim();
  if (!token) {
    toast("вставьте токен Cloudflare");
    ui.cfToken.focus();
    return;
  }
  ui.cfDeploy.disabled = true;
  ui.cfProgress.textContent = "Проверяю токен…";
  const url = await call("cloud_deploy", { token });
  ui.cfDeploy.disabled = false;
  if (!url) return;
  ui.cfToken.value = "";
  ui.cloudUrl.value = url;
  ui.ownServer.open = false;
  toast("свой облачный сервер готов — можно создавать комнаты");
});

listen("cloud-deploy", (event) => {
  const step = event.payload;
  ui.cfProgress.textContent =
    {
      checking: "Проверяю токен и аккаунт…",
      uploading: "Загружаю сервер в Cloudflare…",
      waiting: `Сервер загружен (${step.url}), Cloudflare выпускает сертификат — обычно меньше минуты…`,
      done: `Готово: ${step.url}`,
      failed: `Не вышло: ${step.message}`,
    }[step.state] ?? "";
}).catch(() => {});

async function copyInvite(link) {
  const invite = await call("create_invite", { link });
  if (!invite) return;
  try {
    await navigator.clipboard.writeText(invite);
    toast("Приглашение скопировано.");
  } catch {
    toast("Не удалось скопировать приглашение. Попробуйте ещё раз.");
  }
}

el("room-invite").addEventListener("click", () => copyInvite(currentLink));

async function openInvite(link) {
  const invitation = await call("parse_invite", { link });
  if (!invitation) return;
  if (raising) await raising;
  if (ui.pwDialog.open) ui.pwCancel.click();
  if (connected) {
    const same = [currentLink, internetLink].some((address) =>
      address.replace(/^http/, "ws").replace(/\/$/, "") === invitation.relay);
    if (same) return toast("Вы уже в этой комнате");
    const dialog = el("switch-room");
    el("switch-hint").textContent = latest?.hosting
      ? "Вы держите комнату на этом ПК. При переходе она закроется для всех участников."
      : "Вы выйдете из текущей комнаты и войдёте по приглашению.";
    dialog.returnValue = "";
    dialog.showModal();
    await new Promise((resolve) => dialog.addEventListener("close", resolve, { once: true }));
    if (dialog.returnValue !== "join") return;
    if (!(await attempt("disconnect"))) return;
    setConnected(false);
  }
  ui.relay.value = invitation.relay;
  showView("room");
  await enter(ui.connect, false, { invitation });
}

// Serialize launches, including double-clicks during the first handshake.
let invites = Promise.resolve();
function receiveInvite() {
  invites = invites.then(async () => {
    const link = await call("take_invite");
    if (link) await openInvite(link);
  }).catch(() => toast("Не удалось открыть приглашение"));
}

ui.roomLinkCopy.addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText(currentLink);
    toast("ссылка скопирована — отправьте её вместе с паролем");
  } catch {
    toast(currentLink);
  }
});
ui.host.addEventListener("click", () => enter(ui.host, true));

/// Stores the Yandex token. The card disappears once there is one.
///
/// A refusal from Yandex leaves the field as typed — the token is probably a
/// mistyped paste, and clearing it would mean starting over.
ui.saveToken.addEventListener("click", async () => {
  if (!ui.token.value.trim()) {
    toast("впишите токен — где его взять, написано в README");
    return;
  }

  ui.saveToken.disabled = true;
  const label = ui.saveToken.textContent;
  ui.saveToken.textContent = "Проверяю…";

  const verdict = await call("save_token", { token: ui.token.value });

  ui.saveToken.textContent = label;
  ui.saveToken.disabled = false;
  if (verdict === null) return;

  ui.token.value = "";
  setAccount(true);
  toast(verdict);
});

ui.token.addEventListener("keydown", (event) => {
  if (event.key === "Enter") ui.saveToken.click();
});

ui.disconnect.addEventListener("click", async () => {
  ui.disconnect.disabled = true;
  await call("disconnect");
  ui.disconnect.disabled = false;
  setConnected(false);
});

// Discovery is a question to the network, not to the relay: it works before
// anything is configured, which is the point — the answer is what to configure.
ui.findRooms.addEventListener("click", async () => {
  ui.findRooms.disabled = true;

  const found = await call("find_rooms", { wait: 700 });

  ui.findRooms.disabled = false;
  if (!found) return;

  if (found.length === 0) {
    ui.rooms.classList.add("hidden");
    toast("в сети никто не отвечает — комнату держит ymsync-relay или участник, нажавший «Хостить»");
    return;
  }

  ui.rooms.replaceChildren(
    new Option("комната из сети…", ""),
    ...found.map((room, index) => {
      // An empty name means the relay holds no rooms yet: pick it and the name
      // in the field is what will be created.
      const name = room.room || "комнат пока нет";
      const listeners = room.listeners ? ` · ${room.listeners}` : "";
      const version = room.compatible ? "" : " · другая версия";
      const option = new Option(`${name} · ${room.relay}${listeners}${version}`, index);
      // A relay of another protocol version would refuse this client, so the row
      // is shown and greyed rather than hidden: it explains the situation.
      option.disabled = !room.compatible;
      return option;
    }),
  );
  ui.rooms.classList.remove("hidden");
  // Picking a room fills the fields rather than remembering a choice of its own:
  // what is on screen is then exactly what will be connected to.
  ui.rooms.onchange = () => {
    const room = found[Number(ui.rooms.value)];
    if (!room) return;
    ui.relay.value = room.room ? linkTo(room.relay, room.room) : room.relay;
  };
  toast(`нашлось: ${found.length}`);
});

/** Loads a source into the room. `replace` starts it instead of queueing. */
async function loadSource(button, source, value, replace) {
  if (!value && !SELF_CONTAINED.has(source)) return;

  button.disabled = true;
  const length = await withRoom(() => call("play_source", { kind: source, value, replace }));
  button.disabled = false;

  if (typeof length !== "number") return;
  if (source === "wave") {
    toast(replace ? "волна включена" : "волна продолжит очередь");
  } else if (replace) {
    toast(`играю: ${tracksWord(length)}`);
  } else {
    toast(`добавлено в очередь: ${tracksWord(length)}`);
  }
}

ui.wavePlay.addEventListener("click", () => {
  // The wave already plays: the button pauses and resumes it, as the player does.
  if (latest?.station) {
    call("control", { action: "toggle" });
    return;
  }
  loadSource(ui.wavePlay, "wave", "", true);
});
ui.wave.addEventListener("click", () => call("control", { action: "stop_wave" }));

ui.find.addEventListener("click", async () => {
  const query = ui.query.value.trim();
  if (!query) return;
  ui.find.disabled = true;
  clearTimeout(typingTimer);
  hideSuggest();
  const found = await runSearch(query, ++searchToken);
  ui.find.disabled = false;
  if (found && found.length === 0) toast("ничего не найдено");
});

ui.query.addEventListener("input", onTyping);
ui.query.addEventListener("focus", onTyping);
ui.clearQuery.addEventListener("click", () => {
  ui.query.value = "";
  ui.clearQuery.classList.add("hidden");
  hideSuggest();
  ui.query.focus();
});

// A press picks that line; the field keeps what was chosen, as Yandex does.
ui.suggest.addEventListener("mousedown", (event) => {
  // Before `blur`, or the dropdown would be gone by the time the click lands.
  const row = event.target.closest("[data-query]");
  if (!row) return;
  event.preventDefault();
  pickSuggestion(row);
});

// Leaving the field closes the dropdown, but not before a click on it is seen.
ui.query.addEventListener("blur", () => setTimeout(hideSuggest, 120));

document.addEventListener("click", (event) => {
  if (!event.target.closest(".search")) hideSuggest();
});

/// The keyboard in the dropdown: arrows walk the lines, Enter takes one, Escape
/// closes it. With nothing highlighted, Enter searches for what was typed — which
/// is the only way to search at all below [`LIVE_SEARCH_FROM`] characters.
ui.query.addEventListener("keydown", (event) => {
  const rows = [...ui.suggest.querySelectorAll("[data-query]")];
  const open = !ui.suggest.classList.contains("hidden") && rows.length > 0;

  if (event.key === "Escape") {
    hideSuggest();
    return;
  }

  if (open && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
    event.preventDefault();
    const step = event.key === "ArrowDown" ? 1 : -1;
    // Positions run 0…N, where 0 is the field itself and k is row k-1: cycling
    // through N+1 places, so Down from the last row lands back in the field.
    const places = rows.length + 1;
    suggestIndex = ((suggestIndex + 1 + step + places) % places) - 1;
    rows.forEach((row, index) => row.classList.toggle("current", index === suggestIndex));
    if (suggestIndex >= 0) rows[suggestIndex].scrollIntoView({ block: "nearest" });
    return;
  }

  if (event.key === "Enter") {
    if (open && suggestIndex >= 0) {
      pickSuggestion(rows[suggestIndex]);
      return;
    }
    ui.find.click();
  }
});

ui.toggle.addEventListener("click", () => call("control", { action: "toggle" }));

/// Space pauses and resumes, as in any player — unless the focus is somewhere
/// space means a space: the search field, the room's settings.
function typingInto(target) {
  return (
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLSelectElement ||
    target?.isContentEditable
  );
}

// Caught before it reaches whatever is focused: after a click on a track row the
// row keeps the focus, and space on a button presses it — the track would start
// over instead of pausing. A browser presses buttons on keyup, so both halves of
// the keystroke are taken.
document.addEventListener(
  "keydown",
  (event) => {
    if (event.code !== "Space" || typingInto(event.target) || event.ctrlKey || event.altKey || event.metaKey) {
      return;
    }
    event.preventDefault();
    if (event.repeat || !connected || !latest?.track) return;
    call("control", { action: "toggle" });
  },
  true,
);
document.addEventListener(
  "keyup",
  (event) => {
    if (event.code === "Space" && !typingInto(event.target)) event.preventDefault();
  },
  true,
);
ui.next.addEventListener("click", () => call("control", { action: "next" }));
ui.prev.addEventListener("click", () => call("control", { action: "prev" }));

ui.dlTrack.addEventListener("click", () => {
  const track = latest?.track;
  if (!track) {
    toast("сейчас ничего не играет");
    return;
  }
  call("download", { tracks: [track] });
});
ui.dlQueue.addEventListener("click", () => {
  const tracks = latest?.queue ?? [];
  if (tracks.length === 0) {
    toast("очередь пуста");
    return;
  }
  call("download", { tracks });
});
ui.dlCancel.addEventListener("click", () => call("cancel_downloads"));

// Replacing the queue with the library is how you listen with no internet: every
// one of these plays off the disk. On the «мне нравится» tab it is the playlist
// instead, which is the same act with a different list.
bindListPlay(ui.libPlay, () => visibleTracks(), () => queueTracks(visibleTracks(), true));
ui.libQueue.addEventListener("click", () => queueTracks(visibleTracks()));

// Everything liked that is not on this disk yet, queued behind playback one by
// one. Downloading goes through the engine, so a room is raised if there is none.
ui.libDownload.addEventListener("click", async () => {
  const missing = likes.filter((track) => !cachedIds.has(track.track_id));
  if (!missing.length) return;
  ui.libDownload.disabled = true;
  const done = await withRoom(() => attempt("download", { tracks: missing }));
  if (done) toast(`скачиваю «Мне нравится»: ${tracksWord(missing.length)} — ход загрузки на странице очереди`);
  updateLibraryButtons();
});

// Local files, added to this device's downloads. The picker is the system's own,
// so the paths never pass through this page.
ui.libImport.addEventListener("click", async () => {
  ui.libImport.disabled = true;
  const report = await call("import_tracks");
  ui.libImport.disabled = false;
  if (report) {
    await refreshLibrary();
    toast(report);
  }
});

// Re-reading means two different things: the folder on this disk, or the playlist
// on Yandex. Which one depends on what is on screen.
ui.libRefresh.addEventListener("click", async () => {
  if (tab === "playlists") {
    playlists = null;
    renderLibrary();
    return;
  }
  if (tab !== "likes") {
    await refreshLibrary();
    return;
  }
  ui.libRefresh.disabled = true;
  const count = await call("refresh_likes");
  ui.libRefresh.disabled = false;
  if (typeof count === "number") {
    await refreshLikes();
    toast(`«Мне нравится»: ${tracksWord(count)}`);
  }
});

// Three views of the same page. Nothing is fetched on a switch: all three lists
// are already in memory.
ui.tabs.addEventListener("click", (event) => {
  const button = event.target.closest(".tab");
  if (button) selectTab(button.dataset.tab);
});

ui.heart.addEventListener("click", async () => {
  const track = latest?.track;
  if (!track) {
    toast("сейчас ничего не играет");
    return;
  }
  ui.heart.disabled = true;
  const done = await attempt("like", { track, liked: !latest.track_liked });
  ui.heart.disabled = false;
  if (done) await refreshLikes();
});

ui.seek.addEventListener("pointerdown", () => {
  dragging = true;
});
ui.seek.addEventListener("input", () => paintRange(ui.seek));
ui.seek.addEventListener("change", async () => {
  const duration = latest?.duration_ms ?? 0;
  if (duration > 0) {
    await call("control", { action: "seek", value: (ui.seek.value / 1000) * duration });
  }
  dragging = false;
});

function paintVolume() {
  paintRange(ui.volume);
  ui.volumeLevel.textContent = `${ui.volume.value}%`;
}

ui.volume.addEventListener("input", () => {
  paintVolume();
  // Heard while dragging, not only on letting go: at most every 40 ms, and the
  // timer reads the slider when it fires, so the last position always lands.
  // Kept in config.toml once the slider stops, so the next room and the next
  // launch start where it was left, connected or not.
  clearTimeout(volumeSaveTimer);
  volumeSaveTimer = setTimeout(() => {
    call("set_volume", { volume: ui.volume.value / 100, save: true });
  }, 400);
  if (volumeTimer) return;
  volumeTimer = setTimeout(() => {
    volumeTimer = null;
    call("set_volume", { volume: ui.volume.value / 100, save: false });
  }, 40);
});

// `listen` is a core-plugin command and therefore permission-gated: report a
// failure loudly instead of leaving a window that never updates.
listen("snapshot", (event) => render(event.payload)).catch((err) =>
  toast(`не удалось подписаться на события движка: ${err}`),
);
listen("closed", () => {
  if (connected) {
    toast("соединение с релеем закрыто");
    setConnected(false);
    showView("room");
  }
}).catch(() => {});
// Settings that could not be written back: the fields would look remembered and
// come up empty next launch.
listen("notice", (event) => toast(String(event.payload))).catch(() => {});

// ---------- updates ----------

/// Asks GitHub once per launch whether a newer release is out. Silent when it is
/// not, and silent when it cannot tell — no internet, no release yet — since a
/// message about that on every start would only be noise.
async function checkForUpdate() {
  let found = null;
  try {
    found = await invoke("check_update");
  } catch (err) {
    console.info("update check failed", err);
  }
  if (!found) return;
  ui.updateTitle.textContent = `Доступна ${found.version}`;
  ui.updateMeta.textContent = "нажмите, чтобы обновить";
  ui.update.title = found.notes || "скачать, проверить подпись и установить";
  ui.update.classList.remove("hidden");
}

// The download is checked against this project's signing key before anything is
// installed; then the installer runs and the app comes back on the new version.
ui.update.addEventListener("click", async () => {
  ui.update.disabled = true;
  ui.updateMeta.textContent = "скачиваю и проверяю подпись…";
  const done = await attempt("install_update");
  // On success the app restarts and never gets here.
  if (!done) {
    ui.update.disabled = false;
    ui.updateMeta.textContent = "не вышло — нажмите, чтобы повторить";
  }
});

(async function start() {
  checkForUpdate();
  setConnected(false);
  // The home page works without a room now — pressing anything there raises one.
  showView("home");
  paintVolume();

  const settings = await call("settings");
  if (!settings) return;

  ui.volume.value = Math.round(settings.volume * 100);
  paintVolume();
  pinned = settings.pinned_playlists ?? [];
  renderPinned();
  // The file supplies the defaults; both buttons then act on what is on screen,
  // and whatever connects is written back.
  savedRoom = settings.room || "home";
  savedPassword = settings.password || "";
  ui.relay.value = settings.relay;
  ui.cloudUrl.value = settings.cloud_url || "";
  ui.advertise.value = settings.advertise;
  ui.internetOn.checked = Boolean(settings.internet);
  renderInternet(await call("internet_state"));
  ui.status.textContent = settings.hosting
    ? "в прошлый раз комнату держал этот ПК"
    : settings.relay || "не подключено";

  fillSettings(settings);
  await listen("invitation", receiveInvite).catch(() => toast("Не удалось включить приём приглашений"));
  receiveInvite();
  cacheDir = settings.cache_dir;
  cacheLimit = settings.cache_limit_bytes;
  autoCache = settings.auto_cache;
  await refreshLibrary();
  // Both lists come off the disk, so the collection is populated — hearts and
  // all — before anything is connected and even with no internet at all.
  await refreshLikes();

  // The Yandex token is the one thing a fresh install has nowhere to come from,
  // so the field appears exactly while it is missing. It stays out of the way
  // afterwards: the file is the place to change a token that already works.
  if (!settings.has_yandex_token) {
    toast("Войдите в Яндекс на странице «Настройки» — без этого поиск и волна недоступны");
  }
})();

// ---------- files dropped on the window ----------

// The window takes files dropped from Explorer itself and says where they are;
// the page only shows that it is listening, and hands the paths over.
listen("tauri://drag-enter", () => ui.dropOverlay.classList.remove("hidden")).catch(() => {});
listen("tauri://drag-leave", () => ui.dropOverlay.classList.add("hidden")).catch(() => {});
listen("tauri://drag-drop", async (event) => {
  ui.dropOverlay.classList.add("hidden");
  const paths = event.payload?.paths ?? [];
  if (!paths.length) return;
  toast(paths.length === 1 ? "добавляю файл…" : `добавляю файлы: ${paths.length}…`);
  const report = await call("import_dropped", { paths });
  if (!report) return;
  await Promise.all([refreshLibrary(), refreshLikes()]);
  toast(report);
}).catch(() => {});

// ---------- the room's door to the internet ----------

/// What the action button beside the status does right now.
let internetAction = null;
/// Where the tunnel stood when last drawn, so a Tailscale that has just become
/// usable can bring it up.
let internetKind = "stopped";
el("internet-invite").addEventListener("click", () => copyInvite(internetLink));

/// Draws where Tailscale Funnel stands: opening, waiting for a yes on
/// Tailscale's page, the address to hand out, or why it did not work.
function renderInternet(state) {
  const kind = state?.state ?? "stopped";
  internetKind = kind;
  internetLink = kind === "ready" ? state.url : "";
  renderRoomLinks();
  el("internet-invite").classList.toggle("hidden", !internetLink);
  ui.internet.classList.toggle("hidden", kind === "stopped");
  ui.internet.className = `internet ${kind}${kind === "stopped" ? " hidden" : ""}`;
  internetAction = null;
  let text = "";
  let action = "";
  if (kind === "starting") {
    text = "интернет: открываю через Tailscale…";
  } else if (kind === "needs_approval") {
    text = "интернет: разрешите Funnel для этого ПК в Tailscale — один раз";
    action = "Открыть";
    internetAction = () => call("open_external", { url: state.url });
  } else if (kind === "ready") {
    text = `из интернета: ${state.url}`;
    action = "Копировать";
    internetAction = async () => {
      try {
        await navigator.clipboard.writeText(state.url);
        toast("адрес скопирован — отправьте его тем, кто подключится");
      } catch {
        toast(state.url);
      }
    };
  } else if (kind === "failed") {
    text = `интернет: ${state.message}`;
    if (state.help === "login") {
      action = "Войти";
      internetAction = () => startTailscaleLogin();
    } else if (state.help) {
      action = state.help.includes("download") ? "Скачать" : "Открыть";
      internetAction = () => call("open_external", { url: state.help });
    }
  }
  ui.internetText.textContent = text;
  ui.internetAction.textContent = action;
  ui.internetAction.classList.toggle("hidden", !internetAction);
}

ui.internetAction.addEventListener("click", () => internetAction?.());
ui.internetOn.addEventListener("change", async () => {
  const on = ui.internetOn.checked;
  if (!(await attempt("set_internet", { on }))) ui.internetOn.checked = !on;
  refreshTailscale();
});

// ---------- the Tailscale account ----------

/// What the button under the switch does right now.
let tsAction = null;
let signingIn = false;
/// Tailscale is being downloaded and installed; the line shows how far.
let installingTailscale = false;
/// The account's state as last read, and whether a read is under way.
let accountState = null;
let checkingTailscale = false;

/// Says where this machine stands with Tailscale, and offers the next step:
/// install it, start it, sign in — which is also how an account is made.
///
/// Quiet on failure: it runs by itself every few seconds while Tailscale is
/// not ready, and an error toast each time would be noise.
async function refreshTailscale() {
  if (!ui.internetOn.checked) {
    ui.tsAccount.classList.add("hidden");
    return;
  }
  if (signingIn || installingTailscale || checkingTailscale) return;
  checkingTailscale = true;
  let account = null;
  try {
    account = await invoke("tailscale_account");
  } catch {
    account = null;
  } finally {
    checkingTailscale = false;
  }
  if (!account || signingIn) return;
  const before = accountState;
  accountState = account.state;
  renderAccount(account);
  // Installed and signed in while a room was already hosted here with the
  // internet asked for: open it now rather than waiting for another click.
  if (
    account.state === "ready" &&
    before !== null &&
    before !== "ready" &&
    connected &&
    latest?.hosting &&
    (internetKind === "failed" || internetKind === "stopped")
  ) {
    attempt("set_internet", { on: true });
  }
}

function roomOnScreen() {
  return !document.querySelector('[data-view="room"]').classList.contains("hidden");
}

// Tailscale is installed, started and signed in outside this window, so the
// line is read again by itself: every few seconds until it is ready, and
// whenever the window comes back into focus — from the installer, the tray
// or the browser.
setInterval(() => {
  if (roomOnScreen() && ui.internetOn.checked && accountState !== "ready" && !document.hidden) {
    refreshTailscale();
  }
}, 3000);
window.addEventListener("focus", () => {
  if (roomOnScreen()) refreshTailscale();
});

function renderAccount(account) {
  ui.tsAccount.classList.remove("hidden");
  ui.tsAccount.className = `ts-account ${account.state}`;
  ui.tsCancel.classList.add("hidden");
  tsAction = null;
  let text = "";
  let action = "";
  switch (account.state) {
    case "not_installed":
      text = "Tailscale не установлен на этом ПК. Поставлю его сам с официального сайта — остальным ничего ставить не нужно.";
      action = "Установить Tailscale";
      tsAction = () => startTailscaleInstall();
      break;
    case "not_running":
      text = "Tailscale установлен, но не запущен — откройте его из меню «Пуск».";
      action = "Проверить снова";
      tsAction = () => refreshTailscale();
      break;
    case "needs_login":
      text = "Нужен вход в Tailscale. Аккаунта нет — он создастся при первом входе через Google, Microsoft, GitHub или Apple.";
      action = "Войти или зарегистрироваться";
      tsAction = () => startTailscaleLogin();
      break;
    case "stopped":
      text = `Tailscale выключен${account.login ? ` (аккаунт ${account.login})` : ""}.`;
      action = "Включить";
      tsAction = () => startTailscaleLogin();
      break;
    case "ready":
      text = `Tailscale: вход выполнен${account.login ? ` — ${account.login}` : ""}.`;
      break;
    default:
      text = `Tailscale: ${account.message || "не удалось узнать состояние"}`;
      action = "Проверить снова";
      tsAction = () => refreshTailscale();
  }
  ui.tsText.textContent = text;
  ui.tsAction.textContent = action;
  ui.tsAction.classList.toggle("hidden", !tsAction);
}

async function startTailscaleLogin() {
  signingIn = true;
  ui.tsAccount.classList.remove("hidden");
  ui.tsText.textContent = "Запускаю вход в Tailscale…";
  ui.tsAction.classList.add("hidden");
  if (!(await attempt("tailscale_login"))) {
    signingIn = false;
    refreshTailscale();
  }
}

/// The sign-in page has opened in the browser; this follows it to the end.
function renderLogin(state) {
  ui.tsAccount.classList.remove("hidden");
  if (state.state === "waiting") {
    signingIn = true;
    ui.tsAccount.className = "ts-account waiting";
    ui.tsText.textContent = "Завершите вход в открывшемся браузере — аккаунт можно создать там же.";
    ui.tsAction.textContent = "Открыть страницу ещё раз";
    tsAction = () => call("open_external", { url: state.url });
    ui.tsAction.classList.remove("hidden");
    ui.tsCancel.classList.remove("hidden");
  } else if (state.state === "done") {
    signingIn = false;
    toast("вход в Tailscale выполнен");
    refreshTailscale();
  } else if (state.state === "failed") {
    signingIn = false;
    toast(state.message);
    refreshTailscale();
  }
}

async function startTailscaleInstall() {
  installingTailscale = true;
  ui.tsAccount.className = "ts-account waiting";
  ui.tsText.textContent = "Готовлюсь к установке Tailscale…";
  ui.tsAction.classList.add("hidden");
  ui.tsCancel.classList.add("hidden");
  if (!(await attempt("tailscale_install"))) {
    installingTailscale = false;
    refreshTailscale();
  }
}

/// Download, checks and the installer, as they go.
function renderInstall(state) {
  ui.tsAccount.classList.remove("hidden");
  ui.tsAccount.className = "ts-account waiting";
  ui.tsAction.classList.add("hidden");
  ui.tsCancel.classList.add("hidden");
  switch (state.state) {
    case "checking":
      installingTailscale = true;
      ui.tsText.textContent = "Узнаю последнюю версию Tailscale…";
      break;
    case "downloading": {
      installingTailscale = true;
      const percent = state.total ? Math.floor((state.done / state.total) * 100) : 0;
      const mb = (state.done / 1024 ** 2).toFixed(0);
      ui.tsText.textContent = `Скачиваю Tailscale ${state.version} с официального сайта… ${state.total ? `${percent}%` : `${mb} МБ`}`;
      break;
    }
    case "verifying":
      ui.tsText.textContent = "Проверяю контрольную сумму и подпись Tailscale…";
      break;
    case "installing":
      ui.tsText.textContent = "Устанавливаю — подтвердите запрос Windows на изменения.";
      break;
    case "done":
      installingTailscale = false;
      toast("Tailscale установлен");
      refreshTailscale();
      break;
    case "failed":
      installingTailscale = false;
      ui.tsAccount.className = "ts-account not_installed";
      ui.tsText.textContent = `Не удалось установить Tailscale: ${state.message}`;
      ui.tsAction.textContent = "Скачать вручную";
      tsAction = () => call("open_external", { url: "https://tailscale.com/download" });
      ui.tsAction.classList.remove("hidden");
      break;
  }
}
listen("tailscale-install", (event) => renderInstall(event.payload)).catch(() => {});

ui.tsAction.addEventListener("click", () => tsAction?.());
ui.tsCancel.addEventListener("click", async () => {
  await call("tailscale_login_cancel");
  signingIn = false;
  refreshTailscale();
});
listen("tailscale-login", (event) => renderLogin(event.payload)).catch(() => {});
listen("internet", (event) => renderInternet(event.payload)).catch(() => {});
