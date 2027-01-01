//! Yandex OAuth 2.0 (Authorization Code + PKCE S256) for Live Voices.
//!
//! Uses the official Yandex `verification_code` redirect flow without any
//! embedded client secret. Access tokens are stored encrypted with Windows DPAPI
//! (never in plaintext settings or logs).

use anyhow::{Context, Result, anyhow, bail};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::RngCore as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use url::Url;

pub const YANDEX_AUTH_CLIENT_ID: &str = "1666fbe22f3749c581002a4f97b2592d";
pub const YANDEX_AUTH_URL: &str = "https://oauth.yandex.ru/authorize";
pub const YANDEX_AUTH_REDIRECT_URI: &str = "https://oauth.yandex.ru/verification_code";
pub const YANDEX_AUTH_TOKEN_URL: &str = "https://oauth.yandex.ru/token";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingOAuth {
    pub state: String,
    pub code_verifier: String,
    pub authorize_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredOAuthToken {
    pub access_token: String,
    pub expires_at_unix_secs: u64,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    expires_in: Option<u64>,
    error: Option<String>,
    error_description: Option<String>,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn create_pending_oauth() -> PendingOAuth {
    let mut verifier_bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut verifier_bytes);
    let code_verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);

    let mut state_bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut state_bytes);
    let state = URL_SAFE_NO_PAD.encode(state_bytes);

    let challenge = Sha256::digest(code_verifier.as_bytes());
    let code_challenge = URL_SAFE_NO_PAD.encode(challenge);

    let mut url = Url::parse(YANDEX_AUTH_URL).expect("valid Yandex auth URL");
    url.query_pairs_mut()
        .append_pair("client_id", YANDEX_AUTH_CLIENT_ID)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", YANDEX_AUTH_REDIRECT_URI)
        .append_pair("force_confirm", "1")
        .append_pair("state", &state)
        .append_pair("code_challenge", &code_challenge)
        .append_pair("code_challenge_method", "S256");

    PendingOAuth {
        state,
        code_verifier,
        authorize_url: url.to_string(),
    }
}

/// Accepts either a raw verification code or the full `verification_code`
/// callback URL. When a URL is supplied, `state` is validated against `expected_state`.
pub fn parse_callback_input(input: &str, expected_state: &str) -> Result<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        bail!("Verification code is empty");
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let parsed = Url::parse(trimmed).context("Invalid callback URL")?;
        let mut code: Option<String> = None;
        let mut state: Option<String> = None;
        let mut error: Option<String> = None;
        for (k, v) in parsed.query_pairs() {
            match k.as_ref() {
                "code" => code = Some(v.into_owned()),
                "state" => state = Some(v.into_owned()),
                "error" => error = Some(v.into_owned()),
                _ => {}
            }
        }
        if let Some(err) = error {
            bail!("Yandex authorization rejected: {err}");
        }
        let Some(state) = state else {
            bail!("Callback URL is missing state");
        };
        if state != expected_state {
            bail!("OAuth state mismatch");
        }
        let code = code.filter(|c| !c.trim().is_empty()).context("Callback URL is missing code")?;
        return Ok(code);
    }

    if trimmed.contains(char::is_whitespace) {
        bail!("Verification code must not contain whitespace");
    }
    Ok(trimmed.to_owned())
}

pub fn exchange_code_with_post<F>(
    code: &str,
    code_verifier: &str,
    post_form: F,
) -> Result<StoredOAuthToken>
where
    F: FnOnce(&str, &str) -> Result<(u16, String)>,
{
    let mut form = url::form_urlencoded::Serializer::new(String::new());
    form.append_pair("grant_type", "authorization_code")
        .append_pair("code", code)
        .append_pair("client_id", YANDEX_AUTH_CLIENT_ID)
        .append_pair("redirect_uri", YANDEX_AUTH_REDIRECT_URI)
        .append_pair("code_verifier", code_verifier);
    let body = form.finish();

    let (status, resp_body) = post_form(YANDEX_AUTH_TOKEN_URL, &body)?;
    let parsed: TokenResponse =
        serde_json::from_str(&resp_body).context("Invalid JSON from Yandex token endpoint")?;
    if let Some(err) = parsed.error {
        let desc = parsed.error_description.unwrap_or_default();
        bail!("Yandex token exchange failed ({err}): {desc}");
    }
    if !(200..300).contains(&status) {
        bail!("Yandex token endpoint returned HTTP {status}");
    }
    let access_token = parsed
        .access_token
        .filter(|t| !t.trim().is_empty())
        .context("Yandex token response omitted access_token")?;
    let expires_in = parsed.expires_in.unwrap_or(31_534_180);
    Ok(StoredOAuthToken {
        access_token,
        expires_at_unix_secs: now_unix_secs().saturating_add(expires_in),
    })
}

pub fn exchange_code(code: &str, code_verifier: &str) -> Result<StoredOAuthToken> {
    exchange_code_with_post(code, code_verifier, |url, body| {
        let mut resp = ureq::post(url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .send(body)
            .map_err(|e| anyhow!("Yandex token request failed: {e}"))?;
        let status = resp.status().as_u16();
        let text = resp
            .body_mut()
            .read_to_string()
            .context("Failed to read Yandex token response")?;
        Ok((status, text))
    })
}

fn token_path() -> PathBuf {
    crate::store::data_dir().join("vot_oauth.dpapi")
}

#[cfg(windows)]
mod dpapi {
    use super::*;
    use std::ffi::c_void;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    pub fn protect(plain: &[u8]) -> Result<Vec<u8>> {
        let in_blob = DataBlob {
            cb_data: plain.len() as u32,
            pb_data: plain.as_ptr() as *mut u8,
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            bail!("CryptProtectData failed");
        }
        let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
        let result = slice.to_vec();
        unsafe { LocalFree(out_blob.pb_data as *mut c_void) };
        Ok(result)
    }

    pub fn unprotect(cipher: &[u8]) -> Result<Vec<u8>> {
        let in_blob = DataBlob {
            cb_data: cipher.len() as u32,
            pb_data: cipher.as_ptr() as *mut u8,
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            bail!("CryptUnprotectData failed");
        }
        let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
        let result = slice.to_vec();
        unsafe { LocalFree(out_blob.pb_data as *mut c_void) };
        Ok(result)
    }
}

pub fn save_token(token: &StoredOAuthToken) -> Result<()> {
    let json = serde_json::to_vec(token)?;
    #[cfg(windows)]
    let bytes = dpapi::protect(&json)?;
    #[cfg(not(windows))]
    let bytes = json;
    let path = token_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes)?;
    Ok(())
}

pub fn load_valid_token() -> Option<String> {
    let bytes = std::fs::read(token_path()).ok()?;
    #[cfg(windows)]
    let plain = dpapi::unprotect(&bytes).ok()?;
    #[cfg(not(windows))]
    let plain = bytes;
    let stored: StoredOAuthToken = serde_json::from_slice(&plain).ok()?;
    if stored.expires_at_unix_secs <= now_unix_secs() || stored.access_token.trim().is_empty() {
        return None;
    }
    Some(stored.access_token)
}

pub fn clear_token() {
    let _ = std::fs::remove_file(token_path());
    super::invalidate_live_voice_cache();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_and_authorize_url_preserve_client_id_and_redirect_uri() {
        let pending = create_pending_oauth();
        let parsed = Url::parse(&pending.authorize_url).unwrap();
        assert_eq!(parsed.origin().ascii_serialization(), "https://oauth.yandex.ru");
        assert_eq!(parsed.path(), "/authorize");
        let params: std::collections::HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(params.get("client_id").map(String::as_str), Some(YANDEX_AUTH_CLIENT_ID));
        assert_eq!(params.get("redirect_uri").map(String::as_str), Some(YANDEX_AUTH_REDIRECT_URI));
        assert_eq!(params.get("response_type").map(String::as_str), Some("code"));
        assert_eq!(params.get("code_challenge_method").map(String::as_str), Some("S256"));
        assert_eq!(params.get("state").map(String::as_str), Some(pending.state.as_str()));
        let expected_challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(pending.code_verifier.as_bytes()));
        assert_eq!(params.get("code_challenge").map(String::as_str), Some(expected_challenge.as_str()));
    }

    #[test]
    fn callback_input_accepts_raw_code_or_validates_url_state() {
        assert_eq!(parse_callback_input("1234567", "st-1").unwrap(), "1234567");
        let url = "https://oauth.yandex.ru/verification_code?code=abc123&state=st-1";
        assert_eq!(parse_callback_input(url, "st-1").unwrap(), "abc123");
        assert!(parse_callback_input(url, "wrong-state").is_err());
        assert!(parse_callback_input("https://oauth.yandex.ru/verification_code?error=access_denied", "st-1").is_err());
    }

    #[test]
    fn token_exchange_parses_success_and_rejects_errors() {
        let ok = exchange_code_with_post("code-1", "verifier-1", |url, body| {
            assert_eq!(url, YANDEX_AUTH_TOKEN_URL);
            assert!(body.contains("grant_type=authorization_code"));
            assert!(body.contains("code_verifier=verifier-1"));
            Ok((200, r#"{"access_token":"tok-abc","expires_in":3600}"#.to_owned()))
        })
        .unwrap();
        assert_eq!(ok.access_token, "tok-abc");

        let err = exchange_code_with_post("bad", "verifier-1", |_, _| {
            Ok((400, r#"{"error":"invalid_grant","error_description":"Code expired"}"#.to_owned()))
        });
        assert!(err.is_err());
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_roundtrip_protects_token_bytes() {
        let plain = b"secret-token-fixture";
        let cipher = dpapi::protect(plain).unwrap();
        assert_ne!(cipher, plain);
        let decrypted = dpapi::unprotect(&cipher).unwrap();
        assert_eq!(decrypted, plain);
    }
}
