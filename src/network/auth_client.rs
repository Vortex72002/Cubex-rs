use crate::identity::LocalIdentity;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::fmt;

pub const DEFAULT_AUTH_URL: &str = "https://cubex-auth.vortex72002.workers.dev";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CubexToken {
    pub username: String,
    pub pubkey: String,
    pub hw_hash: String,
    pub exp: u64,
    pub auth_sig: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    UsernameClaimed(String),
    Banned(String),
    Network(String),
    InvalidResponse(String),
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UsernameClaimed(msg)
            | Self::Banned(msg)
            | Self::Network(msg)
            | Self::InvalidResponse(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for AuthError {}

pub fn cubex_token_signing_bytes(
    username: &str,
    pubkey: &str,
    hw_hash: &str,
    exp: u64,
) -> Vec<u8> {
    format!(
        "cubex-token-v1|{}|{}|{}|{}",
        username.trim().to_ascii_lowercase(),
        pubkey.trim().to_ascii_lowercase(),
        hw_hash.trim().to_ascii_lowercase(),
        exp
    )
    .into_bytes()
}

pub fn verify_cubex_token_offline(
    token: &CubexToken,
    auth_pubkey_hex: &str,
    now_unix: u64,
) -> Result<(), String> {
    if token.exp <= now_unix {
        return Err("CubexToken expired".into());
    }
    let pk_bytes = hex::decode(auth_pubkey_hex.trim())
        .map_err(|_| "Invalid auth public key hex".to_string())?;
    let pk_arr: [u8; 32] = pk_bytes
        .try_into()
        .map_err(|_| "Auth public key must be 32 bytes".to_string())?;
    let vk = VerifyingKey::from_bytes(&pk_arr)
        .map_err(|_| "Malformed Ed25519 auth public key".to_string())?;
    let sig_bytes =
        hex::decode(token.auth_sig.trim()).map_err(|_| "Invalid auth_sig hex".to_string())?;
    let sig = Signature::from_slice(&sig_bytes)
        .map_err(|_| "auth_sig must be 64 bytes".to_string())?;
    let payload =
        cubex_token_signing_bytes(&token.username, &token.pubkey, &token.hw_hash, token.exp);
    vk.verify_strict(&payload, &sig)
        .map_err(|_| "CubexToken signature verification failed".to_string())
}

#[derive(Deserialize)]
struct ChallengeReply {
    challenge_nonce: String,
}

#[derive(Deserialize)]
struct AuthReplyEnvelope {
    token: Option<CubexToken>,
    username: Option<String>,
    pubkey: Option<String>,
    hw_hash: Option<String>,
    exp: Option<u64>,
    auth_sig: Option<String>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct RoomResolveReply {
    server_endpoint: Option<String>,
    error: Option<String>,
}

fn parse_auth_outcome(status: u16, body: &str) -> Result<CubexToken, AuthError> {
    let parsed: AuthReplyEnvelope = serde_json::from_str(body)
        .map_err(|e| AuthError::InvalidResponse(format!("Malformed auth reply: {e}")))?;
    if status == 409 {
        return Err(AuthError::UsernameClaimed(
            parsed
                .error
                .unwrap_or_else(|| "Username already claimed by another player".into()),
        ));
    }
    if status == 403 {
        return Err(AuthError::Banned(
            parsed.error.unwrap_or_else(|| "Account banned by Cubex-Auth".into()),
        ));
    }
    if !(200..300).contains(&status) {
        return Err(AuthError::Network(
            parsed
                .error
                .unwrap_or_else(|| format!("Auth server returned HTTP {status}")),
        ));
    }
    if let Some(tok) = parsed.token {
        return Ok(tok);
    }
    match (
        parsed.username,
        parsed.pubkey,
        parsed.hw_hash,
        parsed.exp,
        parsed.auth_sig,
    ) {
        (Some(username), Some(pubkey), Some(hw_hash), Some(exp), Some(auth_sig)) => Ok(CubexToken {
            username,
            pubkey,
            hw_hash,
            exp,
            auth_sig,
        }),
        _ => Err(AuthError::InvalidResponse(
            "Auth response missing signed CubexToken fields".into(),
        )),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn authenticate_sync(
    auth_url: &str,
    display_username: &str,
    id: &LocalIdentity,
) -> Result<CubexToken, AuthError> {
    use std::time::Duration;

    let base = auth_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err(AuthError::Network("Missing Auth Server URL".into()));
    }
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(6)))
        .build();
    let agent: ureq::Agent = config.into();

    let ch_url = format!("{base}/v1/challenge");
    let ch_resp = agent
        .post(&ch_url)
        .header("content-type", "application/json")
        .send("{}")
        .map_err(|e| AuthError::Network(format!("Auth challenge request failed: {e}")))?;
    let ch_status = ch_resp.status().as_u16();
    let ch_body = ch_resp
        .into_body()
        .read_to_string()
        .map_err(|e| AuthError::InvalidResponse(format!("Failed reading challenge body: {e}")))?;
    if !(200..300).contains(&ch_status) {
        return Err(AuthError::Network(format!(
            "Challenge endpoint returned HTTP {ch_status}"
        )));
    }
    let ch_parsed: ChallengeReply = serde_json::from_str(&ch_body)
        .map_err(|e| AuthError::InvalidResponse(format!("Invalid challenge JSON: {e}")))?;

    let signature = id.sign_challenge(display_username, &ch_parsed.challenge_nonce);
    let auth_req = serde_json::json!({
        "display_username": display_username.trim(),
        "player_pubkey": id.public_key_hex,
        "hw_hash": id.hw_hash,
        "challenge_nonce": ch_parsed.challenge_nonce,
        "signature": signature,
    });
    let auth_endpoint = format!("{base}/v1/authenticate");
    let auth_resp = agent
        .post(&auth_endpoint)
        .header("content-type", "application/json")
        .send(auth_req.to_string())
        .map_err(|e| AuthError::Network(format!("Auth login request failed: {e}")))?;
    let auth_status = auth_resp.status().as_u16();
    let auth_body = auth_resp
        .into_body()
        .read_to_string()
        .map_err(|e| AuthError::InvalidResponse(format!("Failed reading auth response: {e}")))?;
    parse_auth_outcome(auth_status, &auth_body)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn resolve_room_sync(auth_url: &str, room_code: &str) -> Result<String, AuthError> {
    use std::time::Duration;

    let base = auth_url.trim().trim_end_matches('/');
    let clean_code = room_code
        .trim()
        .to_ascii_uppercase()
        .strip_prefix("CBX-")
        .unwrap_or(room_code.trim())
        .to_ascii_uppercase();
    let url = format!("{base}/v1/rooms/{clean_code}");
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(5)))
        .build();
    let agent: ureq::Agent = config.into();
    let resp = agent
        .get(&url)
        .call()
        .map_err(|e| AuthError::Network(format!("Room lookup failed: {e}")))?;
    let status = resp.status().as_u16();
    let body = resp
        .into_body()
        .read_to_string()
        .map_err(|e| AuthError::InvalidResponse(format!("Room body read failed: {e}")))?;
    let parsed: RoomResolveReply = serde_json::from_str(&body)
        .map_err(|e| AuthError::InvalidResponse(format!("Invalid room JSON: {e}")))?;
    if !(200..300).contains(&status) {
        return Err(AuthError::Network(
            parsed
                .error
                .unwrap_or_else(|| format!("Room CBX-{clean_code} not found (HTTP {status})")),
        ));
    }
    parsed
        .server_endpoint
        .ok_or_else(|| AuthError::InvalidResponse("Room lookup missing server_endpoint".into()))
}

#[cfg(target_arch = "wasm32")]
async fn web_fetch(url: &str, method: &str, json_body: Option<String>) -> Result<(u16, String), AuthError> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Headers, Request, RequestInit, RequestMode, Response};

    let opts = RequestInit::new();
    opts.set_method(method);
    opts.set_mode(RequestMode::Cors);
    if let Some(body) = json_body {
        let headers = Headers::new()
            .map_err(|e| AuthError::Network(format!("Headers error: {e:?}")))?;
        let _ = headers.set("Content-Type", "application/json");
        opts.set_headers(&headers);
        opts.set_body(&wasm_bindgen::JsValue::from_str(&body));
    }
    let request = Request::new_with_str_and_init(url, &opts)
        .map_err(|e| AuthError::Network(format!("Request build failed: {e:?}")))?;
    let win = web_sys::window().ok_or_else(|| AuthError::Network("Missing window".into()))?;
    let resp_val = JsFuture::from(win.fetch_with_request(&request))
        .await
        .map_err(|e| AuthError::Network(format!("Fetch failed: {e:?}")))?;
    let resp: Response = resp_val
        .dyn_into()
        .map_err(|e| AuthError::InvalidResponse(format!("Invalid Response: {e:?}")))?;
    let status = resp.status();
    let text_promise = resp
        .text()
        .map_err(|e| AuthError::InvalidResponse(format!("Response.text failed: {e:?}")))?;
    let text_val = JsFuture::from(text_promise)
        .await
        .map_err(|e| AuthError::InvalidResponse(format!("Response text await failed: {e:?}")))?;
    let text = text_val.as_string().unwrap_or_default();
    Ok((status, text))
}

#[cfg(target_arch = "wasm32")]
pub async fn authenticate_async(
    auth_url: String,
    display_username: String,
    id: LocalIdentity,
) -> Result<CubexToken, AuthError> {
    let base = auth_url.trim().trim_end_matches('/').to_string();
    let (ch_status, ch_body) =
        web_fetch(&format!("{base}/v1/challenge"), "POST", Some("{}".into())).await?;
    if !(200..300).contains(&ch_status) {
        return Err(AuthError::Network(format!(
            "Challenge endpoint returned HTTP {ch_status}"
        )));
    }
    let ch_parsed: ChallengeReply = serde_json::from_str(&ch_body)
        .map_err(|e| AuthError::InvalidResponse(format!("Invalid challenge JSON: {e}")))?;
    let signature = id.sign_challenge(&display_username, &ch_parsed.challenge_nonce);
    let auth_req = serde_json::json!({
        "display_username": display_username.trim(),
        "player_pubkey": id.public_key_hex,
        "hw_hash": id.hw_hash,
        "challenge_nonce": ch_parsed.challenge_nonce,
        "signature": signature,
    });
    let (auth_status, auth_body) = web_fetch(
        &format!("{base}/v1/authenticate"),
        "POST",
        Some(auth_req.to_string()),
    )
    .await?;
    parse_auth_outcome(auth_status, &auth_body)
}

#[cfg(target_arch = "wasm32")]
pub async fn resolve_room_async(auth_url: String, room_code: String) -> Result<String, AuthError> {
    let base = auth_url.trim().trim_end_matches('/').to_string();
    let clean_code = room_code
        .trim()
        .to_ascii_uppercase()
        .strip_prefix("CBX-")
        .unwrap_or(room_code.trim())
        .to_ascii_uppercase();
    let (status, body) = web_fetch(&format!("{base}/v1/rooms/{clean_code}"), "GET", None).await?;
    let parsed: RoomResolveReply = serde_json::from_str(&body)
        .map_err(|e| AuthError::InvalidResponse(format!("Invalid room JSON: {e}")))?;
    if !(200..300).contains(&status) {
        return Err(AuthError::Network(
            parsed
                .error
                .unwrap_or_else(|| format!("Room CBX-{clean_code} not found (HTTP {status})")),
        ));
    }
    parsed
        .server_endpoint
        .ok_or_else(|| AuthError::InvalidResponse("Room lookup missing server_endpoint".into()))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn auth_client_challenge_login_conflict_and_room_lookup() {
        let auth_sk = SigningKey::from_bytes(&[7u8; 32]);
        let auth_pk_hex = hex::encode(auth_sk.verifying_key().to_bytes());

        let dir = std::env::temp_dir().join("cubex_auth_client_test");
        let _ = std::fs::remove_dir_all(&dir);
        let owner_id = LocalIdentity::load_or_create_with_hw(&dir, "hw_owner_01".into());
        let owner_pk = owner_id.public_key_hex.clone();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let auth_url = format!("http://{addr}");

        let srv = std::thread::spawn(move || {
            for _ in 0..5 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req_buf = Vec::new();
                let mut tmp = [0u8; 2048];
                let header_end = loop {
                    let n = stream.read(&mut tmp).unwrap();
                    if n == 0 {
                        break req_buf.len();
                    }
                    req_buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = req_buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                };
                let headers_str = String::from_utf8_lossy(&req_buf[..header_end]).to_string();
                let content_len: usize = headers_str
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            v.trim().parse().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                while req_buf.len() < header_end + content_len {
                    let n = stream.read(&mut tmp).unwrap();
                    if n == 0 {
                        break;
                    }
                    req_buf.extend_from_slice(&tmp[..n]);
                }
                let first_line = headers_str.lines().next().unwrap_or("");
                let body_end = (header_end + content_len).min(req_buf.len());
                let body = String::from_utf8_lossy(&req_buf[header_end..body_end]).to_string();

                let (status_line, resp_json) = if first_line.starts_with("POST /v1/challenge") {
                    ("HTTP/1.1 200 OK", serde_json::json!({ "challenge_nonce": "nonce_abc" }).to_string())
                } else if first_line.starts_with("POST /v1/authenticate") {
                    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
                    let uname = v["display_username"].as_str().unwrap();
                    let pk = v["player_pubkey"].as_str().unwrap();
                    let hw = v["hw_hash"].as_str().unwrap();
                    let nonce = v["challenge_nonce"].as_str().unwrap();
                    let sig = v["signature"].as_str().unwrap();
                    assert!(LocalIdentity::verify_challenge_sig(pk, hw, uname, nonce, sig));
                    if pk != owner_pk {
                        (
                            "HTTP/1.1 409 Conflict",
                            serde_json::json!({ "error": "Username already claimed by another player" }).to_string(),
                        )
                    } else {
                        let exp = 4_000_000_000u64;
                        let sb = cubex_token_signing_bytes(uname, pk, hw, exp);
                        let asig = hex::encode(auth_sk.sign(&sb).to_bytes());
                        (
                            "HTTP/1.1 200 OK",
                            serde_json::json!({
                                "token": {
                                    "username": uname.to_ascii_lowercase(),
                                    "pubkey": pk,
                                    "hw_hash": hw,
                                    "exp": exp,
                                    "auth_sig": asig
                                }
                            })
                            .to_string(),
                        )
                    }
                } else if first_line.starts_with("GET /v1/rooms/A1B2C3") {
                    (
                        "HTTP/1.1 200 OK",
                        serde_json::json!({ "room_code": "A1B2C3", "server_endpoint": "192.168.0.146:30000" }).to_string(),
                    )
                } else {
                    ("HTTP/1.1 404 Not Found", r#"{"error":"not_found"}"#.to_string())
                };

                let http_resp = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_json.len(),
                    resp_json
                );
                let _ = stream.write_all(http_resp.as_bytes());
            }
        });

        let tok = authenticate_sync(&auth_url, "Dream", &owner_id).expect("owner login must succeed");
        verify_cubex_token_offline(&tok, &auth_pk_hex, 1_700_000_000).unwrap();

        let dir2 = std::env::temp_dir().join("cubex_auth_client_test_2");
        let _ = std::fs::remove_dir_all(&dir2);
        let imposter_id = LocalIdentity::load_or_create_with_hw(&dir2, "hw_other_02".into());
        let err = authenticate_sync(&auth_url, "dream", &imposter_id).unwrap_err();
        assert!(matches!(err, AuthError::UsernameClaimed(_)));

        let endpoint = resolve_room_sync(&auth_url, "CBX-A1B2C3").unwrap();
        assert_eq!(endpoint, "192.168.0.146:30000");

        let _ = srv.join();
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }
}
