//! Putting a cloud server up through the Cloudflare API, for real.
//!
//! `YMSYNC_CF_TOKEN=… cargo test -p ymsync --test cloudflare -- --ignored
//! --nocapture` deploys `crates/cloud/dist` as `ymsync-apptest`, proves a room
//! works on it, and removes it again.

use ymsync::cloudflare::{DeployState, Worker, deploy_as, remove};

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn a_server_goes_up_on_the_account_and_serves_a_room() {
    let token = std::env::var("YMSYNC_CF_TOKEN").expect("YMSYNC_CF_TOKEN");
    let worker = Worker {
        module: include_bytes!("../../cloud/dist/index.js"),
        wasm: include_bytes!("../../cloud/dist/index_bg.wasm"),
    };
    let url = deploy_as(&token, "ymsync-apptest", worker, &|state: DeployState| println!("{state:?}"))
        .await
        .expect("deployed");
    println!("up at {url}");

    // A room on it, end to end.
    let link = ymsync::link::link_to(&url, "apptest");
    let (link_a, _events) = ymsync::link::Link::connect(
        &ymsync::link::parse_link(&link).address,
        "apptest",
        "apptest-secret",
        "test",
        std::time::Duration::from_secs(5),
    )
    .await
    .expect("a room on the new server");
    assert!(link_a.carries_files());
    drop(link_a);

    // Putting it up again updates it: the migration is not repeated.
    let worker = Worker {
        module: include_bytes!("../../cloud/dist/index.js"),
        wasm: include_bytes!("../../cloud/dist/index_bg.wasm"),
    };
    let again = deploy_as(&token, "ymsync-apptest", worker, &|_| {}).await.expect("updated");
    assert_eq!(again, url);

    remove(&token, "ymsync-apptest").await.expect("removed");
}
