//! A track passed from one peer to another through the relay.
//!
//! This is what a room reached over the internet relies on: its peers share no
//! network, so a neighbour's file server is out of reach, and the relay — the
//! one thing everybody can reach — carries the track instead. Real relay, real
//! links, real HTTP; only loopback.

use std::time::Duration;

use bytes::Bytes;
use tokio::sync::mpsc::UnboundedReceiver;
use ymsync::link::Link;
use ymsync::share;
use ymsync_proto::Event;

const TOKEN: &str = "carry-token";
const ROOM: &str = "carry-room";
const WAIT: Duration = Duration::from_secs(20);

async fn join(url: &str, name: &str) -> (Link, UnboundedReceiver<Event>) {
    Link::connect(url, ROOM, TOKEN, name, Duration::from_secs(5))
        .await
        .expect("connect")
}

/// Answers every request for `track` with `data`, as the engine would.
fn serve(mut events: UnboundedReceiver<Event>, relay: String, track: &'static str, data: Bytes) {
    tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            if let Event::Upload { request, track_id } = event {
                let answer = if track_id == track {
                    Ok((data.clone(), ymsync::cache::digest_of(&data)))
                } else {
                    Err("нет такого трека".to_string())
                };
                let relay = relay.clone();
                tokio::spawn(async move {
                    share::upload_to_relay(&relay, TOKEN, request, answer).await.expect("upload");
                });
            }
        }
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn a_track_travels_through_the_relay() {
    let relay = ymsync_relay::bind("127.0.0.1:0", TOKEN).await.expect("bind");
    let url = format!("ws://{}", relay.local_addr());

    let (owner, owner_events) = join(&url, "owner").await;
    assert!(owner.carries_files(), "this relay says it passes tracks");
    // Two megabytes of not-quite-silence: many pieces, and a digest that would
    // catch one out of place.
    let data = Bytes::from((0..2_000_000u32).map(|i| (i % 251) as u8).collect::<Vec<u8>>());
    serve(owner_events, url.clone(), "local_abc", data.clone());

    let (asker, _asker_events) = join(&url, "asker").await;
    let http = share::client().unwrap();
    let via = format!("{}/via/{}", share::relay_http(&url), owner.you());

    let got = tokio::time::timeout(WAIT, share::fetch_from_peer(&http, &via, TOKEN, "local_abc"))
        .await
        .expect("in time")
        .expect("the track arrives");
    assert_eq!(got, data, "byte for byte");

    // What the owner does not have is a clean refusal, not a hang.
    let missing = tokio::time::timeout(WAIT, share::fetch_from_peer(&http, &via, TOKEN, "local_zzz"))
        .await
        .expect("in time");
    assert!(missing.is_err());

    // The room's secret is required, as on a peer's own file server.
    let refused = share::fetch_from_peer(&http, &via, "wrong", "local_abc").await;
    assert!(format!("{:#}", refused.unwrap_err()).contains("401"));

    // Nobody by that number: not found.
    let nobody = format!("{}/via/9999", share::relay_http(&url));
    let absent = share::fetch_from_peer(&http, &nobody, TOKEN, "local_abc").await;
    assert!(format!("{:#}", absent.unwrap_err()).contains("404"));

    // Players still join the same port as before.
    let (_late, _late_events) = join(&url, "late").await;
    drop(asker);
}
