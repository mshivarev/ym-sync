//! Funnel names also have a private MagicDNS address. Public room links must
//! remain reachable when another VPN makes that private route unavailable.
use anyhow::{Context, Result, bail};
use reqwest::{
    Url,
    dns::{Addrs, Name, Resolve, Resolving},
};
use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use tokio::net::TcpStream;
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, tungstenite::handshake::client::Response,
};

fn funnel_host(host: &str) -> bool {
    host.to_ascii_lowercase()
        .trim_end_matches('.')
        .ends_with(".ts.net")
}

async fn public_addresses(host: &str) -> Result<Vec<SocketAddr>> {
    let http = crate::api::client_builder()
        .timeout(Duration::from_secs(3))
        .build()?;
    for endpoint in [
        "https://dns.google/resolve",
        "https://cloudflare-dns.com/dns-query",
    ] {
        let response = async {
            http.get(endpoint)
                .query(&[("name", host), ("type", "A")])
                .header("accept", "application/dns-json")
                .send()
                .await?
                .error_for_status()?
                .json::<serde_json::Value>()
                .await
        }
        .await;
        if let Ok(value) = response {
            let addresses: Vec<_> = value["Answer"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|answer| answer["type"] == 1)
                .filter_map(|answer| answer["data"].as_str()?.parse::<IpAddr>().ok())
                .map(|ip| SocketAddr::new(ip, 0))
                .collect();
            if !addresses.is_empty() {
                return Ok(addresses);
            }
        }
    }
    bail!("public DNS did not resolve the Funnel host")
}

pub(crate) async fn connect(
    address: &str,
) -> Result<(WebSocketStream<MaybeTlsStream<TcpStream>>, Response)> {
    let url = Url::parse(address)?;
    if url.scheme() == "wss"
        && let Some(host) = url.host_str().filter(|host| funnel_host(host))
    {
        if let Ok(addresses) = public_addresses(host).await {
            let port = url.port().unwrap_or(443);
            for mut endpoint in addresses {
                endpoint.set_port(port);
                let attempt = async {
                    let stream = TcpStream::connect(endpoint).await?;
                    stream.set_nodelay(true)?;
                    // Use the original hostname for SNI, Host and certificate
                    // verification. Only the TCP destination changes.
                    tokio_tungstenite::client_async_tls(address, stream)
                        .await
                        .context("Funnel TLS/WebSocket handshake")
                };
                if let Ok(Ok(connection)) =
                    tokio::time::timeout(Duration::from_secs(3), attempt).await
                {
                    return Ok(connection);
                }
            }
        }
    }
    tokio_tungstenite::connect_async(address)
        .await
        .context("relay connection")
}

/// File transfers through a room use the same public DNS as its WebSocket.
pub(crate) struct RoomDns;
impl Resolve for RoomDns {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            if funnel_host(name.as_str()) {
                if let Ok(addresses) = public_addresses(name.as_str()).await {
                    return Ok(Box::new(addresses.into_iter()) as Addrs);
                }
            }
            let addresses = tokio::net::lookup_host((name.as_str(), 0)).await?;
            Ok(Box::new(addresses.collect::<Vec<_>>().into_iter()) as Addrs)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tailnet_domains_use_public_dns() {
        assert!(funnel_host("desk.tail123.ts.net"));
        assert!(funnel_host("DESK.TAIL123.TS.NET."));
        assert!(!funnel_host("ts.net.attacker.example"));
        assert!(!funnel_host("192.168.1.1"));
    }

    #[tokio::test]
    #[ignore = "requires an available Funnel room and ROOM_TEST_URL / ROOM_TEST_TOKEN"]
    async fn live_funnel_survives_private_dns_with_vpn() {
        let url = std::env::var("ROOM_TEST_URL").unwrap();
        let token = std::env::var("ROOM_TEST_TOKEN").unwrap();
        let room = crate::link::parse_link(&url).room.unwrap();
        let (link, mut events) = crate::link::Link::connect(
            &url,
            &room,
            &token,
            "VPN connectivity test",
            Duration::from_secs(2),
        )
        .await
        .expect("join Funnel through public DNS");
        tokio::time::sleep(Duration::from_secs(20)).await;
        while let Ok(_) = events.try_recv() {}
        assert!(!events.is_closed(), "room connection dropped");
        assert!(link.clock().rtt_ms().is_some(), "clock probes failed");
    }
}
