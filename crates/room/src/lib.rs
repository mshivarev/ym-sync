//! A room: its queue and playhead, who is in it, and what they say to it.
//!
//! No sockets and no clock of its own — the time comes in as an argument and
//! frames go out through [`Outbox`] — so the same room runs inside the
//! `ymsync-relay` server and inside a Cloudflare Durable Object.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;

use tracing::{debug, info};
use ymsync_proto::{
    ClientMsg, Command, PROTOCOL_VERSION, PeerShare, PlaybackState, RepeatMode, RosterEntry,
    ServerMsg, TrackRef, secret_eq,
};

/// How often a room looks for a track that has played out.
pub const ADVANCE_TICK_MS: u64 = 100;

pub const MAX_ROOM_LEN: usize = 64;

/// Upper bound on a room's queue. «Мне нравится» runs into the thousands, so
/// this is generous; it exists only so one client cannot exhaust the relay's
/// memory now that the relay is what holds the queue.
pub const MAX_QUEUE: usize = 5_000;

/// Upper bound on how many cached tracks one peer may offer to serve.
///
/// Generous for the same reason as [`MAX_QUEUE`] — a cache built up over months
/// is meant to be shareable in full — but bounded, because the whole list goes
/// back out to the room whenever it changes.
pub const MAX_SHARED: usize = 10_000;

/// The longest a new track waits for every peer to have it loaded. A peer that
/// takes longer — a phone on a bad network, an account that cannot get the
/// track — is left to catch up, rather than holding the whole room in silence.
pub const READY_TIMEOUT_MS: i64 = 15_000;

/// How far ahead of the release a track's clock starts, so the frame saying
/// «go» reaches every peer before the music is meant to begin.
pub const START_LEAD_MS: i64 = 300;

/// Writes who queued them onto the tracks a command brings.
pub fn stamp(command: &mut Command, by: Option<String>) {
    let tracks = match command {
        Command::SetQueue { tracks, .. } | Command::Enqueue { tracks } | Command::PlayNext { tracks } => tracks,
        _ => return,
    };
    for track in tracks {
        track.added_by = by.clone();
    }
}

/// Longest name kept, in characters. A name is a label in a list, not a message.
pub const MAX_NAME_CHARS: usize = 32;

/// A name as the room will show it: trimmed, without control characters, and
/// cut to [`MAX_NAME_CHARS`].
pub fn clean_name(name: &str) -> String {
    name.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME_CHARS)
        .collect()
}

/// What a mutation touched, so we send only the frames that changed. The queue
/// is the expensive one: a thousand tracks must not go out on every pause.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Changed {
    pub state: bool,
    pub queue: bool,
}

impl Changed {
    pub const NOTHING: Self = Self {
        state: false,
        queue: false,
    };
    pub const STATE: Self = Self {
        state: true,
        queue: false,
    };
    pub const BOTH: Self = Self {
        state: true,
        queue: true,
    };
}

/// The room's authoritative playback state.
///
/// `position_ms` together with `at_server_ms` is an *anchor*, not a running
/// clock: while `playing`, the playhead advances from it by itself, so the relay
/// only speaks when something actually changes.
#[derive(Default)]
pub struct RoomState {
    pub seq: u64,
    pub queue: Vec<TrackRef>,
    pub queue_revision: u64,
    pub index: usize,
    pub position_ms: u64,
    pub playing: bool,
    pub at_server_ms: i64,
    /// The station being fed into this queue, and the peer feeding it. Only that
    /// peer can resolve more tracks, since the relay holds no credentials.
    ///
    /// The owner is optional because the station outlives it: when the feeder
    /// leaves, the room still follows the wave and simply has nobody topping it
    /// up, which is what [`PlaybackState::station_unfed`] tells everyone.
    pub station: Option<(String, Option<u64>)>,
    pub repeat: RepeatMode,
    pub shuffle: bool,
    /// For shuffling. A plain xorshift: the order only has to look random to a
    /// listener, and a dependency for that would be out of all proportion.
    pub rng: u64,
    /// Peers that report when a track is loaded, and so can be waited for.
    /// Older clients are not in it: waiting for them would always time out.
    pub reporting: HashSet<u64>,
    /// A new track held at its start until the peers in it have it loaded.
    pub barrier: Option<Barrier>,
    /// The id the next barrier gets; never reused, so a late `Ready` for an
    /// earlier track cannot release a later one.
    pub next_barrier: u64,
}

/// A track held at 0:00 until everybody can play it.
pub struct Barrier {
    pub id: u64,
    /// Who has yet to say the track is loaded.
    pub pending: HashSet<u64>,
    /// When the room starts regardless; see [`READY_TIMEOUT_MS`].
    pub deadline_ms: i64,
}

impl RoomState {
    /// A number in `0..bound`, for picking shuffled positions.
    pub fn random_below(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        if self.rng == 0 {
            // Seeded on first use from the clock; never zero, which xorshift
            // would never leave.
            self.rng = (ymsync_proto::unix_ms() as u64) | 1;
        }
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        (x % bound as u64) as usize
    }

    /// Puts the tracks after the current one in random order. What is playing
    /// stays where it is: shuffling must never interrupt it.
    pub fn shuffle_upcoming(&mut self) {
        let start = (self.index + 1).min(self.queue.len());
        // Fisher–Yates over the upcoming part only.
        for i in (start + 1..self.queue.len()).rev() {
            let j = start + self.random_below(i - start + 1);
            self.queue.swap(i, j);
        }
    }

    pub fn snapshot(&self) -> PlaybackState {
        PlaybackState {
            seq: self.seq,
            track: self.queue.get(self.index).cloned(),
            index: self.index,
            queue_revision: self.queue_revision,
            position_ms: self.position_ms,
            playing: self.playing,
            at_server_ms: self.at_server_ms,
            station: self.station.as_ref().map(|(id, _)| id.clone()),
            station_unfed: matches!(&self.station, Some((_, None))),
            repeat: self.repeat,
            shuffle: self.shuffle,
            waiting: self.barrier.as_ref().map(|barrier| barrier.id),
        }
    }

    pub fn current_duration_ms(&self) -> Option<u64> {
        self.queue.get(self.index).map(|track| track.duration_ms)
    }

    /// Where the playhead stands at `now`, in relay time.
    pub fn derived_position_ms(&self, now: i64) -> u64 {
        if self.playing {
            self.position_ms + (now - self.at_server_ms).max(0) as u64
        } else {
            self.position_ms
        }
    }

    /// Whether the queue has run itself out: stopped, on a track that has played
    /// to its end. A batch arriving from a station has to pick this up, or the
    /// wave would land in silence and stay there.
    pub fn played_out(&self) -> bool {
        !self.playing
            && self
                .current_duration_ms()
                .is_some_and(|duration| self.position_ms >= duration)
    }

    /// Puts the room on a track's start. With peers that report readiness the
    /// track waits for them — starting the clock straight away made a peer that
    /// was still downloading come in four seconds late, and the room with it.
    pub fn start_at(&mut self, index: usize, now: i64) {
        self.index = index;
        self.position_ms = 0;
        self.at_server_ms = now;
        if self.reporting.is_empty() {
            self.barrier = None;
            self.playing = true;
            return;
        }
        self.next_barrier += 1;
        self.barrier = Some(Barrier {
            id: self.next_barrier,
            pending: self.reporting.clone(),
            deadline_ms: now + READY_TIMEOUT_MS,
        });
        self.playing = false;
    }

    /// Starts the held track. The clock begins a moment ahead of `now`, so the
    /// frame saying so is everywhere before the first note.
    pub fn release(&mut self, now: i64) {
        self.barrier = None;
        self.playing = true;
        self.at_server_ms = now + START_LEAD_MS;
        self.seq += 1;
    }

    /// A peer has the held track loaded. Answers whether that started it.
    pub fn ready(&mut self, peer: u64, barrier: u64, now: i64) -> bool {
        let Some(waiting) = self.barrier.as_mut() else {
            return false;
        };
        if waiting.id != barrier {
            return false;
        }
        waiting.pending.remove(&peer);
        if waiting.pending.is_empty() {
            self.release(now);
            return true;
        }
        false
    }

    /// Starts the held track if it has waited long enough.
    pub fn expire_barrier(&mut self, now: i64) -> bool {
        if self.barrier.as_ref().is_some_and(|barrier| now >= barrier.deadline_ms) {
            self.release(now);
            return true;
        }
        false
    }

    /// A peer that reports readiness joined.
    pub fn reporter_joined(&mut self, peer: u64) {
        self.reporting.insert(peer);
    }

    /// A peer left; nobody waits for it any more. Answers whether that started
    /// the held track.
    pub fn peer_left(&mut self, peer: u64, now: i64) -> bool {
        self.reporting.remove(&peer);
        let Some(waiting) = self.barrier.as_mut() else {
            return false;
        };
        if waiting.pending.remove(&peer) && waiting.pending.is_empty() {
            self.release(now);
            return true;
        }
        false
    }

    /// Advances when the current track has played to its end. Returns whether
    /// anything changed. Called from the shared ticker.
    ///
    /// The end is taken from Yandex's `duration_ms` rather than from any peer's
    /// decoder: it is the one figure all peers already agree on. Where the
    /// metadata is a little short, the tail is clipped instead of the room
    /// drifting apart, which is the better of the two failures.
    pub fn advance_if_ended(&mut self, now: i64) -> bool {
        if !self.playing {
            return false;
        }
        let Some(duration) = self.current_duration_ms() else {
            return false;
        };
        if self.derived_position_ms(now) < duration {
            return false;
        }

        if self.repeat == RepeatMode::One {
            // The same track from the top, until somebody skips it.
            self.start_at(self.index, now);
        } else if self.index + 1 < self.queue.len() {
            self.start_at(self.index + 1, now);
        } else if self.repeat == RepeatMode::All && !self.queue.is_empty() {
            // Round again, in the same order — shuffled or not. Reshuffling here
            // would change the queue from the ticker, which only ever speaks the
            // playhead; turning shuffle off and on gives a new order.
            self.start_at(0, now);
        } else {
            // Stop on the last track rather than past it, so a station's next
            // batch has somewhere to take over from.
            self.playing = false;
            self.position_ms = duration;
            self.at_server_ms = now;
        }
        self.seq += 1;
        true
    }

    /// Applies one peer's command. `Err` carries an error code for that peer;
    /// the room is left untouched in that case.
    pub fn apply(&mut self, command: Command, from: u64, now: i64) -> Result<Changed, &'static str> {
        let changed = match command {
            Command::SetQueue { tracks, start } => {
                if tracks.is_empty() {
                    return Err("empty_queue");
                }
                if tracks.len() > MAX_QUEUE {
                    return Err("queue_too_long");
                }
                // An explicit queue ends whatever station was feeding this room:
                // the peer asking for these tracks means these tracks.
                self.station = None;
                self.queue = tracks;
                self.queue_revision += 1;
                self.start_at(start.min(self.queue.len() - 1), now);
                Changed::BOTH
            }
            Command::Enqueue { tracks } => {
                if tracks.is_empty() {
                    return Err("empty_queue");
                }
                if self.queue.len() + tracks.len() > MAX_QUEUE {
                    return Err("queue_too_long");
                }
                let take_over = self.queue.is_empty() || self.played_out();
                let start = self.queue.len();
                if self.shuffle && !take_over {
                    // A shuffled room scatters new tracks among the upcoming ones
                    // instead of lining them up at the end.
                    for track in tracks {
                        let first = (self.index + 1).min(self.queue.len());
                        let at = first + self.random_below(self.queue.len() - first + 1);
                        self.queue.insert(at, track);
                    }
                } else {
                    self.queue.extend(tracks);
                }
                self.queue_revision += 1;
                if take_over {
                    self.start_at(start, now);
                }
                Changed::BOTH
            }
            Command::PlayNext { tracks } => {
                if tracks.is_empty() {
                    return Err("empty_queue");
                }
                if self.queue.len() + tracks.len() > MAX_QUEUE {
                    return Err("queue_too_long");
                }
                // Nothing playing or the queue played out: «next» is simply «now».
                let take_over = self.queue.is_empty() || self.played_out();
                let at = if take_over {
                    self.queue.len()
                } else {
                    (self.index + 1).min(self.queue.len())
                };
                let count = tracks.len();
                self.queue.splice(at..at, tracks);
                self.queue_revision += 1;
                if take_over {
                    self.start_at(at, now);
                }
                debug_assert!(at + count <= self.queue.len());
                Changed::BOTH
            }
            Command::SetRepeat { mode } => {
                if self.repeat == mode {
                    return Ok(Changed::NOTHING);
                }
                self.repeat = mode;
                Changed::STATE
            }
            Command::SetShuffle { on } => {
                if self.shuffle == on {
                    return Ok(Changed::NOTHING);
                }
                self.shuffle = on;
                if on {
                    self.shuffle_upcoming();
                    self.queue_revision += 1;
                    Changed::BOTH
                } else {
                    // Turning it off keeps the order as it now stands: tracks are
                    // not yanked back into place under the listener.
                    Changed::STATE
                }
            }
            Command::PlayIndex { index } => {
                if index >= self.queue.len() {
                    return Err("no_such_index");
                }
                self.start_at(index, now);
                Changed::STATE
            }
            Command::Move { from, to } => {
                if from >= self.queue.len() || to >= self.queue.len() {
                    return Err("no_such_index");
                }
                if from == to {
                    return Ok(Changed::NOTHING);
                }
                let track = self.queue.remove(from);
                self.queue.insert(to, track);
                // The playing track keeps playing: `index` follows it.
                if from == self.index {
                    self.index = to;
                } else if from < self.index && to >= self.index {
                    self.index -= 1;
                } else if from > self.index && to <= self.index {
                    self.index += 1;
                }
                self.queue_revision += 1;
                Changed::BOTH
            }
            Command::Remove { index } => {
                if index >= self.queue.len() {
                    return Err("no_such_index");
                }
                if index == self.index {
                    return Err("playing_now");
                }
                self.queue.remove(index);
                if index < self.index {
                    self.index -= 1;
                }
                self.queue_revision += 1;
                Changed::BOTH
            }
            Command::Next => {
                if self.queue.is_empty() {
                    return Err("empty_queue");
                }
                if self.index + 1 >= self.queue.len() {
                    // With repeat on, «next» after the last track is the first.
                    if self.repeat == RepeatMode::All {
                        self.start_at(0, now);
                        return Ok(self.bump(Changed::STATE));
                    }
                    return Err("end_of_queue");
                }
                self.start_at(self.index + 1, now);
                Changed::STATE
            }
            Command::Prev => {
                if self.queue.is_empty() {
                    return Err("empty_queue");
                }
                // At the top of the queue this restarts the track, which is what
                // every music player does.
                self.start_at(self.index.saturating_sub(1), now);
                Changed::STATE
            }
            Command::Pause => {
                // Pausing a track that is waiting to start keeps it at its start,
                // paused, instead of letting it begin once everyone is ready.
                if self.barrier.take().is_some() {
                    self.at_server_ms = now;
                    return Ok(self.bump(Changed::STATE));
                }
                if !self.playing {
                    return Ok(Changed::NOTHING);
                }
                self.position_ms = self.derived_position_ms(now);
                self.playing = false;
                self.at_server_ms = now;
                Changed::STATE
            }
            Command::Resume => {
                // Already about to play: it starts when everyone is ready.
                if self.playing || self.barrier.is_some() {
                    return Ok(Changed::NOTHING);
                }
                if self.queue.is_empty() {
                    return Err("empty_queue");
                }
                self.playing = true;
                self.at_server_ms = now;
                Changed::STATE
            }
            Command::Seek { position_ms } => {
                let Some(duration) = self.current_duration_ms() else {
                    return Err("empty_queue");
                };
                self.position_ms = position_ms.min(duration);
                self.at_server_ms = now;
                Changed::STATE
            }
            Command::SetStation { id } => match id {
                Some(id) => {
                    // A station nobody feeds is free for the taking: that is how
                    // a wave survives the peer that started it. Only a *live*
                    // feeder makes the claim somebody else's.
                    if self
                        .station
                        .as_ref()
                        .is_some_and(|(_, owner)| owner.is_some_and(|owner| owner != from))
                    {
                        return Err("station_taken");
                    }
                    self.station = Some((id, Some(from)));
                    Changed::STATE
                }
                None => {
                    // Only the feeder may switch the wave off. A peer that never
                    // fed it saying "off" is a stale echo, not a decision.
                    if self
                        .station
                        .as_ref()
                        .is_none_or(|(_, owner)| *owner != Some(from))
                    {
                        return Ok(Changed::NOTHING);
                    }
                    self.station = None;
                    Changed::STATE
                }
            },
        };

        Ok(self.bump(changed))
    }

    /// Every accepted change to the playhead moves `seq` on, so peers can tell a
    /// newer snapshot from an older one arriving late.
    pub fn bump(&mut self, changed: Changed) -> Changed {
        if changed.state {
            self.seq += 1;
        }
        changed
    }
}


// ---------- the room as a whole: its listeners and what they say ----------

/// Where a frame for one listener goes. The relay's is a channel to the
/// socket's writer; the cloud's is the WebSocket itself.
pub trait Outbox {
    fn send(&self, msg: &ServerMsg);
}

/// One listener in a room.
pub struct Peer<O> {
    pub out: O,
    /// What this peer offers to serve the others. The `peer` field inside
    /// repeats the map key, which makes rebroadcasting the map a plain
    /// `collect`.
    pub share: Option<PeerShare>,
    /// The listener's chosen name, as the room's list shows it.
    pub name: String,
    /// Can send its tracks through the relay.
    pub uploads: bool,
    /// Came in over the internet: its file server is out of everybody's reach,
    /// so it is offered with no direct endpoint.
    pub remote: bool,
    /// Where its connection comes from, when that means anything — the relay
    /// builds a peer's file-server address from it. `None` in the cloud, where
    /// nobody's file server can be reached directly.
    pub addr: Option<SocketAddr>,
}

/// What a valid hello asks for.
pub struct Hello {
    pub room: String,
    pub client: String,
    pub name: String,
    pub reports_ready: bool,
    pub uploads: bool,
    pub remote: bool,
}

/// Checks the first frame of a player connection: the right protocol, the
/// room's secret, a sensible room name. The error is a code and a message for
/// [`ServerMsg::Error`].
pub fn check_hello(msg: ClientMsg, token: &str) -> Result<Hello, (&'static str, String)> {
    match msg {
        ClientMsg::Hello {
            protocol,
            room,
            token: given,
            client,
            name,
            reports_ready,
            uploads,
            remote,
        } => {
            if protocol != PROTOCOL_VERSION {
                return Err((
                    "protocol",
                    format!("relay speaks protocol {PROTOCOL_VERSION}, client speaks {protocol}"),
                ));
            }
            if !secret_eq(token, &given) {
                return Err(("unauthorized", "неверный пароль комнаты".to_string()));
            }
            if room.is_empty() || room.len() > MAX_ROOM_LEN {
                return Err(("bad_room", "room must be 1..=64 characters".to_string()));
            }
            Ok(Hello {
                room,
                client,
                name: clean_name(&name),
                reports_ready,
                uploads,
                remote,
            })
        }
        _ => Err(("expected_hello", "first message must be hello".to_string())),
    }
}

pub fn error_message(code: &str) -> &'static str {
    match code {
        "empty_queue" => "в комнате нечего играть",
        "queue_too_long" => "очередь не может быть такой длинной",
        "no_such_index" => "в очереди нет такого номера",
        "playing_now" => "этот трек сейчас играет — сначала переключите его",
        "end_of_queue" => "это последний трек в очереди",
        "station_taken" => "волну в этой комнате уже ведёт другой участник",
        "too_many_shares" => "слишком много треков в одном объявлении о раздаче",
        _ => "команда отклонена",
    }
}

/// Sends a refusal to one listener.
pub fn reject<O: Outbox>(out: &O, code: &str, message: &str) {
    out.send(&ServerMsg::Error {
        code: code.to_string(),
        message: message.to_string(),
    });
}

/// Pairs the address a peer's own connection arrives on with the port it says
/// its file server listens on.
///
/// The peer never names an address itself, and this is why: a machine with a VPN
/// adapter, a Hyper-V switch and Wi-Fi has several, and picking the one the rest
/// of the room can actually reach is guesswork from the inside. From here it is
/// not a guess — the socket carrying this very announcement came from it.
///
/// Two consequences worth knowing. A peer that reached the relay over loopback
/// gets a loopback endpoint, which is right for two players on one machine and
/// useless for anybody else — so an app hosting a room dials its own LAN
/// address rather than `127.0.0.1`. And a link-local IPv6 peer gets an endpoint
/// without its zone index, since a URL has nowhere to put one; on such a network
/// IPv4 is the path that works.
pub fn endpoint_for(addr: SocketAddr, port: u16) -> String {
    // Formatting a `SocketAddr` rather than the bare IP is what brackets an IPv6
    // literal, which a URL requires.
    format!("http://{}", SocketAddr::new(addr.ip(), port))
}

/// What the connection should do after a frame.
#[derive(Debug, PartialEq, Eq)]
pub enum Flow {
    Continue,
    /// The peer said goodbye.
    Close,
}

pub struct Room<O> {
    pub peers: HashMap<u64, Peer<O>>,
    pub state: RoomState,
    /// Set, in Unix milliseconds, while nobody is connected. The room and its
    /// queue are kept so a listener who steps out can come back to them.
    pub empty_since_ms: Option<i64>,
}

impl<O> Default for Room<O> {
    fn default() -> Self {
        Self {
            peers: HashMap::new(),
            state: RoomState::default(),
            empty_since_ms: None,
        }
    }
}

impl<O: Outbox> Room<O> {
    /// Sends a frame to every peer, the sender included: the relay's answer is
    /// the truth even for whoever asked for it.
    pub fn tell_everyone(&self, msg: &ServerMsg) {
        for peer in self.peers.values() {
            peer.out.send(msg);
        }
    }

    pub fn publish(&self, changed: Changed) {
        if changed.queue {
            self.tell_everyone(&ServerMsg::Queue {
                revision: self.state.queue_revision,
                tracks: self.state.queue.clone(),
            });
        }
        if changed.state {
            self.tell_everyone(&ServerMsg::State {
                state: self.state.snapshot(),
            });
        }
    }

    /// Everyone currently offering to serve cached tracks.
    pub fn shares(&self) -> Vec<PeerShare> {
        let mut shares: Vec<PeerShare> =
            self.peers.values().filter_map(|p| p.share.clone()).collect();
        // Ordered so an unchanged room produces an identical frame; without it
        // the map would come out in `HashMap` order and look different every
        // time, which the clients would take for a change.
        shares.sort_by_key(|share| share.peer);
        shares
    }

    /// Everybody in the room, in the order they arrived.
    pub fn roster(&self) -> Vec<RosterEntry> {
        let mut roster: Vec<RosterEntry> = self
            .peers
            .iter()
            .map(|(id, peer)| RosterEntry {
                peer: *id,
                name: peer.name.clone(),
            })
            .collect();
        // Ids are handed out in arrival order, so this is also «who came first».
        roster.sort_by_key(|entry| entry.peer);
        roster
    }

    /// Tells the room who is in it. Whole, like the sharing map: it only moves
    /// when somebody joins, leaves or renames themselves.
    pub fn publish_roster(&self) {
        self.tell_everyone(&ServerMsg::Roster {
            peers: self.roster(),
        });
    }

    /// Tells the room who can serve what. Sent whole rather than as a diff: the
    /// list only moves when somebody finishes a download or leaves, so there is
    /// nothing to gain from tracking deltas.
    pub fn publish_shares(&self) {
        self.tell_everyone(&ServerMsg::Shares {
            peers: self.shares(),
        });
    }

    /// A listener arrives: told the room as it stands, and the others told it
    /// came. Returns how many are in the room now.
    pub fn join(&mut self, id: u64, peer: Peer<O>, reports_ready: bool, carries_files: bool, now: i64) -> usize {
        let welcome = |out: &O, peers: usize| {
            out.send(&ServerMsg::Welcome {
                protocol: PROTOCOL_VERSION,
                server_ms: now,
                peers,
                you: id,
                waits_for_ready: true,
                carries_files,
            });
        };
        self.peers.insert(id, peer);
        // Someone is listening again, so the room is no longer up for reaping.
        self.empty_since_ms = None;
        // Waited for from the next track on; whatever is being held right now
        // started before this peer was here.
        if reports_ready {
            self.state.reporter_joined(id);
        }
        let peers = self.peers.len();

        for (other_id, peer) in &self.peers {
            if *other_id != id {
                peer.out.send(&ServerMsg::Peer { joined: true, peers });
            }
        }

        let Some(newcomer) = self.peers.get(&id) else {
            return peers;
        };
        welcome(&newcomer.out, peers);
        // Everybody, the newcomer included, gets the list with the newcomer in it.
        self.publish_roster();
        // Who can serve cached tracks, before anything that could start a load:
        // the state below is what makes a peer fetch a track, and by then it
        // should already know whether a neighbour has it. Sent even when empty,
        // so joining an idle room means "the map is empty", not "no map yet".
        newcomer.out.send(&ServerMsg::Shares { peers: self.shares() });
        // Then hand the newcomer the room as it stands. The queue goes before
        // the state so the state's `index` already means something on arrival.
        if !self.state.queue.is_empty() {
            newcomer.out.send(&ServerMsg::Queue {
                revision: self.state.queue_revision,
                tracks: self.state.queue.clone(),
            });
            newcomer.out.send(&ServerMsg::State {
                state: self.state.snapshot(),
            });
        }
        peers
    }

    /// A listener leaves, however it went.
    pub fn leave(&mut self, id: u64, now: i64) {
        // A peer that has gone cannot serve anything, and its endpoint is stale
        // the moment its socket closes.
        let was_sharing = self
            .peers
            .remove(&id)
            .is_some_and(|peer| peer.share.is_some());
        // Nobody waits for a peer that is gone.
        let released = self.state.peer_left(id, now);

        // The wave outlives its feeder. Dropping the claim outright used to mean
        // the room played out what was queued and then sat in silence for good —
        // and rejoining did not help, because nothing said the wave was still
        // meant to be on. The station stays, marked as needing a feeder, and the
        // next peer to notice picks it up.
        let orphaned_station = match &mut self.state.station {
            Some((_, owner)) if *owner == Some(id) => {
                *owner = None;
                self.state.seq += 1;
                true
            }
            _ => false,
        };
        if orphaned_station {
            info!(peer = id, "station feeder left; wave waits for another");
        }

        let peers = self.peers.len();
        self.tell_everyone(&ServerMsg::Peer { joined: false, peers });
        self.publish_roster();
        if released || orphaned_station {
            self.publish(Changed::STATE);
        }
        if was_sharing {
            self.publish_shares();
        }

        // The room outlives its last listener: someone who queued «Мне
        // нравится», closed the app and came back would otherwise find an empty
        // room. The playhead is frozen on the way out, or the ticker would run
        // the whole queue down while nobody is listening, and the room would be
        // somewhere else entirely by the time anyone returns.
        if self.peers.is_empty() {
            if self.state.playing {
                self.state.position_ms = self.state.derived_position_ms(now);
                self.state.playing = false;
                self.state.at_server_ms = now;
                self.state.seq += 1;
            }
            self.empty_since_ms = Some(now);
            info!("room is empty; queue kept, playhead frozen");
        }
    }

    /// One frame from a listener already in the room.
    pub fn handle(&mut self, id: u64, msg: ClientMsg, now: i64) -> Flow {
        match msg {
            ClientMsg::TimeReq { c0 } => {
                if let Some(peer) = self.peers.get(&id) {
                    peer.out.send(&ServerMsg::TimeRes { c0, s: now });
                }
            }
            ClientMsg::Do { command } => {
                let station_claim = matches!(command, Command::SetStation { .. });
                // Every queued track says who queued it, by the name this
                // connection goes by — never by what the client claims.
                let mut command = command;
                let by = self
                    .peers
                    .get(&id)
                    .map(|peer| peer.name.clone())
                    .filter(|name| !name.is_empty());
                stamp(&mut command, by);
                let outcome = self.state.apply(command, id, now);
                let station = self.state.station.as_ref().map(|(id, _)| id.clone());
                match outcome {
                    Ok(changed) => {
                        self.publish(changed);
                        // Only the claimant needs to know it won: it is the one
                        // that has to start feeding.
                        if station_claim && let Some(peer) = self.peers.get(&id) {
                            peer.out.send(&ServerMsg::Station { id: station, yours: true });
                        }
                    }
                    Err(code) => {
                        debug!(peer = id, code, "command rejected");
                        if let Some(peer) = self.peers.get(&id) {
                            if station_claim {
                                peer.out.send(&ServerMsg::Station { id: station, yours: false });
                            }
                            reject(&peer.out, code, error_message(code));
                        }
                    }
                }
            }
            ClientMsg::Share { port, tracks } => {
                let Some(peer) = self.peers.get_mut(&id) else {
                    return Flow::Continue;
                };
                if tracks.len() > MAX_SHARED {
                    reject(&peer.out, "too_many_shares", error_message("too_many_shares"));
                    return Flow::Continue;
                }
                let offer = port.map(|port| PeerShare {
                    peer: id,
                    // Nobody can reach a peer on the internet directly; its
                    // tracks go through the relay.
                    endpoint: match peer.addr {
                        Some(addr) if !peer.remote => endpoint_for(addr, port),
                        _ => String::new(),
                    },
                    tracks,
                });
                // Peers re-announce whenever their cache moves, and an
                // announcement that says nothing new must not put a frame on
                // every other peer's socket.
                if peer.share == offer {
                    return Flow::Continue;
                }
                debug!(
                    peer = id,
                    serving = offer.as_ref().map_or(0, |o| o.tracks.len()),
                    "sharing offer updated"
                );
                peer.share = offer;
                self.publish_shares();
            }
            ClientMsg::Ready { barrier } => {
                if self.state.ready(id, barrier, now) {
                    debug!("everyone is ready; starting");
                    self.publish(Changed::STATE);
                }
            }
            ClientMsg::SetName { name } => {
                let name = clean_name(&name);
                let Some(peer) = self.peers.get_mut(&id) else {
                    return Flow::Continue;
                };
                if peer.name == name {
                    return Flow::Continue;
                }
                peer.name = name;
                self.publish_roster();
            }
            ClientMsg::Bye => return Flow::Close,
            ClientMsg::Hello { .. } => {
                debug!(peer = id, "ignoring duplicate hello");
            }
            ClientMsg::Upload { .. } => {
                debug!(peer = id, "ignoring an upload on a player connection");
            }
        }
        Flow::Continue
    }

    /// Moves the room on when its track has played out, and starts a held
    /// track once the wait for slow peers is over. Called every
    /// [`ADVANCE_TICK_MS`] or so while anyone is in the room.
    pub fn tick(&mut self, now: i64) {
        // An empty room is frozen on purpose; never run its queue down with
        // nobody listening.
        if self.peers.is_empty() {
            return;
        }
        if self.state.advance_if_ended(now) {
            debug!(index = self.state.index, playing = self.state.playing, "track ended");
            self.publish(Changed::STATE);
        }
        if self.state.expire_barrier(now) {
            debug!("not everyone was ready in time; starting anyway");
            self.publish(Changed::STATE);
        }
    }
}

/// Browser handoff shared by the local relay, Funnel and the cloud Worker.
pub const INVITE_PAGE: &str = include_str!("../invite.html");
