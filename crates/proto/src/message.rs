//! JSON messages exchanged between players and the relay.

use serde::{Deserialize, Serialize};

/// Bumped on any breaking change to the messages below. The relay rejects
/// clients that do not match.
///
/// * 1 — single track per state snapshot.
/// * 2 — queues: `ClientMsg::Queue` plus `index`/`queue_revision` in
///   [`PlaybackState`].
/// * 3 — the relay owns the queue and the playhead. Clients no longer publish
///   state; they send [`Command`]s and follow what comes back. Roles are gone:
///   every peer plays and every peer may command.
/// * 4 — cached tracks are shared over the local network:
///   [`ClientMsg::Share`] announces which tracks a peer will serve and on what
///   port, and [`ServerMsg::Shares`] hands the room the resulting map. The bytes
///   themselves never touch the relay.
/// * 5 — a station outlives its feeder: [`PlaybackState::station_unfed`] says the
///   room still follows the wave but has nobody resolving batches for it, and
///   any peer may take that over. Before this, the wave ended for good when
///   whoever started it left the room. [`TrackRef::album`] also arrives with this
///   version, so a downloaded library can be grouped by album with no network.
/// * 6 — the room grows the habits of a music player: [`Command::PlayNext`]
///   puts tracks right after the current one, [`Command::SetRepeat`] and
///   [`Command::SetShuffle`] are room-wide modes carried in [`PlaybackState`],
///   and every peer has a name — given in the hello, changed with
///   [`ClientMsg::SetName`] — that the relay lists in [`ServerMsg::Roster`].
///
/// Within 6, and without breaking older peers: tracks can travel through the
/// relay. A peer that says [`ClientMsg::Hello::uploads`] may be sent
/// [`ServerMsg::Upload`] and answers on a connection of its own that starts
/// with [`ClientMsg::Upload`]; a relay that says
/// [`ServerMsg::Welcome::carries_files`] answers `GET /via/<peer>/t/<track>`
/// with that peer's track. This is what lets a room reached over the internet
/// share tracks at all, since its peers have no network in common.
pub const PROTOCOL_VERSION: u16 = 6;

/// What happens when a track ends. A room-wide setting, like the queue itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatMode {
    /// On to the next track; the room stops after the last one.
    #[default]
    Off,
    /// After the last track, back to the first.
    All,
    /// The same track again, until somebody skips it.
    One,
}

impl RepeatMode {
    fn is_off(&self) -> bool {
        *self == RepeatMode::Off
    }
}

/// One listener, as the room's list of them shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RosterEntry {
    /// The relay's id for the peer; matches [`PeerShare::peer`].
    pub peer: u64,
    /// The name the listener chose; empty when they have not chosen one.
    pub name: String,
}

/// Identifies a track well enough for another account to resolve it.
///
/// `track_id` is the authoritative key: it is the same numeric id on every
/// account, so a peer does not have to match on artist/title strings. The
/// human-readable fields are for logging and for the unavailable-track message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackRef {
    pub track_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_id: Option<String>,
    /// The album's name, when it is known.
    ///
    /// Optional because two things carry a track without it: an entry downloaded
    /// before this field existed, and a payload where Yandex named only the
    /// album's id. Both are filled in later from `/albums` rather than left to
    /// show a number to the listener — grouping a library by "Альбом 31888058"
    /// would be no better than not grouping it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    pub title: String,
    pub artist: String,
    pub duration_ms: u64,
    /// Yandex's cover template, `avatars.yandex.net/get-music-content/…/%%`.
    ///
    /// Kept raw so each screen asks for the size it draws: `%%` becomes
    /// `200x200`, `400x400` and so on. Optional for the same reasons as `album`,
    /// and purely cosmetic — nothing but the pictures depends on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_uri: Option<String>,
    /// Who put the track in the room's queue, by the name they go by there.
    /// Written by the relay from the sender's own connection, so nobody can
    /// queue a track in somebody else's name; whatever a client sends is
    /// overwritten.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_by: Option<String>,
}

impl std::fmt::Display for TrackRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} — {} [{}]", self.artist, self.title, self.track_id)
    }
}

/// Where one peer's cached tracks can be fetched from, as the relay sees it.
///
/// `endpoint` is composed by the relay, not announced by the peer: a machine with
/// a VPN, a Hyper-V switch and a Wi-Fi adapter cannot reliably say which of its
/// own addresses the others can reach, whereas the relay is already holding a
/// socket that demonstrably works. So a peer announces only the port its file
/// server listens on, and the relay pairs it with the address that connection
/// arrived on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerShare {
    /// The relay's id for the peer. Meaningful only within one room, and only
    /// until that peer reconnects.
    pub peer: u64,
    /// Base URL of the peer's file server, e.g. `http://192.168.1.10:8788`.
    pub endpoint: String,
    /// Track ids this peer will serve.
    pub tracks: Vec<String>,
}

/// The room's playhead, as the relay sees it.
///
/// This is an *anchor*, not a running clock: `position_ms` is where the playhead
/// stood at `at_server_ms`, and a playing room advances from there on its own.
/// So the relay only has to speak when something changes, and every peer can
/// work out where it ought to be at any instant (see
/// [`crate::sync::target_position_ms`]).
///
/// The current track is repeated here rather than only referenced by `index`, so
/// a peer whose queue copy is stale still knows what to load; the queue itself
/// arrives separately (see [`ServerMsg::Queue`]) because resending a hundred
/// tracks on every pause would be pure waste.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackState {
    /// Assigned by the relay, one higher on every accepted mutation. Lets a peer
    /// drop snapshots that arrive out of order.
    pub seq: u64,
    pub track: Option<TrackRef>,
    /// Position of `track` within the room's queue.
    pub index: usize,
    /// Which queue `index` refers to. A peer whose stored queue has a different
    /// revision knows its copy is stale.
    pub queue_revision: u64,
    pub position_ms: u64,
    pub playing: bool,
    /// The relay's own clock at the instant this anchor was set. Unlike protocol
    /// 2, where a master estimated relay time, this is read directly — so the
    /// anchor carries no clock-estimation error at all.
    pub at_server_ms: i64,
    /// Set while the queue is being fed by an endless station. Carried so a
    /// joining peer can show that the wave is on; the id is the station's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub station: Option<String>,
    /// The station above has nobody feeding it: whoever was doing so has left.
    ///
    /// The claim used to die with its owner, which meant the room played out
    /// whatever was already queued and then sat in silence — and coming back
    /// did not help, because nothing said the wave was still meant to be on.
    /// Now the room remembers, and any peer that sees this picks the wave up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub station_unfed: bool,
    /// What happens when the current track ends.
    #[serde(default, skip_serializing_if = "RepeatMode::is_off")]
    pub repeat: RepeatMode,
    /// The upcoming tracks are in random order, and tracks added later land at
    /// random among them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shuffle: bool,
    /// Set while the room holds a track at its start until every peer has it
    /// loaded: the id of that wait, which a peer names in
    /// [`ClientMsg::Ready`]. `playing` is false meanwhile, so a client that
    /// knows nothing of this simply sits at 0:00 until the room starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<u64>,
}

/// A mutation any peer may ask the relay to make.
///
/// Deliberately explicit rather than convenient: there is no `toggle_pause`,
/// because with several peers commanding at once a toggle races — two people
/// pressing pause together would cancel each other out. The caller decides from
/// the last snapshot whether it means [`Command::Pause`] or [`Command::Resume`].
///
/// Volume is absent on purpose: it is a property of a listener's own speakers,
/// never of the room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "c", rename_all = "snake_case")]
pub enum Command {
    /// Throws the current queue away and starts at `start`.
    SetQueue { tracks: Vec<TrackRef>, start: usize },
    /// Adds to the end of the queue, leaving what is playing alone.
    Enqueue { tracks: Vec<TrackRef> },
    /// Puts tracks right after the current one, leaving what is playing alone.
    PlayNext { tracks: Vec<TrackRef> },
    /// Sets what happens when a track ends, for the whole room.
    SetRepeat { mode: RepeatMode },
    /// Turns shuffling of the upcoming tracks on or off, for the whole room.
    SetShuffle { on: bool },
    PlayIndex { index: usize },
    /// Moves a queued track from one place to another. The track playing keeps
    /// playing, wherever it ends up.
    Move { from: usize, to: usize },
    /// Takes a track out of the queue. Not the one playing: skip it first.
    Remove { index: usize },
    Next,
    Prev,
    Pause,
    Resume,
    Seek { position_ms: u64 },
    /// Claims or releases the endless station. The claiming peer becomes its
    /// feeder: only it can resolve more tracks, since the relay holds no Yandex
    /// credentials. `None` releases the claim.
    SetStation { id: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClientMsg {
    Hello {
        protocol: u16,
        room: String,
        token: String,
        client: String,
        /// The listener's chosen name, shown to the rest of the room.
        #[serde(default)]
        name: String,
        /// This peer reports [`ClientMsg::Ready`], so a new track may wait for
        /// it. Peers that do not are not waited for.
        #[serde(default)]
        reports_ready: bool,
        /// This peer can send its tracks through the relay: see
        /// [`ServerMsg::Upload`].
        #[serde(default)]
        uploads: bool,
        /// This peer reached the relay over the internet. Nobody shares a
        /// network with it, so its tracks are offered through the relay only.
        #[serde(default)]
        remote: bool,
    },
    /// The first and only text frame of an upload connection: the track asked
    /// for in [`ServerMsg::Upload`] follows as binary frames, `len` bytes in
    /// all. With `error`, nothing follows.
    Upload {
        token: String,
        request: u64,
        #[serde(default)]
        len: u64,
        #[serde(default)]
        digest: String,
        #[serde(default)]
        error: Option<String>,
    },
    /// The track the room is waiting on is loaded here and can start.
    Ready {
        /// The wait being answered: [`PlaybackState::waiting`].
        barrier: u64,
    },
    /// Changes this peer's name without reconnecting.
    SetName {
        name: String,
    },
    /// Clock probe. `c0` is the client's wall clock at send time and is echoed
    /// back untouched.
    TimeReq {
        c0: i64,
    },
    Do {
        command: Command,
    },
    /// Announces what this peer can serve to the others over the local network.
    /// `port` is where its file server listens; `None` withdraws the offer.
    ///
    /// The address is left to the relay — see [`PeerShare::endpoint`].
    Share {
        port: Option<u16>,
        tracks: Vec<String>,
    },
    Bye,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ServerMsg {
    Welcome {
        protocol: u16,
        server_ms: i64,
        peers: usize,
        /// The relay's id for the peer being welcomed, so it can find itself in
        /// [`ServerMsg::Roster`].
        #[serde(default)]
        you: u64,
        /// The relay holds new tracks until the room is ready, and wants
        /// [`ClientMsg::Ready`]. An older relay leaves this out, and is then
        /// sent no such thing.
        #[serde(default)]
        waits_for_ready: bool,
        /// The relay passes tracks between peers: `GET /via/<peer>/t/<track>`.
        #[serde(default)]
        carries_files: bool,
    },
    /// Somebody wants this track from you, through the relay. Answer on a new
    /// connection that opens with [`ClientMsg::Upload`] for `request`.
    Upload {
        request: u64,
        track_id: String,
    },
    /// Everybody in the room, by name. Broadcast whenever somebody joins, leaves
    /// or renames themselves.
    Roster {
        peers: Vec<RosterEntry>,
    },
    /// Reply to [`ClientMsg::TimeReq`]: `c0` echoed, `s` is the relay's wall
    /// clock when it handled the probe.
    TimeRes {
        c0: i64,
        s: i64,
    },
    State {
        state: PlaybackState,
    },
    Queue {
        revision: u64,
        tracks: Vec<TrackRef>,
    },
    Peer {
        joined: bool,
        peers: usize,
    },
    /// Sent to the peer that asked, not broadcast: it answers "are you the one
    /// feeding the station?". A peer that loses the claim stops feeding.
    Station {
        id: Option<String>,
        yours: bool,
    },
    /// The room's whole sharing map, broadcast whenever it changes.
    ///
    /// A peer's own entry is included: it costs a few bytes and keeps one frame
    /// correct for everybody, rather than each peer needing its own version.
    Shares {
        peers: Vec<PeerShare>,
    },
    Error {
        code: String,
        message: String,
    },
}

/// What a player's session loop reacts to. Clock probes are handled inside the
/// session and never surface here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    State(PlaybackState),
    Queue {
        revision: u64,
        tracks: Vec<TrackRef>,
    },
    Peer {
        joined: bool,
        peers: usize,
    },
    Station {
        id: Option<String>,
        yours: bool,
    },
    /// Who in the room can serve which cached tracks over the local network.
    Shares {
        peers: Vec<PeerShare>,
    },
    /// Who is in the room.
    Roster {
        peers: Vec<RosterEntry>,
    },
    /// A track of ours is wanted through the relay; see [`ServerMsg::Upload`].
    Upload {
        request: u64,
        track_id: String,
    },
    Error {
        code: String,
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track(id: &str) -> TrackRef {
        TrackRef {
            track_id: id.into(),
            album_id: Some("100".into()),
            album: Some("Album".into()),
            title: format!("Title {id}"),
            artist: "Artist".into(),
            duration_ms: 210_000,
            cover_uri: None,
            added_by: None,
        }
    }

    fn sample_state() -> PlaybackState {
        PlaybackState {
            seq: 7,
            track: Some(sample_track("42")),
            index: 1,
            queue_revision: 3,
            position_ms: 12_345,
            playing: true,
            at_server_ms: 1_700_000_000_000,
            station: None,
            station_unfed: false,
            repeat: RepeatMode::All,
            shuffle: true,
            waiting: Some(4),
        }
    }

    #[test]
    fn state_roundtrips_through_json() {
        let msg = ServerMsg::State {
            state: sample_state(),
        };
        let text = serde_json::to_string(&msg).unwrap();
        assert_eq!(msg, serde_json::from_str::<ServerMsg>(&text).unwrap());
    }

    #[test]
    fn messages_are_internally_tagged() {
        let text = serde_json::to_string(&ClientMsg::TimeReq { c0: 5 }).unwrap();
        assert_eq!(text, r#"{"t":"time_req","c0":5}"#);
    }

    #[test]
    fn commands_carry_their_own_tag() {
        let text = serde_json::to_string(&ClientMsg::Do {
            command: Command::Seek { position_ms: 9_000 },
        })
        .unwrap();
        assert_eq!(text, r#"{"t":"do","command":{"c":"seek","position_ms":9000}}"#);
    }

    #[test]
    fn every_command_roundtrips() {
        let commands = [
            Command::SetQueue {
                tracks: vec![sample_track("1")],
                start: 0,
            },
            Command::Enqueue {
                tracks: vec![sample_track("2")],
            },
            Command::PlayIndex { index: 3 },
            Command::Next,
            Command::Prev,
            Command::Pause,
            Command::Resume,
            Command::Seek { position_ms: 1 },
            Command::SetStation {
                id: Some("wave".into()),
            },
            Command::SetStation { id: None },
        ];
        for command in commands {
            let text = serde_json::to_string(&command).unwrap();
            assert_eq!(command, serde_json::from_str::<Command>(&text).unwrap(), "{text}");
        }
    }

    #[test]
    fn absent_album_id_is_omitted() {
        let mut state = sample_state();
        state.track.as_mut().unwrap().album_id = None;
        let text = serde_json::to_string(&state).unwrap();
        assert!(!text.contains("album_id"), "{text}");
        assert_eq!(state, serde_json::from_str::<PlaybackState>(&text).unwrap());
    }

    #[test]
    fn a_silent_station_is_omitted_but_a_live_one_survives() {
        let text = serde_json::to_string(&sample_state()).unwrap();
        assert!(!text.contains("station"), "{text}");

        let mut state = sample_state();
        state.station = Some("wave".into());
        let text = serde_json::to_string(&state).unwrap();
        assert_eq!(state, serde_json::from_str::<PlaybackState>(&text).unwrap());
    }

    #[test]
    fn queue_roundtrips_through_json() {
        let msg = ServerMsg::Queue {
            revision: 5,
            tracks: vec![sample_track("1"), sample_track("2")],
        };
        let text = serde_json::to_string(&msg).unwrap();
        assert_eq!(msg, serde_json::from_str::<ServerMsg>(&text).unwrap());
    }

    #[test]
    fn an_empty_queue_is_representable() {
        let msg = ServerMsg::Queue {
            revision: 0,
            tracks: Vec::new(),
        };
        let text = serde_json::to_string(&msg).unwrap();
        assert_eq!(text, r#"{"t":"queue","revision":0,"tracks":[]}"#);
        assert_eq!(msg, serde_json::from_str::<ServerMsg>(&text).unwrap());
    }

    #[test]
    fn a_share_announcement_carries_only_the_port() {
        let msg = ClientMsg::Share {
            port: Some(8788),
            tracks: vec!["1".into(), "2".into()],
        };
        let text = serde_json::to_string(&msg).unwrap();
        assert_eq!(text, r#"{"t":"share","port":8788,"tracks":["1","2"]}"#);
        assert!(
            !text.contains("192.") && !text.contains("endpoint"),
            "the peer must not name its own address: {text}"
        );
        assert_eq!(msg, serde_json::from_str::<ClientMsg>(&text).unwrap());
    }

    #[test]
    fn withdrawing_an_offer_roundtrips() {
        let msg = ClientMsg::Share {
            port: None,
            tracks: Vec::new(),
        };
        let text = serde_json::to_string(&msg).unwrap();
        assert_eq!(msg, serde_json::from_str::<ClientMsg>(&text).unwrap());
    }

    #[test]
    fn the_sharing_map_roundtrips_through_json() {
        let msg = ServerMsg::Shares {
            peers: vec![
                PeerShare {
                    peer: 1,
                    endpoint: "http://192.168.1.10:8788".into(),
                    tracks: vec!["42".into()],
                },
                // IPv6 endpoints have to survive the round trip too, brackets
                // and all.
                PeerShare {
                    peer: 2,
                    endpoint: "http://[fe80::1]:8788".into(),
                    tracks: Vec::new(),
                },
            ],
        };
        let text = serde_json::to_string(&msg).unwrap();
        assert_eq!(msg, serde_json::from_str::<ServerMsg>(&text).unwrap());
    }

    #[test]
    fn an_empty_sharing_map_is_representable() {
        let msg = ServerMsg::Shares { peers: Vec::new() };
        let text = serde_json::to_string(&msg).unwrap();
        assert_eq!(text, r#"{"t":"shares","peers":[]}"#);
        assert_eq!(msg, serde_json::from_str::<ServerMsg>(&text).unwrap());
    }
}
