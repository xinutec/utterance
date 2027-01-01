//! HTTP routing table.

pub mod media;
pub mod music;
pub mod recordings;
pub mod telemetry;
pub mod voice;

use std::sync::Arc;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request};
use axum::http::{HeaderValue, header};
use axum::middleware::Next;
use axum::routing::{delete, get, post};
use tower::ServiceBuilder;
use tower_http::compression::CompressionLayer;
use tower_http::services::ServeDir;

use crate::http_trace;
use crate::state::AppState;
use crate::webauth::{self, WebAuth};

/// Largest accepted upload: roomy enough for a long take at 96 kHz; axum's 2 MB
/// default would reject an ordinary one.
const MAX_UPLOAD_BYTES: usize = 64 * 1024 * 1024;

/// Run `work` on tokio's blocking pool rather than on an async worker.
///
/// Every handler that touches the store, analysis or synthesis goes through
/// here. The pod gets two async workers (its CPU limit), and two renders run
/// inline would occupy both: measured, `/healthz` took 1.4 s during two renders
/// against 1 ms idle. A panic inside `work` is resumed, failing the request as
/// it would have inline.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|e| std::panic::resume_unwind(e.into_panic()))
}

/// How long a static file may be reused without asking again.
///
/// ⚠ **A name that outlives a deploy must revalidate.** Without `Cache-Control` a
/// client may keep `index.html` for days, and since it names the content-hashed
/// bundle, a deploy stays invisible; the same goes for the service worker and
/// everything else served under a fixed name. `no-cache` means "ask first"; the
/// `ETag` makes that a cheap 304. Only a hash in the name makes `immutable`
/// honest.
fn cache_control(path: &str) -> HeaderValue {
    // `main-HFJIWTLG.js`: a dash and eight capitals or digits before the dot.
    let hashed = path.rsplit('/').next().is_some_and(|name| {
        name.rsplit_once('.')
            .and_then(|(stem, _)| stem.rsplit_once('-'))
            .is_some_and(|(_, hash)| {
                hash.len() == 8
                    && hash
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            })
    });
    HeaderValue::from_static(if hashed {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    })
}

/// Label a static response with how long it may be kept.
///
/// ⚠ A 404 is not an asset: a year of `immutable` on a missing file stops the
/// client asking again. But a 304 is one, or every revalidation would turn into a
/// full fetch.
async fn label_static(request: Request, next: Next) -> axum::response::Response {
    let kept = cache_control(request.uri().path());
    let mut response = next.run(request).await;
    if !response.status().is_client_error() && !response.status().is_server_error() {
        response.headers_mut().insert(header::CACHE_CONTROL, kept);
    }
    response
}

/// Serve the app's page for a client-side route, and 404 anything that named a
/// file — a font answered with HTML is a silent 200. A file is a name with a
/// dot in its last segment; the heuristic beats listing the hashed assets.
fn spa(index: &str, path: &str) -> axum::response::Response {
    use axum::response::IntoResponse as _;

    if path
        .rsplit('/')
        .next()
        .is_some_and(|last| last.contains('.'))
    {
        return (axum::http::StatusCode::NOT_FOUND, "not found").into_response();
    }
    match std::fs::read_to_string(index) {
        Ok(page) => axum::response::Html(page).into_response(),
        Err(error) => {
            // A misconfigured deployment says so rather than serving a blank app.
            tracing::error!("the app's index could not be read: {error}");
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "no index").into_response()
        }
    }
}

/// The router. Sign-in is passed in rather than read from the environment, so a
/// test's gate does not leak into the others.
pub fn router(state: AppState, auth: Option<Arc<WebAuth>>) -> Router {
    let api = Router::new()
        .route(
            "/recordings",
            post(recordings::upload).get(recordings::list),
        )
        .route(
            "/recordings/{id}",
            get(recordings::detail)
                .patch(recordings::amend)
                .delete(recordings::delete),
        )
        .route(
            "/recordings/{id}/kept",
            get(recordings::kept).post(recordings::keep),
        )
        .route("/recordings/{id}/kept/{at}", delete(recordings::unkeep))
        .route("/recordings/{id}/cut", post(recordings::cut))
        .route("/recordings/{id}/part", get(music::part))
        .route("/recordings/{id}/difference", get(music::difference))
        .route("/voice", get(voice::summary))
        .route("/speaker/corners", get(voice::corners))
        .route("/controls", get(music::controls))
        .route("/telemetry", post(telemetry::record))
        // A piece is a quarter of a megabyte of digits, a third of that zipped.
        // Not the audio below, which is only slowed down by it.
        .layer(CompressionLayer::new())
        .route("/recordings/{id}/sound", get(recordings::sound))
        .route("/recordings/{id}/render", get(music::render))
        .route("/recordings/{id}/parts", get(music::parts))
        .route("/room", get(music::echoes))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES));

    // The API alone, so `/healthz` and the sign-in routes stay open.
    let api = match &auth {
        Some(gate) => {
            let gate = gate.clone();
            api.layer(axum::middleware::from_fn(move |request, next| {
                webauth::gate(gate.clone(), request, next)
            }))
        }
        None => api,
    };

    // Outside the gate: a later `layer` wraps earlier ones, and a refused
    // request is the one most worth a line.
    let api = api.layer(http_trace::layer());

    let mut app = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .nest("/api", api);

    // Only when the gate is up, and traced: a sign-in that fails silently is
    // undiagnosable.
    if let Some(gate) = auth {
        app = app.merge(webauth::routes(gate).layer(http_trace::layer()));
    }

    // The built bundle from the same origin, with index.html for client routes.
    // Unset in dev, where ng serve holds the app and proxies here.
    if let Some(dir) = state.cfg.static_dir.clone() {
        let index = dir.join("index.html").to_string_lossy().into_owned();
        let serve = ServeDir::new(&dir).fallback(get(move |uri: axum::http::Uri| {
            let index = index.clone();
            async move { spa(&index, uri.path()) }
        }));
        // The labels wrap the static service alone, not the API.
        app = app.fallback_service(
            ServiceBuilder::new()
                .layer(axum::middleware::from_fn(label_static))
                .service(serve),
        );
    }

    app.with_state(state)
}
