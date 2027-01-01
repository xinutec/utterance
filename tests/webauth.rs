//! The sign-in gate, over the real router.
//!
//! Not "does OAuth work" — that needs a Nextcloud — but whether this is a wall:
//! nothing under `/api` answers without a valid session, and the wall is absent
//! when nobody configured one. Every test builds the gate explicitly; setting
//! the environment would raise it for every other test in the binary.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;
use utterance::config::Config;
use utterance::routes;
use utterance::state::AppState;
use utterance::store::Store;
use utterance::webauth;
use utterance::webauth::{Session, WebAuth};

struct TestApp {
    router: Router,
    dir: std::path::PathBuf,
}

impl TestApp {
    /// A router with sign-in configured, or without it when `auth` is `None`.
    fn new(auth: Option<WebAuth>) -> Self {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "utterance-webauth-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let cfg = Config {
            bind_addr: "127.0.0.1:0".into(),
            data_dir: dir.clone(),
            static_dir: None,
        };
        Self {
            router: routes::router(
                AppState::new(cfg, Store::open(&dir).expect("open store")),
                auth.map(Arc::new),
            ),
            dir,
        }
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The gate as it is deployed: two people named, nobody else.
fn gate() -> WebAuth {
    gate_with(&[])
}

/// [`gate`], with these settings instead of its own.
fn gate_with(set: &[(&str, &str)]) -> WebAuth {
    let own = [(webauth::ALLOWED_USERS_ENV, "user,guest")];
    built(&[set, &own, &configured()].concat())
}

fn signed_in_as(auth: &WebAuth, user: &str) -> String {
    let token = auth.issue_session(
        &Session {
            user_id: user.to_string(),
            display_name: user.to_string(),
        },
        SystemTime::now(),
    );
    format!("{}={token}", webauth::COOKIE_NAME)
}

async fn send(app: &TestApp, request: Request<Body>) -> (StatusCode, String) {
    let response = app
        .router
        .clone()
        .oneshot(request)
        .await
        .expect("router did not answer");
    let status = response.status();
    let body = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    (status, String::from_utf8_lossy(&body).into_owned())
}

async fn get(app: &TestApp, path: &str, cookie: Option<&str>) -> (StatusCode, String) {
    let mut request = Request::get(path);
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, cookie);
    }
    send(app, request.body(Body::empty()).unwrap()).await
}

/// Every route that reads or changes a recording, written out: a list derived
/// from the router would inherit a route added outside the gate.
const GUARDED: [(&str, &str); 6] = [
    ("GET", "/api/recordings"),
    ("GET", "/api/recordings/abc"),
    ("GET", "/api/recordings/abc/sound"),
    ("GET", "/api/recordings/abc/render"),
    ("GET", "/api/voice"),
    ("GET", "/api/controls"),
];

#[tokio::test]
async fn nothing_under_api_answers_without_a_session() {
    let app = TestApp::new(Some(gate()));
    for (method, path) in GUARDED {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .body(Body::empty())
            .unwrap();
        let (status, body) = send(&app, request).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}: {body}");
        let json: Value = serde_json::from_str(&body).expect("a JSON error body");
        assert_eq!(json["code"], "not_authenticated", "{method} {path}");
    }
}

#[tokio::test]
async fn uploading_and_deleting_are_gated_too() {
    // Without the gate, anyone could upload or delete.
    let app = TestApp::new(Some(gate()));
    for request in [
        Request::post("/api/recordings?label=x").body(Body::from(vec![0u8; 16])),
        Request::delete("/api/recordings/abc").body(Body::empty()),
        Request::post("/api/recordings/abc/cut").body(Body::empty()),
    ] {
        let (status, body) = send(&app, request.unwrap()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    }
}

#[tokio::test]
async fn a_signed_in_user_is_let_through() {
    let auth = gate();
    let cookie = signed_in_as(&auth, "user");
    let app = TestApp::new(Some(auth));

    // `/api/controls` needs no data, so a 200 means the gate opened.
    let (status, body) = get(&app, "/api/controls", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("tonnetz"), "{body}");
}

#[tokio::test]
async fn a_nextcloud_user_who_is_not_on_the_list_is_refused() {
    // The allowlist narrows "any fleet Nextcloud account" to the people named.
    let auth = gate();
    let cookie = signed_in_as(&auth, "someone-else");
    let app = TestApp::new(Some(auth));

    let (status, body) = get(&app, "/api/controls", Some(&cookie)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(body.contains("someone-else"), "{body}");
}

#[tokio::test]
async fn a_cookie_signed_by_someone_else_does_not_open_the_gate() {
    // The cookie's shape without the secret must not pass.
    let forger = gate_with(&[(webauth::SESSION_SECRET_ENV, "a-different-secret")]);
    let cookie = signed_in_as(&forger, "user");
    let app = TestApp::new(Some(gate()));

    let (status, _) = get(&app, "/api/controls", Some(&cookie)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_health_check_stays_open() {
    // The cluster probes it before anyone signs in.
    let app = TestApp::new(Some(gate()));
    let (status, body) = get(&app, "/healthz", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "ok");
}

#[tokio::test]
async fn signing_in_sends_the_browser_to_nextcloud() {
    let app = TestApp::new(Some(gate()));
    let response = app
        .router
        .clone()
        .oneshot(
            Request::get("/login?return_to=/calibrate")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::FOUND);
    let location = response.headers()[header::LOCATION].to_str().unwrap();
    assert!(
        location.starts_with("https://dash.xinutec.org/"),
        "{location}"
    );
    assert!(location.contains("apps/oauth2/authorize"), "{location}");
    assert!(location.contains("response_type=code"), "{location}");
    // The state makes the callback refuse a request nobody started.
    assert!(location.contains("state="), "{location}");
}

#[tokio::test]
async fn a_callback_nobody_started_is_refused() {
    let app = TestApp::new(Some(gate()));
    let (status, body) = get(&app, "/auth/callback?code=abc&state=forged", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    // A page for the browser Nextcloud sent here, not the API's JSON.
    assert!(body.contains("Sign-in did not finish"), "{body}");
}

#[tokio::test]
async fn with_no_sign_in_configured_the_app_is_wide_open() {
    // Local development and every other test rely on the gate being opt-in.
    let app = TestApp::new(None);
    let (status, body) = get(&app, "/api/controls", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn with_no_sign_in_configured_there_is_nothing_to_sign_in_to() {
    // A /login to a Nextcloud nobody configured would look like a way in.
    let app = TestApp::new(None);
    for path in ["/login", "/auth/callback", "/api/me"] {
        let (status, _) = get(&app, path, None).await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "{path} exists without a gate"
        );
    }
}

#[tokio::test]
async fn who_am_i_answers_for_a_signed_in_user() {
    let auth = gate();
    let cookie = signed_in_as(&auth, "guest");
    let app = TestApp::new(Some(auth));

    let (status, body) = get(&app, "/api/me", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["uid"], "guest");
}

// ---- the credential itself ------------------------------------------------
//
// Straight at the pair that issues and reads a cookie: a 401 cannot say which
// of the ways a signed credential fails happened.

/// A moment far enough in the past that TTLs can be stepped over.
fn a_moment() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_hours(500_000)
}

fn session(user: &str) -> Session {
    Session {
        user_id: user.to_string(),
        display_name: user.to_string(),
    }
}

#[tokio::test]
async fn a_cookie_reads_back_as_the_person_it_was_issued_to() {
    let auth = gate();
    let now = a_moment();
    let token = auth.issue_session(&session("user"), now);
    assert_eq!(auth.read_session(&token, now), Some(session("user")));
}

#[tokio::test]
async fn a_cookie_signed_with_another_secret_reads_as_nothing() {
    let now = a_moment();
    let another = gate_with(&[(webauth::SESSION_SECRET_ENV, "another-secret")]);
    let token = another.issue_session(&session("x"), now);
    assert_eq!(gate().read_session(&token, now), None);
}

#[tokio::test]
async fn a_cookie_stops_being_accepted_once_it_expires() {
    // Seven days, checked by stepping over it rather than reading the constant.
    let auth = gate();
    let now = a_moment();
    let token = auth.issue_session(&session("user"), now);
    let a_week = Duration::from_hours(168);

    assert!(
        auth.read_session(&token, now + a_week - Duration::from_mins(1))
            .is_some()
    );
    assert_eq!(
        auth.read_session(&token, now + a_week + Duration::from_mins(1)),
        None
    );
}

#[tokio::test]
async fn a_payload_swapped_under_a_good_signature_is_refused() {
    // An edited payload under a valid MAC would let anyone become anyone.
    let auth = gate();
    let now = a_moment();
    let mine = auth.issue_session(&session("guest"), now);
    let theirs = auth.issue_session(&session("user"), now);
    let (my_payload, my_mac) = mine.split_once('.').expect("a two-part token");
    let (their_payload, their_mac) = theirs.split_once('.').expect("a two-part token");

    // Both halves are real, so this cannot pass by being malformed.
    assert!(auth.read_session(&mine, now).is_some());
    assert!(auth.read_session(&theirs, now).is_some());

    // Their identity, my signature, and the other way round.
    assert_eq!(
        auth.read_session(&format!("{their_payload}.{my_mac}"), now),
        None,
        "a payload lifted onto another signature was accepted"
    );
    assert_eq!(
        auth.read_session(&format!("{my_payload}.{their_mac}"), now),
        None
    );
}

#[tokio::test]
async fn rubbish_is_refused_rather_than_panicking() {
    // An attacker chooses this value: every malformed shape must answer "no".
    let auth = gate();
    let now = a_moment();
    for token in ["", ".", "a.b", "no-dot", "!!.??", "....", "ᚠ.ᚠ"] {
        assert_eq!(auth.read_session(token, now), None, "{token:?}");
    }
}

#[tokio::test]
async fn only_a_local_path_survives_as_a_return_target() {
    // Anything leaving this origin would make sign-in an open redirect.
    assert_eq!(
        utterance::webauth::safe_return_to(Some("/calibrate")),
        "/calibrate"
    );
    for hostile in [
        "//evil.example",
        "https://evil.example",
        "javascript:alert(1)",
        "",
    ] {
        assert_eq!(
            utterance::webauth::safe_return_to(Some(hostile)),
            "/",
            "{hostile}"
        );
    }
    assert_eq!(utterance::webauth::safe_return_to(None), "/");
}

/// Where a browser goes is decided by its URL parser, which drops tabs and
/// newlines and folds `\` to `/`: `/\t/evil` is `//evil`. So the check is the
/// destination as that parser resolves it, not the string's first characters.
#[test]
fn every_accepted_return_target_resolves_to_this_site() {
    let site = url::Url::parse("https://utterance.example/").unwrap();
    for attempt in [
        "/\t/evil.example",
        "/\n/evil.example",
        "/\r/evil.example",
        "/\\evil.example",
        "/\t\\evil.example",
        "/ /evil.example",
        "/take/abc?mapping=notes",
    ] {
        let dest = utterance::webauth::safe_return_to(Some(attempt));
        let landed = site.join(&dest).unwrap();
        assert_eq!(
            landed.host_str(),
            Some("utterance.example"),
            "{attempt:?} was let through as {dest:?}"
        );
    }
}

#[tokio::test]
async fn only_the_people_named_may_enter() {
    assert!(gate().permits("user"));
    assert!(!gate().permits("anyone"));
    assert!(!gate().permits(""));
}

#[tokio::test]
async fn a_server_call_presents_the_public_host_when_the_address_differs() {
    // In-cluster, the public name hairpins, so the call goes to the Service and
    // carries the public host, which Nextcloud checks.
    let auth = gate_with(&[
        (webauth::NC_BASE_URL_ENV, "https://dash.example"),
        (
            webauth::NC_INTERNAL_URL_ENV,
            "http://nextcloud-server.nextcloud.svc.cluster.local",
        ),
        (
            webauth::REDIRECT_URI_ENV,
            "https://utterance.example/auth/callback",
        ),
    ]);
    let (url, host) = auth.server_call("/ocs/v2.php/cloud/user");
    assert_eq!(
        url,
        "http://nextcloud-server.nextcloud.svc.cluster.local/ocs/v2.php/cloud/user"
    );
    assert_eq!(host.as_deref(), Some("dash.example"));

    // ...and no Host header when there is only one address.
    let same = gate_with(&[
        (webauth::NC_BASE_URL_ENV, "https://dash.example"),
        (webauth::NC_INTERNAL_URL_ENV, "https://dash.example"),
        (webauth::REDIRECT_URI_ENV, "https://x/cb"),
    ]);
    assert_eq!(
        same.server_call("/x"),
        ("https://dash.example/x".into(), None)
    );
}

#[tokio::test]
async fn the_authorize_url_escapes_what_it_interpolates() {
    // The redirect URI and the base64 state must be escaped, or the parameter
    // ends early.
    let auth = gate_with(&[
        (webauth::NC_BASE_URL_ENV, "https://dash.example"),
        (webauth::NC_INTERNAL_URL_ENV, "https://dash.example"),
        (
            webauth::REDIRECT_URI_ENV,
            "https://utterance.example/auth/callback",
        ),
    ]);
    let url = auth.authorize_url("a b&c");
    assert!(url.contains("state=a%20b%26c"), "{url}");
    assert!(
        url.contains("redirect_uri=https%3A%2F%2Futterance.example%2Fauth%2Fcallback"),
        "{url}"
    );
}

// ---- reading the configuration ------------------------------------------
//
// `from_vars` takes the lookup, so these decisions are testable without the
// process environment.

/// A lookup over a fixed table, standing in for the environment.
fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let owned: Vec<(String, String)> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    move |name| {
        owned
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    }
}

/// The four a gate needs.
fn configured() -> Vec<(&'static str, &'static str)> {
    vec![
        (webauth::SESSION_SECRET_ENV, "s3cret"),
        (webauth::CLIENT_ID_ENV, "client"),
        (webauth::CLIENT_SECRET_ENV, "shh"),
        (webauth::ALLOWED_USERS_ENV, "user"),
    ]
}

/// The gate `set` configures.
fn built(set: &[(&str, &str)]) -> WebAuth {
    WebAuth::from_vars(vars(set))
        .expect("a complete configuration")
        .expect("a gate")
}

#[test]
fn nothing_set_means_no_gate() {
    assert!(matches!(WebAuth::from_vars(vars(&[])), Ok(None)));
}

#[test]
fn a_half_set_configuration_is_refused_and_names_what_is_missing() {
    // Serving without the gate would open every recording to whoever finds the
    // host. Each of the four in turn, unset and then blank.
    for i in 0..configured().len() {
        let mut unset = configured();
        let (name, _) = unset.remove(i);
        let mut blank = configured();
        blank[i].1 = " ";
        for set in [unset, blank] {
            let refused = WebAuth::from_vars(vars(&set)).expect_err(name);
            assert_eq!(refused.missing, [name]);
            assert!(refused.to_string().contains(name), "{refused}");
        }
    }
}

#[test]
fn an_allowlist_of_only_separators_names_nobody() {
    let mut set = configured();
    set[3].1 = " , ,";
    let refused = WebAuth::from_vars(vars(&set)).expect_err("a gate that admits nobody");
    assert_eq!(refused.missing, [webauth::ALLOWED_USERS_ENV]);
}

#[test]
fn all_four_set_means_a_gate() {
    assert!(matches!(
        WebAuth::from_vars(vars(&configured())),
        Ok(Some(_))
    ));
}

#[test]
fn a_trailing_slash_does_not_double_up_in_a_url() {
    // A trailing slash would give Nextcloud a `//` path it redirects.
    let mut set = configured();
    set.push((webauth::NC_BASE_URL_ENV, "https://dash.example/"));
    let auth = built(&set);
    assert_eq!(
        auth.server_call("/ocs"),
        ("https://dash.example/ocs".into(), None)
    );
}

#[test]
fn without_an_internal_url_calls_go_to_the_public_one() {
    let mut set = configured();
    set.push((webauth::NC_BASE_URL_ENV, "https://dash.example"));
    let auth = built(&set);
    // No `Host` override, because there is only one address in play.
    assert_eq!(
        auth.server_call("/ocs"),
        ("https://dash.example/ocs".into(), None)
    );
}

#[test]
fn an_internal_url_is_where_the_call_goes_and_the_public_one_is_the_host() {
    // In-cluster, the public name hairpins to the node itself.
    let mut set = configured();
    set.push((webauth::NC_BASE_URL_ENV, "https://dash.example"));
    set.push((webauth::NC_INTERNAL_URL_ENV, "http://nextcloud.nc.svc/"));
    let auth = built(&set);
    assert_eq!(
        auth.server_call("/ocs"),
        (
            "http://nextcloud.nc.svc/ocs".into(),
            Some("dash.example".into())
        )
    );
}

#[test]
fn an_empty_internal_url_falls_back_rather_than_producing_a_hostless_call() {
    // Declared but blank in a manifest: not a URL of `/ocs`.
    let mut set = configured();
    set.push((webauth::NC_BASE_URL_ENV, "https://dash.example"));
    set.push((webauth::NC_INTERNAL_URL_ENV, ""));
    let auth = built(&set);
    assert_eq!(
        auth.server_call("/ocs"),
        ("https://dash.example/ocs".into(), None)
    );
}

#[test]
fn the_allowlist_is_split_trimmed_and_stripped_of_blanks() {
    // Hand-written in a manifest: spaces and a trailing comma must not refuse
    // the person named.
    let mut set = configured();
    set[3].1 = " user, guest ,, ";
    let auth = built(&set);
    assert!(auth.permits("user"));
    assert!(auth.permits("guest"));
    assert!(!auth.permits(""));
    assert!(!auth.permits("someone-else"));
}

/// Login CSRF (RFC 6749 §10.12): a state this server signed, fetched by another
/// browser from /login, is refused without this browser's sign-in cookie. With
/// it the callback gets past the state and stops at the missing code, before
/// any call to Nextcloud.
#[tokio::test]
async fn a_valid_state_from_another_browser_is_refused() {
    let app = TestApp::new(Some(gate()));
    let response = app
        .router
        .clone()
        .oneshot(Request::get("/login").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let location = response.headers()[header::LOCATION].to_str().unwrap();
    let state = location
        .split(['?', '&'])
        .find_map(|p| p.strip_prefix("state="))
        .expect("a state")
        .to_string();
    let pending = response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with("utterance_signin="))
        .expect("login sets the sign-in cookie")
        .to_string();
    assert!(pending.contains("HttpOnly"), "{pending}");
    let carried = pending.split(';').next().unwrap();

    let callback = format!("/auth/callback?state={state}");
    let (status, body) = get(&app, &callback, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, body) = get(&app, &callback, Some(carried)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

/// The proof the exchange demands is made only by a present `state` equal to
/// the one the browser carries.
#[test]
fn the_proof_is_made_only_by_a_present_matching_state() {
    use utterance::webauth::StateMatched;
    assert!(StateMatched::check("n0nce", "n0nce").is_some());
    assert!(StateMatched::check("", "").is_none());
    assert!(StateMatched::check("", "n0nce").is_none());
    assert!(StateMatched::check("nonce", "n0nce").is_none());
    assert!(StateMatched::check("n0nc", "n0nce").is_none());
}
