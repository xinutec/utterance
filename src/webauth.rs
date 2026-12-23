//! Nextcloud sign-in for the browser — inert unless configured.
//!
//! The app holds recordings of people's voices and accepts uploads and deletions;
//! on a LAN the network is the gate, on a public hostname it is not.
//!
//! The gate needs [`SESSION_SECRET_ENV`], [`CLIENT_ID_ENV`],
//! [`CLIENT_SECRET_ENV`] and [`ALLOWED_USERS_ENV`]. None set means no gate, so
//! local runs and tests stay open. Some set means somebody wanted one, so the
//! server refuses to start rather than serve recordings without it.
//!
//! Identity only: the OAuth token is used once to ask who signed in, a signed
//! stateless cookie carries the answer, and an allowlist decides who enters.
//! The one part of the program that reads a clock — passed in, so tests can name
//! their own hour.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::{Query, Request};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};

use crate::error::ErrorCode;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

pub const SESSION_SECRET_ENV: &str = "UTTERANCE_SESSION_SECRET";
pub const CLIENT_ID_ENV: &str = "NC_CLIENT_ID";
pub const CLIENT_SECRET_ENV: &str = "NC_CLIENT_SECRET";
pub const NC_BASE_URL_ENV: &str = "NC_BASE_URL";
pub const NC_INTERNAL_URL_ENV: &str = "NC_INTERNAL_URL";
pub const REDIRECT_URI_ENV: &str = "NC_REDIRECT_URI";
pub const ALLOWED_USERS_ENV: &str = "UTTERANCE_ALLOWED_USERS";

const DEFAULT_NC_BASE_URL: &str = "https://dash.xinutec.org";
const DEFAULT_REDIRECT_URI: &str = "https://utterance.xinutec.org/auth/callback";

const COOKIE_NAME: &str = "utterance_session";
/// The sign-in this browser started: the `state` it was sent with, so the
/// callback can prove the URL's `state` came back to the same browser.
const PENDING_COOKIE: &str = "utterance_signin";

/// How long a sign-in lasts: long enough not to interrupt listening.
const SESSION_TTL: Duration = Duration::from_hours(7 * 24);
/// How long the round trip to Nextcloud and back may take.
const STATE_TTL: Duration = Duration::from_mins(10);

type HmacSha256 = Hmac<Sha256>;

/// Everything the gate needs. Its absence is what "no gate" means.
#[derive(Clone, Debug)]
pub struct WebAuth {
    session_secret: String,
    client_id: String,
    client_secret: String,
    /// Public, browser-facing Nextcloud. The authorize redirect goes here.
    nc_base_url: String,
    /// Where *this server* reaches Nextcloud. On the cluster Nextcloud's public
    /// name resolves to the node itself and the pod's request hairpins, so this
    /// is the in-cluster Service, with the public host sent as `Host:`.
    nc_internal_url: String,
    redirect_uri: String,
    /// Who may enter; nobody else does.
    allowed_users: BTreeSet<String>,
}

/// Sign-in was asked for and cannot be raised.
#[derive(Debug, thiserror::Error)]
#[error("sign-in is only partly configured; missing or blank: {}", missing.join(", "))]
pub struct Misconfigured {
    /// The settings that are unset or blank, by name.
    pub missing: Vec<&'static str>,
}

impl WebAuth {
    /// Build a gate directly, with default Nextcloud addresses — for tests,
    /// which must not set process-wide environment.
    pub fn new(
        session_secret: impl Into<String>,
        client_id: impl Into<String>,
        client_secret: impl Into<String>,
        allowed_users: impl IntoIterator<Item = String>,
    ) -> Self {
        Self {
            session_secret: session_secret.into(),
            client_id: client_id.into(),
            client_secret: client_secret.into(),
            nc_base_url: DEFAULT_NC_BASE_URL.to_string(),
            nc_internal_url: DEFAULT_NC_BASE_URL.to_string(),
            redirect_uri: DEFAULT_REDIRECT_URI.to_string(),
            allowed_users: allowed_users.into_iter().collect(),
        }
    }

    /// The cookie value that signs `session` in until `SESSION_TTL` elapses.
    /// Public so a test can arrive signed in.
    pub fn issue_session(&self, session: &Session, now: SystemTime) -> String {
        sign(&self.session_secret, session, now, SESSION_TTL)
    }

    /// Who a cookie says is signed in, if it is authentic and still current.
    /// Public so tests can tell a forged, an expired and a swapped credential
    /// apart, which an HTTP 401 cannot.
    pub fn read_session(&self, token: &str, now: SystemTime) -> Option<Session> {
        verify(&self.session_secret, token, now)
    }

    /// Point the gate at a Nextcloud other than the fleet's; `internal_url` is
    /// where this server connects (see the field).
    pub fn with_nextcloud(
        mut self,
        base_url: impl Into<String>,
        internal_url: impl Into<String>,
        redirect_uri: impl Into<String>,
    ) -> Self {
        self.nc_base_url = base_url.into();
        self.nc_internal_url = internal_url.into();
        self.redirect_uri = redirect_uri.into();
        self
    }

    /// The name of the cookie [`issue_session`](Self::issue_session) fills.
    pub const COOKIE: &'static str = COOKIE_NAME;

    /// Read the environment: `None` when sign-in is not configured at all.
    pub fn from_env() -> Result<Option<Self>, Misconfigured> {
        Self::from_vars(|name| std::env::var(name).ok())
    }

    /// The same, over an arbitrary lookup, so the decisions below are testable
    /// without `set_var` (unsafe in edition 2024: it races other threads).
    pub fn from_vars(var: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, Misconfigured> {
        let set = |name| var(name).filter(|v| !v.trim().is_empty());
        let secret = set(SESSION_SECRET_ENV);
        let client_id = set(CLIENT_ID_ENV);
        let client_secret = set(CLIENT_SECRET_ENV);
        let allowed_users: BTreeSet<String> = var(ALLOWED_USERS_ENV)
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .map(str::to_string)
            .collect();

        let missing: Vec<&'static str> = [
            (SESSION_SECRET_ENV, secret.is_none()),
            (CLIENT_ID_ENV, client_id.is_none()),
            (CLIENT_SECRET_ENV, client_secret.is_none()),
            (ALLOWED_USERS_ENV, allowed_users.is_empty()),
        ]
        .into_iter()
        .filter_map(|(name, absent)| absent.then_some(name))
        .collect();
        let (Some(session_secret), Some(client_id), Some(client_secret), false) =
            (secret, client_id, client_secret, allowed_users.is_empty())
        else {
            return if missing.len() == 4 {
                Ok(None)
            } else {
                Err(Misconfigured { missing })
            };
        };

        let trim_slash = |s: String| s.trim_end_matches('/').to_string();
        let nc_base_url =
            trim_slash(var(NC_BASE_URL_ENV).unwrap_or_else(|| DEFAULT_NC_BASE_URL.to_string()));
        let nc_internal_url = var(NC_INTERNAL_URL_ENV)
            .map(trim_slash)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| nc_base_url.clone());

        Ok(Some(Self {
            session_secret,
            client_id,
            client_secret,
            nc_base_url,
            nc_internal_url,
            redirect_uri: var(REDIRECT_URI_ENV).unwrap_or_else(|| DEFAULT_REDIRECT_URI.to_string()),
            allowed_users,
        }))
    }

    /// The URL, and the `Host` to present, for a call this server makes to
    /// Nextcloud. Public because getting it wrong only shows at the end of a
    /// sign-in, on a cluster.
    pub fn server_call(&self, path: &str) -> (String, Option<String>) {
        let url = format!("{}{path}", self.nc_internal_url);
        if self.nc_internal_url == self.nc_base_url {
            return (url, None);
        }
        // Just the host and port of the public URL, which is what `Host:` is.
        let host = self
            .nc_base_url
            .split_once("://")
            .map_or(self.nc_base_url.as_str(), |(_, rest)| rest)
            .trim_end_matches('/')
            .to_string();
        (url, Some(host))
    }

    /// Whether a signed-in Nextcloud user may enter.
    pub fn permits(&self, user_id: &str) -> bool {
        self.allowed_users.contains(user_id)
    }

    /// Where the browser is sent to sign in. Nothing here is secret.
    pub fn authorize_url(&self, state: &str) -> String {
        format!(
            "{}/index.php/apps/oauth2/authorize?client_id={}&response_type=code&redirect_uri={}&state={}",
            self.nc_base_url,
            urlencode(&self.client_id),
            urlencode(&self.redirect_uri),
            urlencode(state),
        )
    }
}

/// Who is signed in. Carried entirely in the cookie; nothing is stored here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Session {
    #[serde(rename = "uid")]
    pub user_id: String,
    #[serde(rename = "name")]
    pub display_name: String,
}

/// The path to return to after signing in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct LoginState {
    rt: String,
}

/// A payload plus the moment it stops being true.
#[derive(Serialize, Deserialize)]
struct Envelope<T> {
    #[serde(flatten)]
    body: T,
    exp: u64,
}

/// A `<payload>.<mac>` token: the payload base64url-encoded, and its HMAC.
/// Stateless, so a restarted pod or a second replica honours it.
fn sign<T: Serialize>(secret: &str, body: T, now: SystemTime, ttl: Duration) -> String {
    let exp = now
        .checked_add(ttl)
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    // Not defaulted on failure: an empty payload would still sign and verify,
    // as a session with no user. It cannot fail for these plain structs.
    let json = serde_json::to_vec(&Envelope { body, exp })
        .expect("a session payload is a struct of strings and always serialises");
    let encoded = B64.encode(json);
    format!("{encoded}.{}", B64.encode(mac(secret, &encoded)))
}

/// The payload, if the token is authentic and has not expired. Every malformed
/// input is `None`: an attacker chooses this value.
fn verify<T: serde::de::DeserializeOwned>(secret: &str, token: &str, now: SystemTime) -> Option<T> {
    let (encoded, presented) = token.split_once('.')?;
    let presented = B64.decode(presented).ok()?;
    // Constant time, or a forged MAC could be found one byte at a time.
    if !constant_time_eq(&mac(secret, encoded), &presented) {
        return None;
    }
    let envelope: Envelope<T> = serde_json::from_slice(&B64.decode(encoded).ok()?).ok()?;
    let seconds = now.duration_since(UNIX_EPOCH).ok()?.as_secs();
    (envelope.exp >= seconds).then_some(envelope.body)
}

fn mac(secret: &str, message: &str) -> Vec<u8> {
    let mut hmac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC accepts a key of any length");
    hmac.update(message.as_bytes());
    hmac.finalize().into_bytes().to_vec()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A redirect target that cannot leave this origin, so `?return_to=` cannot
/// become an open redirect. Judged where the browser lands, not by the string's
/// first characters: its URL parser drops tabs and newlines and folds `\` to
/// `/`, so `/\t/host` is `//host`. Returns the path as that parser resolves it.
// dev-lint: sanitises redirect — resolved where the browser lands, and only the same origin passes
pub fn safe_return_to(raw: Option<&str>) -> String {
    let site = url::Url::parse("https://site.invalid/").expect("a fixed URL");
    match raw.filter(|p| p.starts_with('/')).map(|p| site.join(p)) {
        Some(Ok(dest)) if dest.origin() == site.origin() => {
            dest[url::Position::BeforePath..].to_string()
        }
        _ => "/".to_string(),
    }
}

/// Percent-encode everything that is not unreserved — enough for the query
/// values built here.
fn urlencode(raw: &str) -> String {
    raw.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// The session a request carries, if any.
fn session_from(auth: &WebAuth, headers: &HeaderMap, now: SystemTime) -> Option<Session> {
    verify(
        &auth.session_secret,
        cookie_named(headers, COOKIE_NAME)?,
        now,
    )
}

/// The value of the cookie called `name`, when the request carries one.
fn cookie_named<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let cookies = headers.get(header::COOKIE)?.to_str().ok()?;
    cookies
        .split(';')
        .map(str::trim)
        .find_map(|pair| pair.strip_prefix(name).and_then(|r| r.strip_prefix('=')))
}

/// Refuse anything under `/api` that arrives without a session. The browser is
/// the only client, so nothing needs an exemption; `/healthz` is outside `/api`.
pub async fn gate(auth: Arc<WebAuth>, request: Request, next: Next) -> Response {
    match session_from(&auth, request.headers(), SystemTime::now()) {
        // 401 rather than a redirect: a fetch following a 302 to Nextcloud
        // fails opaquely, where a status the page can read raises the wall.
        None => problem(
            StatusCode::UNAUTHORIZED,
            ErrorCode::NotAuthenticated,
            "sign in to continue",
        ),
        Some(session) if !auth.permits(&session.user_id) => problem(
            StatusCode::FORBIDDEN,
            ErrorCode::NotPermitted,
            &format!("{} is not on the list for this app", session.user_id),
        ),
        Some(_) => next.run(request).await,
    }
}

fn problem(status: StatusCode, code: ErrorCode, message: &str) -> Response {
    (
        status,
        Json(crate::error::ErrorBody {
            code,
            message: message.to_string(),
        }),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
pub struct LoginQuery {
    return_to: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
}

#[derive(Debug, Deserialize)]
struct UserInfo {
    ocs: Ocs,
}
#[derive(Debug, Deserialize)]
struct Ocs {
    data: OcsUser,
}
#[derive(Debug, Deserialize)]
struct OcsUser {
    id: String,
    displayname: Option<String>,
}

/// Proof that a callback's `state` equalled the nonce this server stored for
/// the sign-in. [`identify`] takes one by value and only
/// [`StateMatched::check`] makes one, so no code is redeemed on a path that
/// skipped the comparison (RFC 6749 §10.12; dev-lint
/// DL-RUST-OAUTH-EXCHANGE-UNPROVEN checks the shape).
#[derive(Debug, PartialEq, Eq)]
pub struct StateMatched(());

impl StateMatched {
    /// The proof, when `url_state` is present and equals `stored`.
    pub fn check(url_state: &str, stored: &str) -> Option<Self> {
        use subtle::ConstantTimeEq;
        let equal: bool = url_state.as_bytes().ct_eq(stored.as_bytes()).into();
        (!url_state.is_empty() && equal).then_some(Self(()))
    }
}

/// Trade the authorization code for a token, then ask who it belongs to.
async fn identify(auth: &WebAuth, code: &str, _proof: StateMatched) -> anyhow::Result<Session> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()?;

    let (url, host) = auth.server_call("/index.php/apps/oauth2/api/v1/token");
    let mut request = client.post(url).form(&[
        ("grant_type", "authorization_code"),
        ("code", code),
        ("client_id", auth.client_id.as_str()),
        ("client_secret", auth.client_secret.as_str()),
        ("redirect_uri", auth.redirect_uri.as_str()),
    ]);
    if let Some(host) = &host {
        request = request.header(header::HOST, host);
    }
    let token: TokenResponse = request.send().await?.error_for_status()?.json().await?;

    let (url, host) = auth.server_call("/ocs/v2.php/cloud/user?format=json");
    let mut request = client
        .get(url)
        .bearer_auth(&token.access_token)
        .header("OCS-APIRequest", "true");
    if let Some(host) = &host {
        request = request.header(header::HOST, host);
    }
    let info: UserInfo = request.send().await?.error_for_status()?.json().await?;

    let id = info.ocs.data.id;
    let display_name = info.ocs.data.displayname.unwrap_or_else(|| id.clone());
    Ok(Session {
        user_id: id,
        display_name,
    })
}

/// The routes sign-in adds, mounted only when the gate is up. Generic in the
/// router's state, which none of them touch.
pub fn routes<S: Clone + Send + Sync + 'static>(auth: Arc<WebAuth>) -> Router<S> {
    let login_auth = auth.clone();
    let callback_auth = auth.clone();
    let me_auth = auth;

    Router::new()
        // dev-lint: allow-nav-not-page its one bare status is the response builder's failure, which a valid Location cannot reach
        .route(
            "/login",
            get(move |Query(query): Query<LoginQuery>| {
                let auth = login_auth.clone();
                async move {
                    let state = sign(
                        &auth.session_secret,
                        LoginState {
                            rt: safe_return_to(query.return_to.as_deref()),
                        },
                        SystemTime::now(),
                        STATE_TTL,
                    );
                    let pending = format!(
                        "{PENDING_COOKIE}={state}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax; Secure",
                        STATE_TTL.as_secs()
                    );
                    redirect(&auth.authorize_url(&state), Some(pending))
                }
            }),
        )
        .route(
            "/auth/callback",
            get(move |headers: HeaderMap, Query(query): Query<CallbackQuery>| {
                let auth = callback_auth.clone();
                async move { callback(auth, &headers, query).await }
            }),
        )
        .route(
            "/logout",
            post(move || async move {
                // Expired, so a browser that ignores an empty value still drops it.
                redirect(
                    "/",
                    Some(format!(
                        "{COOKIE_NAME}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax; Secure"
                    )),
                )
            }),
        )
        .route(
            "/api/me",
            get(move |headers: HeaderMap| {
                let auth = me_auth.clone();
                async move {
                    // Read again rather than trusting the gate, so mounting this
                    // outside it cannot create an unauthenticated endpoint.
                    match session_from(&auth, &headers, SystemTime::now()) {
                        Some(session) => Json(session).into_response(),
                        None => problem(
                            StatusCode::UNAUTHORIZED,
                            ErrorCode::NotAuthenticated,
                            "sign in to continue",
                        ),
                    }
                }
            }),
        )
}

async fn callback(auth: Arc<WebAuth>, headers: &HeaderMap, query: CallbackQuery) -> Response {
    let now = SystemTime::now();
    // A signed state proves this server issued it, not that THIS browser asked:
    // anyone can fetch one from /login, so it must also equal the one this
    // browser's cookie carries (login CSRF, RFC 6749 §10.12).
    let url_state = query.state.as_deref().unwrap_or_default();
    let pending = cookie_named(headers, PENDING_COOKIE).unwrap_or_default();
    let (Some(proof), Some(state)) = (
        StateMatched::check(url_state, pending),
        verify::<LoginState>(&auth.session_secret, url_state, now),
    ) else {
        return callback_problem(
            StatusCode::FORBIDDEN,
            ErrorCode::BadLoginState,
            "that sign-in link has expired — start again",
        );
    };
    let Some(code) = query.code.filter(|c| !c.is_empty()) else {
        return callback_problem(
            StatusCode::BAD_REQUEST,
            ErrorCode::NoAuthorizationCode,
            "Nextcloud returned no authorization code",
        );
    };

    let session = match identify(&auth, &code, proof).await {
        Ok(session) => session,
        Err(why) => {
            // Logged, not returned: the detail means nothing to the person.
            tracing::error!("nextcloud sign-in failed: {why:#}");
            return callback_problem(
                StatusCode::BAD_GATEWAY,
                ErrorCode::SignInFailed,
                "could not complete the sign-in with Nextcloud",
            );
        }
    };
    if !auth.permits(&session.user_id) {
        return callback_problem(
            StatusCode::FORBIDDEN,
            ErrorCode::NotPermitted,
            &format!("{} is not on the list for this app", session.user_id),
        );
    }

    let token = sign(&auth.session_secret, session, now, SESSION_TTL);
    redirect(
        &safe_return_to(Some(&state.rt)),
        Some(format!(
            "{COOKIE_NAME}={token}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax; Secure",
            SESSION_TTL.as_secs()
        )),
    )
}

/// A sign-in that could not be finished, drawn for the browser: `/auth/callback`
/// is where Nextcloud sends it, and JSON there reads as the app being broken.
fn sign_in_problem(status: StatusCode, said: &str) -> Response {
    let said = said
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let body = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>Sign-in did not finish</title><style>\
         body{{font:16px/1.5 system-ui,-apple-system,sans-serif;margin:0;\
         min-height:100vh;display:grid;place-items:center;padding:1.5rem;color:#1a1a1a}}\
         main{{max-width:26rem}}h1{{font-size:1.2rem;margin:0 0 .5rem}}\
         p{{margin:0 0 1.5rem;color:#555}}\
         a{{display:inline-block;padding:.65rem 1.1rem;border-radius:.5rem;\
         background:#1b6ac9;color:#fff;text-decoration:none}}\
         </style></head><body><main><h1>Sign-in did not finish</h1>\
         <p>{said}</p><a href=\"/login\">Try again</a></main></body></html>"
    );
    (
        status,
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        body,
    )
        .into_response()
}

/// A refused callback: logged under its code, shown to the person as a page.
fn callback_problem(status: StatusCode, code: ErrorCode, said: &str) -> Response {
    tracing::warn!(code = code.name(), "sign-in refused: {said}");
    sign_in_problem(status, said)
}

/// A 302 with an optional cookie. Every cookie is `Secure`: a session in clear
/// text on a shared network is what the gate exists to prevent.
fn redirect(location: &str, set_cookie: Option<String>) -> Response {
    let mut response = Response::builder()
        .status(StatusCode::FOUND)
        .header(header::LOCATION, location);
    if let Some(cookie) = set_cookie {
        response = response.header(header::SET_COOKIE, cookie);
    }
    response
        .body(Body::empty())
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
