//! A room in the cloud, with real players.
//!
//! Needs the worker running: `npx wrangler dev --port 8790` in `crates/cloud`,
//! then `YMSYNC_CLOUD=http://127.0.0.1:8790 cargo test -p ymsync --test cloud
//! -- --ignored`. Against a deployed worker, `YMSYNC_CLOUD=https://….workers.dev`.

use std::time::Duration;

use bytes::Bytes;
use tokio::sync::mpsc::UnboundedReceiver;
use ymsync::link::{Link, link_to, parse_link};
use ymsync::share;
use ymsync_proto::{Command, Event, TrackRef};

const WAIT: Duration = Duration::from_secs(30);
const PROBE: Duration = Duration::from_secs(5);

/// A link to a room of its own for this run: the cloud keeps rooms, and their
/// passwords, between runs.
fn room_link(what: &str) -> (String, String) {
    let base = std::env::var("YMSYNC_CLOUD").expect("YMSYNC_CLOUD");
    let id = format!("{what}{}{}", std::process::id(), ymsync_proto::unix_ms() % 1_000_000);
    (link_to(&base, &id), id)
}

async fn join(link: &str, room: &str, password: &str, name: &str) -> anyhow::Result<(Link, UnboundedReceiver<Event>)> {
    Link::connect(&parse_link(link).address, room, password, name, PROBE).await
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
    let (link, room) = room_link("t");
    let password = "cloud-secret";

    // Whoever comes first sets the password.
    let (alice, mut alice_events) = join(&link, &room, password, "Алиса").await.expect("Алиса входит");
    assert!(alice.clock().offset_ms().is_some(), "the clock is set against the cloud");
    assert!(alice.carries_files(), "the cloud passes tracks");

    let (_bob, mut bob_events) = join(&link, &room, password, "Боб").await.expect("Боб входит");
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

    // The wrong password is told so, rather than shown an empty room.
    let wrong = join(&link, &room, "wrong", "Ева").await;
    let refused = format!("{:#}", wrong.err().expect("the wrong password got in"));
    assert!(refused.contains("неверный пароль"), "{refused}");

    // A link and a room name that disagree are refused too.
    let mismatched = join(&link, "some-other-room", password, "Ева").await;
    assert!(mismatched.is_err());
}

/// The cloud's own clock moves the room on: a short track ends into the next
/// with nobody pressing anything.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn a_track_ends_into_the_next_in_the_cloud() {
    let (link, room) = room_link("k");
    let (alice, mut events) = join(&link, &room, "tick-secret", "Алиса").await.expect("join");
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

/// A track that only one listener has — not from Yandex at all — reaches
/// another through the room in the cloud.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn a_track_travels_through_the_cloud_room() {
    let (link, room) = room_link("c");
    let password = "carry-secret";
    let address = parse_link(&link).address;

    let (owner, mut owner_events) = join(&link, &room, password, "owner").await.expect("owner");
    let data = Bytes::from((0..2_000_000u32).map(|i| (i % 251) as u8).collect::<Vec<u8>>());
    let sent = data.clone();
    let upload_to = address.clone();
    tokio::spawn(async move {
        while let Some(event) = owner_events.recv().await {
            if let Event::Upload { request, track_id } = event {
                let answer = if track_id == "local_abc" {
                    Ok((sent.clone(), ymsync::cache::digest_of(&sent)))
                } else {
                    Err("нет такого трека".to_string())
                };
                let upload_to = upload_to.clone();
                tokio::spawn(async move {
                    share::upload_to_relay(&upload_to, password, request, answer).await.expect("upload");
                });
            }
        }
    });

    let (_asker, _asker_events) = join(&link, &room, password, "asker").await.expect("asker");
    let http = share::client().unwrap();
    let via = format!("{}/via/{}", share::relay_http(&address), owner.you());
    let got = tokio::time::timeout(WAIT, share::fetch_from_peer(&http, &via, password, "local_abc"))
        .await
        .expect("in time")
        .expect("the track arrives");
    assert_eq!(got, data, "byte for byte");

    let refused = share::fetch_from_peer(&http, &via, "wrong", "local_abc").await;
    assert!(format!("{:#}", refused.unwrap_err()).contains("401"));
}

/// A listener stays in a cloud room for as long as it likes: the clock
/// answers keep coming, so the link never falls silent and is never given up.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn a_listener_stays_in_the_cloud_room() {
    let (link, room) = room_link("s");
    let (alice, mut events) = join(&link, &room, "stay-secret", "Алиса").await.expect("join");
    let started = std::time::Instant::now();
    let mut last_rtt = None;
    while started.elapsed() < Duration::from_secs(60) {
        match tokio::time::timeout(Duration::from_secs(1), events.recv()).await {
            Ok(None) => panic!("the link died after {:?}", started.elapsed()),
            _ => {}
        }
        if let Some(rtt) = alice.clock().rtt_ms()
            && last_rtt != Some(rtt)
        {
            println!("{:>5.1}s rtt {rtt} ms", started.elapsed().as_secs_f32());
            last_rtt = Some(rtt);
        }
    }
}
