//! Google sign-in (OAuth) for Calendar: the sign-in address, the one-time
//! `state`, and the token requests. Tokens, the client secret and the code
//! never appear in an error string.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::Url;
use reqwest::blocking::Client;
use serde::Deserialize;

/// What Calendar asks Google for. The write scope is asked now so that the
/// owner signs in once; nothing in part 1 writes.
pub const SCOPES: &str = "https://www.googleapis.com/auth/calendar.events https://www.googleapis.com/auth/calendar.calendarlist.readonly";
/// Where Google sends the owner back, after the app's address.
pub const CALLBACK: &str = "/google/callback";
/// How long an issued `state` can still be taken.
pub const STATE_LIVES: Duration = Duration::from_secs(600);

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";

/// The `state` values issued and not yet taken.
pub struct States(Mutex<Vec<(String, Instant)>>);

impl std::fmt::Debug for States {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("States(<redacted>)")
    }
}

impl Default for States {
    fn default() -> Self {
        Self::new()
    }
}

impl States {
    pub fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    /// A new state: 32 random bytes in hex.
    ///
    /// # Panics
    /// If the system has no randomness; signing in is then not safe.
    pub fn issue(&self) -> String {
        let mut bytes = [0u8; 32];
        aws_lc_rs::rand::fill(&mut bytes).expect("the system has no randomness");
        let state: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let mut states = self.0.lock().unwrap_or_else(|e| e.into_inner());
        states.retain(|(_, at)| at.elapsed() < STATE_LIVES);
        states.push((state.clone(), Instant::now()));
        state
    }

    /// Whether `state` was issued, is not too old and was not taken before.
    pub fn take(&self, state: &str) -> bool {
        let mut states = self.0.lock().unwrap_or_else(|e| e.into_inner());
        states.retain(|(_, at)| at.elapsed() < STATE_LIVES);
        match states.iter().position(|(s, _)| s == state) {
            Some(i) => {
                states.remove(i);
                true
            }
            None => false,
        }
    }
}

/// The address Google sends the owner back to.
pub fn redirect(address: &str) -> String {
    format!("{}{CALLBACK}", address.trim_end_matches('/'))
}

/// The address the owner opens to sign in to Google.
///
/// # Panics
/// Never in practice: the base address is a constant.
pub fn sign_in_url(client_id: &str, address: &str, state: &str) -> String {
    let mut url = Url::parse(AUTH_URL).expect("a constant address");
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", &redirect(address))
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPES)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("state", state);
    url.into()
}

#[derive(Debug, PartialEq)]
pub enum TokenError {
    /// Google no longer accepts the grant: the owner must sign in again.
    SignInAgain,
    /// Anything else: Google's error text or the HTTP status, never a secret.
    Other(String),
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: Option<String>,
    refresh_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

/// Read Google's answer to a token request: the access token and, when
/// Google gave one, the refresh token.
pub fn parse_token(status: u16, json: &str) -> Result<(String, Option<String>), TokenError> {
    let answer: Option<TokenAnswer> = serde_json::from_str(json).ok();
    if let Some(error) = answer.as_ref().and_then(|a| a.error.as_deref()) {
        if error == "invalid_grant" {
            return Err(TokenError::SignInAgain);
        }
        let description = answer.as_ref().and_then(|a| a.error_description.as_deref());
        return Err(TokenError::Other(match description {
            Some(d) => format!("{error}: {d}"),
            None => error.to_owned(),
        }));
    }
    if !(200..300).contains(&status) {
        return Err(TokenError::Other(format!("HTTP {status}")));
    }
    match answer.and_then(|a| a.access_token.map(|t| (t, a.refresh_token))) {
        Some(tokens) => Ok(tokens),
        None => Err(TokenError::Other(
            "Google's answer had no access token".into(),
        )),
    }
}

/// `form` as an `application/x-www-form-urlencoded` body.
fn form_body(form: &[(&str, &str)]) -> String {
    // `reqwest`'s `form` needs a feature the workspace does not enable.
    let mut body = Url::parse("https://form.invalid/").expect("a constant address");
    body.query_pairs_mut().extend_pairs(form);
    body.query().unwrap_or_default().to_owned()
}

/// POST `form` to `url`: the HTTP status and the body. The errors are fixed
/// texts and the status only, never the form.
fn send_form(http: &Client, url: &str, form: &[(&str, &str)]) -> Result<(u16, String), String> {
    // The transport's own error can carry the address, not the form, but it
    // is dropped anyway: only a fixed text goes out.
    let response = http
        .post(url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form_body(form))
        .send()
        .map_err(|_| "Google could not be reached".to_owned())?;
    let status = response.status().as_u16();
    let body = response.text().map_err(|_| format!("HTTP {status}"))?;
    Ok((status, body))
}

fn post(http: &Client, form: &[(&str, &str)]) -> Result<(String, Option<String>), TokenError> {
    let (status, body) = send_form(http, TOKEN_URL, form).map_err(TokenError::Other)?;
    parse_token(status, &body)
}

/// Ask Google to end the grant behind `token` (a refresh token), so that
/// the app no longer has access. The error is the HTTP status or a fixed
/// text, never the token.
pub fn revoke(http: &Client, token: &str) -> Result<(), String> {
    let (status, _) = send_form(http, REVOKE_URL, &[("token", token)])?;
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(format!("HTTP {status}"))
    }
}

/// Trade the code Google sent back for tokens.
pub fn exchange_code(
    http: &Client,
    id: &str,
    secret: &str,
    address: &str,
    code: &str,
) -> Result<(String, Option<String>), TokenError> {
    post(
        http,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("client_id", id),
            ("client_secret", secret),
            ("redirect_uri", &redirect(address)),
        ],
    )
}

/// A fresh access token from the refresh token.
pub fn refresh(
    http: &Client,
    id: &str,
    secret: &str,
    refresh_token: &str,
) -> Result<String, TokenError> {
    post(
        http,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", id),
            ("client_secret", secret),
        ],
    )
    .map(|(access, _)| access)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_in_address() {
        let url = sign_in_url("id 1", "https://example.test", "xyz");
        assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
        for part in [
            "access_type=offline",
            "prompt=consent",
            "response_type=code",
            "redirect_uri=https%3A%2F%2Fexample.test%2Fgoogle%2Fcallback",
            "state=xyz",
            "client_id=id+1",
            "calendar.events",
        ] {
            assert!(url.contains(part), "{part} missing from {url}");
        }
        assert!(!url.contains(' '));
    }

    #[test]
    fn a_trailing_slash_on_the_address_is_dropped() {
        assert_eq!(
            redirect("https://example.test/"),
            "https://example.test/google/callback"
        );
    }

    #[test]
    fn a_state_is_taken_once() {
        let states = States::new();
        let state = states.issue();
        assert_eq!(state.len(), 64);
        assert_ne!(state, states.issue());
        assert!(!states.take("other"));
        assert!(states.take(&state));
        assert!(!states.take(&state));
    }

    #[test]
    fn a_form_body_is_encoded() {
        assert_eq!(
            form_body(&[("token", "1/a b+c&d")]),
            "token=1%2Fa+b%2Bc%26d"
        );
    }

    #[test]
    fn tokens() {
        let ok = parse_token(200, r#"{"access_token":"a","refresh_token":"r"}"#);
        assert_eq!(ok, Ok(("a".into(), Some("r".into()))));
        assert_eq!(
            parse_token(200, r#"{"access_token":"a","expires_in":3599}"#),
            Ok(("a".into(), None))
        );
        assert!(matches!(parse_token(200, "{}"), Err(TokenError::Other(_))));
    }

    #[test]
    fn invalid_grant_means_sign_in_again() {
        assert_eq!(
            parse_token(400, r#"{"error":"invalid_grant"}"#),
            Err(TokenError::SignInAgain)
        );
        assert_eq!(
            parse_token(500, "oops"),
            Err(TokenError::Other("HTTP 500".into()))
        );
        assert_eq!(
            parse_token(
                400,
                r#"{"error":"invalid_client","error_description":"Unauthorized"}"#
            ),
            Err(TokenError::Other("invalid_client: Unauthorized".into()))
        );
    }
}
