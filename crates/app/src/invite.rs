//! An invitation is a bearer credential. Only the fragment contains the room
//! and password, so neither the HTTP request nor a link preview includes them.
//! Public invitations can use the project page, which carries the relay origin
//! in the fragment as well. The page never sends credentials over HTTP.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use reqwest::Url;
use serde::Serialize;

use crate::link::{link_to, parse_link};

const PREFIX: &str = "ymsync://join/v1/";
const PAGE: &str = "https://mshivarev.github.io/ym-sync/invite/";
const INVALID: &str = "Недействительное приглашение в комнату";
const MAX_LEN: usize = 4096;

#[derive(Serialize)]
pub struct Invitation {
    pub relay: String,
    pub password: String,
}

fn valid(text: &str) -> bool {
    !text.trim().is_empty() && !text.chars().any(char::is_control)
}

fn origin(raw: &str) -> Result<String, &'static str> {
    let url = Url::parse(raw).map_err(|_| INVALID)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || url.port() == Some(0)
        || url.origin().ascii_serialization() != raw
    {
        return Err(INVALID);
    }
    Ok(raw.to_owned())
}

/// A bare relay uses the room from settings, just like session::start.
pub fn create(link: &str, fallback: &str, password: &str) -> Result<String, &'static str> {
    let parsed = parse_link(link);
    let room = parsed.room.as_deref().unwrap_or(fallback);
    let room = if room.trim().is_empty() { "home" } else { room };
    let url = Url::parse(&parsed.address).map_err(|_| INVALID)?;
    if !matches!(url.scheme(), "ws" | "wss")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !(url.path() == "/"
            || url
                .path()
                .strip_prefix("/r/")
                .is_some_and(|s| !s.contains('/')))
        || !valid(room)
        || room.len() > 64
        || !valid(password)
    {
        return Err(INVALID);
    }
    let base = origin(&url.origin().ascii_serialization().replacen("ws", "http", 1))?;
    let payload = format!("{}.{}", B64.encode(room), B64.encode(password.trim()));
    let invite = if url.scheme() == "wss"
        && url.host_str().is_some_and(|host| host.to_ascii_lowercase().ends_with(".ts.net"))
    {
        format!("{PAGE}#{}/{payload}", B64.encode(&base))
    } else {
        format!("{base}/invite#{payload}")
    };
    if invite.len() > MAX_LEN {
        return Err(INVALID);
    }
    Ok(invite)
}

fn decode(value: &str) -> Result<String, &'static str> {
    let bytes = B64.decode(value).map_err(|_| INVALID)?;
    String::from_utf8(bytes).map_err(|_| INVALID)
}

/// Accept the browser handoff and a web link pasted straight into the app.
/// Only the clean relay address can reach the WebSocket, logs or saved relay.
pub fn parse(value: &str) -> Result<Invitation, &'static str> {
    if value.len() > MAX_LEN + 512 {
        return Err(INVALID);
    }
    let (base, payload) = if let Some(path) = value.strip_prefix(PREFIX) {
        let (host, payload) = path.split_once('/').ok_or(INVALID)?;
        (origin(&decode(host)?)?, payload)
    } else if let Some(path) = value.strip_prefix(&format!("{PAGE}#")) {
        let (host, payload) = path.split_once('/').ok_or(INVALID)?;
        (origin(&decode(host)?)?, payload)
    } else {
        let (base, payload) = value.split_once("/invite#").ok_or(INVALID)?;
        (origin(base)?, payload)
    };
    let (room, password) = payload.split_once('.').ok_or(INVALID)?;
    let room = decode(room)?;
    let password = decode(password)?;
    if !valid(&room) || room.len() > 64 || !valid(&password) || password.trim() != password {
        return Err(INVALID);
    }
    let relay = link_to(&base.replacen("http", "ws", 1), &room);
    Ok(Invitation { relay, password })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_and_app_links_agree() {
        for host in [
            "ws://[::1]:8787",
            "https://cloud.example",
            "wss://pc.ts.net:8443",
        ] {
            let link = link_to(host, "Кино / 100% 🎵");
            let web = create(&link, "unused", "пароль#? /+%").unwrap();
            let deep = if let Some(payload) = web.strip_prefix(&format!("{PAGE}#")) {
                format!("{PREFIX}{payload}")
            } else {
                let (base, payload) = web.split_once("/invite#").unwrap();
                format!("{PREFIX}{}/{payload}", B64.encode(base))
            };
            for input in [&web, &deep] {
                let invite = parse(input).unwrap();
                assert_eq!(invite.relay, parse_link(&link).address);
                assert_eq!(invite.password, "пароль#? /+%");
                assert!(!invite.relay.contains('#'));
            }
        }
        assert_eq!(
            create("192.168.1.2:8787", "home", "abc").unwrap(),
            "http://192.168.1.2:8787/invite#aG9tZQ.YWJj"
        );
    }

    #[test]
    fn rejects_malformed_or_ambiguous_links() {
        for bad in [
            "https://x/r/home",
            "file://x/invite#YQ.YQ",
            "https://me@x/invite#YQ.YQ",
            "https://x/path/invite#YQ.YQ",
            "https://x/invite#YQ.",
            "https://x/invite#YQ.Cg",
            "https://x/invite#_w.YQ",
            "https://x/invite#YQ.YQ.extra",
            "ymsync://join/v2/a/YQ.YQ",
            "ymsync://join/v1/!!/YQ.YQ",
        ] {
            assert!(parse(bad).is_err());
        }
        assert!(create("ws://x", "home", "  ").is_err());
        assert!(create("ws://x", &"a".repeat(65), "abc").is_err());
    }
}
