use crate::{
    credentials::OrgCredentials,
    error::{AppError, Result},
    models::{Org, OrgType},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::Utc;
use rand::{distributions::Alphanumeric, Rng};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    time::timeout,
};
use url::Url;
use uuid::Uuid;

const CALLBACK_PATH: &str = "/oauth/callback";
const CALLBACK_PORT: u16 = 1717;

#[derive(Debug, Deserialize)]
pub struct ConnectOrgInput {
    pub name: String,
    pub login_url: String,
    pub client_id: String,
    pub org_type: OrgType,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    instance_url: String,
    id: String,
    expires_in: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct Identity {
    username: String,
}

pub async fn connect(input: ConnectOrgInput) -> Result<(Org, OrgCredentials)> {
    validate_login_url(&input.login_url)?;
    if input.name.trim().is_empty() || input.client_id.trim().is_empty() {
        return Err(AppError::Validation(
            "Org name and connected app client ID are required".into(),
        ));
    }
    let listener = TcpListener::bind(("127.0.0.1", CALLBACK_PORT)).await.map_err(|error| {
        AppError::Validation(format!("Cannot listen on OAuth callback port {CALLBACK_PORT}: {error}. Close the other Relay sign-in and try again."))
    })?;
    let redirect_uri = format!("http://127.0.0.1:{CALLBACK_PORT}{CALLBACK_PATH}");
    let state: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(48)
        .map(char::from)
        .collect();
    let verifier: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(96)
        .map(char::from)
        .collect();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut authorization = Url::parse(&format!(
        "{}/services/oauth2/authorize",
        input.login_url.trim_end_matches('/')
    ))?;
    authorization
        .query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", input.client_id.trim())
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("scope", "api refresh_token offline_access")
        .append_pair("state", &state)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    webbrowser::open(authorization.as_str())
        .map_err(|error| AppError::Internal(format!("Could not open the browser: {error}")))?;

    let callback = timeout(
        Duration::from_secs(180),
        wait_for_callback(listener, &state),
    )
    .await
    .map_err(|_| AppError::Validation("OAuth sign-in timed out after 3 minutes".into()))??;
    let client = reqwest::Client::new();
    let response = client
        .post(format!(
            "{}/services/oauth2/token",
            input.login_url.trim_end_matches('/')
        ))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", callback.as_str()),
            ("client_id", input.client_id.trim()),
            ("redirect_uri", redirect_uri.as_str()),
            ("code_verifier", verifier.as_str()),
        ])
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(AppError::Salesforce(format!(
            "OAuth token exchange failed: {}",
            response.text().await.unwrap_or_default()
        )));
    }
    let token: TokenResponse = response.json().await?;
    let identity: Identity = client
        .get(&token.id)
        .bearer_auth(&token.access_token)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let now = Utc::now();
    let org = Org {
        id: Uuid::new_v4().to_string(),
        name: input.name.trim().into(),
        alias: format!("relay-{}", &Uuid::new_v4().simple().to_string()[..12]),
        instance_url: token.instance_url.trim_end_matches('/').into(),
        username: identity.username,
        org_type: input.org_type,
        oauth_client_id: input.client_id.trim().into(),
        token_expires_at: Some(now + chrono::Duration::seconds(token.expires_in.unwrap_or(7200))),
        created_at: now,
        last_used_at: Some(now),
    };
    Ok((
        org,
        OrgCredentials {
            access_token: token.access_token,
            refresh_token: token.refresh_token,
        },
    ))
}

async fn wait_for_callback(listener: TcpListener, expected_state: &str) -> Result<String> {
    let (mut stream, _) = listener.accept().await?;
    let mut buffer = vec![0_u8; 8192];
    let bytes = stream.read(&mut buffer).await?;
    let request = String::from_utf8_lossy(&buffer[..bytes]);
    let target = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .ok_or_else(|| AppError::Validation("Invalid OAuth callback".into()))?;
    let callback = Url::parse(&format!("http://127.0.0.1:{CALLBACK_PORT}{target}"))?;
    let parameters: std::collections::HashMap<_, _> = callback.query_pairs().into_owned().collect();
    let returned_state = parameters
        .get("state")
        .map(String::as_str)
        .unwrap_or_default();
    let code = parameters.get("code").cloned();
    let error = parameters
        .get("error_description")
        .or_else(|| parameters.get("error"))
        .cloned();
    let html = if returned_state == expected_state && code.is_some() {
        "<!doctype html><title>Relay connected</title><style>body{font:16px system-ui;background:#f6f7fb;color:#172033;display:grid;place-items:center;height:100vh}main{background:white;padding:40px;border-radius:16px}h1{color:#147d64}</style><main><h1>Salesforce connected</h1><p>You can return to Relay.</p></main>"
    } else {
        "<!doctype html><title>Relay sign-in failed</title><main><h1>Sign-in could not be completed</h1><p>Return to Relay and try again.</p></main>"
    };
    stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", html.len(), html).as_bytes()).await?;
    stream.shutdown().await?;
    if returned_state != expected_state {
        return Err(AppError::Validation(
            "OAuth state mismatch; the callback was rejected".into(),
        ));
    }
    code.ok_or_else(|| {
        AppError::Validation(
            error.unwrap_or_else(|| "Salesforce did not return an authorization code".into()),
        )
    })
}

fn validate_login_url(value: &str) -> Result<()> {
    let url = Url::parse(value)
        .map_err(|_| AppError::Validation("Enter a valid Salesforce login URL".into()))?;
    let localhost = matches!(url.host_str(), Some("localhost") | Some("127.0.0.1"));
    if url.scheme() != "https" && !localhost {
        return Err(AppError::Validation(
            "Salesforce login URLs must use HTTPS".into(),
        ));
    }
    Ok(())
}
