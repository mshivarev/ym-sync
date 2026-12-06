//! A room in the cloud, with real players.
//!
//! Needs the worker running: `npx wrangler dev --port 8790` in `crates/cloud`,
//! then `YMSYNC_CLOUD=ws://127.0.0.1:8790 cargo test -p ymsync --test cloud --
//! --ignored`. Against a deployed worker, `YMSYNC_CLOUD=wss://….workers.dev`.

use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;
use ymsync::link::Link;
use ymsync_proto::{Command, Event, TrackRef};

const WAIT: Duration = Duration::from_secs(20);

fn cloud() -> String {
    std::env::var("YMSYNC_CLOUD").expect("YMSYNC_CLOUD")
}

fn track(id: &str) -> TrackRef {
    TrackRef {
        track_id: id.to_string(),
        album_id: None,
        album: None,
        title: format!("Трек {id}"),
        artist: "Исполнитель".to_string(),
        duration_ms: 180_000,
        cover_uri: None,
        added_by: None,
    }
}

async fn wait_for<T>(events: &mut UnboundedReceiver<Event>, what: &str, mut pick: impl FnMut(Event) -> Option<T>) -> T {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let event = tokio::time::timeout_at(deadline, events.recv())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
            .unwrap_or_else(|| panic!("the link died while waiting for {what}"));
        if let Some(found) = pick(event) {
            return found;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn two_players_share_a_room_in_the_cloud() {
    let url = cloud();
    // A room of its own per run: the cloud keeps rooms between runs.
    let room = format!("test-{}", std::process::id());
    let password = "cloud-secret";

    let (alice, mut alice_events) = Link::connect(&url, &room, password, "Алиса", Duration::from_secs(5))
        .await
        .expect("Алиса входит");
    assert!(alice.clock().offset_ms().is_some(), "the clock is set against the cloud");
    assert!(!alice.carries_files(), "the cloud does not pass tracks yet");

    let (_bob, mut bob_events) = Link::connect(&url, &room, password, "Боб", Duration::from_secs(5))
        .await
        .expect("Боб входит");

    // Алиса sees Боб arrive, by name.
    wait_for(&mut alice_events, "Боб in the roster", |event| match event {
        Event::Roster { peers } if peers.iter().any(|p| p.name == "Боб") => Some(()),
        _ => None,
    })
    .await;

    // What Алиса queues, Боб gets, marked as hers.
    assert!(alice.send_command(Command::SetQueue {
        tracks: vec![track("1"), track("2")],
        start: 0,
    }));
    let queue = wait_for(&mut bob_events, "the queue", |event| match event {
        Event::Queue { tracks, .. } if tracks.len() == 2 => Some(tracks),
        _ => None,
    })
    .await;
    assert_eq!(queue[0].added_by.as_deref(), Some("Алиса"));
    wait_for(&mut bob_events, "the room to play", |event| match event {
        Event::State(state) if state.track.as_ref().is_some_and(|t| t.track_id == "1") => Some(()),
        _ => None,
    })
    .await;

    // Knowing the room's address is not enough: a hello with the wrong
    // password at the right key is turned away.
    let address = ymsync::link::room_address(&url, &room, password);
    let wrong = Link::connect(&address, &room, "wrong", "Ева", Duration::from_secs(5)).await;
    let refused = format!("{:#}", wrong.err().expect("the wrong password got in"));
    assert!(refused.contains("unauthorized"), "{refused}");

    // Another group with the same room name lands in a room of its own.
    let (_other, mut other_events) = Link::connect(&url, &room, "their-own-secret", "Чужой", Duration::from_secs(5))
        .await
        .expect("another group's room");
    let roster = wait_for(&mut other_events, "their roster", |event| match event {
        Event::Roster { peers } => Some(peers),
        _ => None,
    })
    .await;
    assert_eq!(roster.len(), 1, "a different password is a different room: {roster:?}");
}

/// The cloud's own clock moves the room on: a short track ends into the next
/// with nobody pressing anything.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn a_track_ends_into_the_next_in_the_cloud() {
    let url = cloud();
    let room = format!("tick-{}", std::process::id());
    let (alice, mut events) = Link::connect(&url, &room, "tick-secret", "Алиса", Duration::from_secs(5))
        .await
        .expect("join");
    let short = |id: &str| TrackRef { duration_ms: 1_500, ..track(id) };
    assert!(alice.send_command(Command::SetQueue {
        tracks: vec![short("a"), short("b")],
        start: 0,
    }));
    let started = std::time::Instant::now();
    wait_for(&mut events, "the second track", |event| match event {
        Event::State(state) => {
            // Say the track is loaded, as the engine would, so the room does
            // not wait for us.
            if let Some(barrier) = state.waiting {
                let _ = alice.report_ready(barrier);
            }
            (state.index == 1 && state.track.as_ref().is_some_and(|t| t.track_id == "b")).then_some(())
        }
        _ => None,
    })
    .await;
    let took = started.elapsed();
    assert!(took >= Duration::from_millis(1_400), "moved on too soon: {took:?}");
    assert!(took < Duration::from_secs(6), "moved on too late: {took:?}");
}
