//! Putting a ym-sync cloud server on somebody's own Cloudflare account.
//!
//! What the person does by hand is only what Cloudflare will not let a program
//! do: make an account, and make an API token from the «Edit Cloudflare
//! Workers» template. With the token, this module does the rest the way
//! `wrangler deploy` would: finds the account, gives it a `workers.dev` name
//! if it has none, uploads the worker with its Durable Object, switches its
//! address on and waits for the certificate.
//!
//! The worker itself — `crates/cloud`, built to `crates/cloud/dist` — is handed
//! in as bytes by the front end, so a build without this feature carries none
//! of it.

use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use reqwest::multipart::{Form, Part};
use serde::Serialize;
use serde_json::{Value, json};

const API: &str = "https://api.cloudflare.com/client/v4";

/// The worker's name on the account; it is also the first part of its address.
pub const SCRIPT: &str = "ymsync";

/// The date the worker is written against; see `crates/cloud/wrangler.toml`.
const COMPATIBILITY_DATE: &str = "2026-11-01";

/// The Durable Object migration the worker needs once; see `wrangler.toml`.
const MIGRATION_TAG: &str = "v1";

/// Where Cloudflare's own pages are, for the steps a person takes.
pub const SIGN_UP_URL: &str = "https://dash.cloudflare.com/sign-up";
pub const TOKENS_URL: &str = "https://dash.cloudflare.com/profile/api-tokens";

/// The built worker: its JavaScript module and its WebAssembly.
pub struct Worker<'a> {
    pub module: &'a [u8],
    pub wasm: &'a [u8],
}

/// How putting the server up is going.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DeployState {
    Checking,
    Uploading,
    /// The address exists; Cloudflare is still issuing its certificate.
    Waiting { url: String },
    Done { url: String },
    Failed { message: String },
}

/// Puts the server up on the token's account and answers with its address.
pub async fn deploy(token: &str, worker: Worker<'_>, report: impl Fn(DeployState)) -> Result<String> {
    deploy_as(token, SCRIPT, worker, &report).await
}

/// [`deploy`] under another script name, for trying it out without touching
/// the real one.
pub async fn deploy_as(token: &str, script: &str, worker: Worker<'_>, report: &impl Fn(DeployState)) -> Result<String> {
    let token = token.trim();
    if token.is_empty() {
        bail!("вставьте токен Cloudflare");
    }
    let http = crate::api::client_builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(120))
        .build()
        .context("HTTP-клиент")?;
    let api = Api { http: &http, token };

    report(DeployState::Checking);
    let account = api.account().await?;
    let subdomain = api.subdomain(&account).await?;

    report(DeployState::Uploading);
    let fresh = api.migration_tag(&account, script).await?.as_deref() != Some(MIGRATION_TAG);
    api.upload(&account, script, &worker, fresh).await?;
    api.call(
        reqwest::Method::POST,
        &format!("/accounts/{account}/workers/scripts/{script}/subdomain"),
        Some(json!({ "enabled": true, "previews_enabled": false })),
    )
    .await
    .context("не удалось включить адрес на workers.dev")?;

    let url = format!("https://{script}.{subdomain}.workers.dev");
    report(DeployState::Waiting { url: url.clone() });
    wait_until_up(&url).await?;
    report(DeployState::Done { url: url.clone() });
    Ok(url)
}

/// Removes a worker this module put up. Used to tidy away a trial run.
pub async fn remove(token: &str, script: &str) -> Result<()> {
    let http = crate::api::client_builder().build()?;
    let api = Api { http: &http, token: token.trim() };
    let account = api.account().await?;
    api.call(
        reqwest::Method::DELETE,
        &format!("/accounts/{account}/workers/scripts/{script}?force=true"),
        None,
    )
    .await
    .map(|_| ())
}

/// A new `workers.dev` address answers only once its certificate is out —
/// usually in seconds, sometimes a few minutes.
async fn wait_until_up(url: &str) -> Result<()> {
    let http = crate::api::client_builder()
        .timeout(Duration::from_secs(10))
        .build()?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(300);
    loop {
        if let Ok(response) = http.get(url).send().await
            && response.status().is_success()
        {
            return Ok(());
        }
        if tokio::time::Instant::now() >= deadline {
            bail!("сервер загружен, но {url} пока не отвечает — Cloudflare ещё выпускает сертификат; попробуйте через несколько минут");
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

struct Api<'a> {
    http: &'a reqwest::Client,
    token: &'a str,
}

impl Api<'_> {
    /// One API call; Cloudflare's own error message on failure.
    async fn call(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value> {
        let mut request = self.http.request(method, format!("{API}{path}")).bearer_auth(self.token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.context("Cloudflare не ответил")?;
        read(response).await
    }

    /// The account the token works on.
    async fn account(&self) -> Result<String> {
        let accounts = self
            .call(reqwest::Method::GET, "/accounts?per_page=5", None)
            .await
            .map_err(|err| anyhow!("токен не подошёл: {err:#}"))?;
        accounts["result"][0]["id"]
            .as_str()
            .map(str::to_string)
            .context("токен не даёт доступа ни к одному аккаунту — создайте его по шаблону «Edit Cloudflare Workers»")
    }

    /// The account's `workers.dev` name, made up and taken if it has none.
    async fn subdomain(&self, account: &str) -> Result<String> {
        let path = format!("/accounts/{account}/workers/subdomain");
        if let Ok(found) = self.call(reqwest::Method::GET, &path, None).await
            && let Some(name) = found["result"]["subdomain"].as_str().filter(|name| !name.is_empty())
        {
            return Ok(name.to_string());
        }
        let mut last = None;
        for _ in 0..5 {
            let name = format!("ymsync-{}", random_suffix());
            match self
                .call(reqwest::Method::PUT, &path, Some(json!({ "subdomain": name })))
                .await
            {
                Ok(_) => return Ok(name),
                Err(err) => last = Some(err),
            }
        }
        Err(last.unwrap_or_else(|| anyhow!("не вышло")).context("не удалось завести адрес на workers.dev"))
    }

    /// Which Durable Object migration the worker already has, if it exists.
    /// Read off the account's list of workers, as `wrangler` does: a worker's
    /// own settings do not carry it.
    async fn migration_tag(&self, account: &str, script: &str) -> Result<Option<String>> {
        let list = self
            .call(reqwest::Method::GET, &format!("/accounts/{account}/workers/scripts"), None)
            .await
            .context("не удалось прочитать список серверов на аккаунте")?;
        Ok(list["result"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|entry| entry["id"].as_str() == Some(script))
            .and_then(|entry| entry["migration_tag"].as_str())
            .filter(|tag| !tag.is_empty())
            .map(str::to_string))
    }

    async fn upload(&self, account: &str, script: &str, worker: &Worker<'_>, fresh: bool) -> Result<()> {
        let mut metadata = json!({
            "main_module": "index.js",
            "compatibility_date": COMPATIBILITY_DATE,
            "bindings": [
                { "type": "durable_object_namespace", "name": "ROOMS", "class_name": "RoomObject" }
            ],
        });
        // The free plan's Durable Objects keep their data in SQLite; the class
        // is declared once, on the first upload.
        if fresh {
            metadata["migrations"] = json!({
                "new_tag": MIGRATION_TAG,
                "new_sqlite_classes": ["RoomObject"],
            });
        }
        let form = Form::new()
            .part(
                "metadata",
                Part::text(metadata.to_string()).mime_str("application/json")?,
            )
            .part(
                "index.js",
                Part::bytes(worker.module.to_vec())
                    .file_name("index.js")
                    .mime_str("application/javascript+module")?,
            )
            .part(
                "index_bg.wasm",
                Part::bytes(worker.wasm.to_vec())
                    .file_name("index_bg.wasm")
                    .mime_str("application/wasm")?,
            );
        let response = self
            .http
            .put(format!("{API}/accounts/{account}/workers/scripts/{script}"))
            .bearer_auth(self.token)
            .multipart(form)
            .send()
            .await
            .context("не удалось загрузить сервер в Cloudflare")?;
        read(response).await.context("Cloudflare не принял сервер")?;
        Ok(())
    }
}

async fn read(response: reqwest::Response) -> Result<Value> {
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if status.is_success() && body["success"].as_bool().unwrap_or(true) {
        return Ok(body);
    }
    let said: Vec<String> = body["errors"]
        .as_array()
        .map(|errors| {
            errors
                .iter()
                .filter_map(|error| error["message"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if said.is_empty() {
        bail!("HTTP {status}")
    }
    bail!("{} (HTTP {status})", said.join("; "))
}

fn random_suffix() -> String {
    use sha2::Digest;
    let seed = format!("{}:{}", ymsync_proto::unix_ms(), std::process::id());
    hex::encode(&sha2::Sha256::digest(seed.as_bytes())[..3])
}
