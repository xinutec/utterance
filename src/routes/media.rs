//! Serving bytes a browser plays or keeps.

use axum::body::Body;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};

/// Serve sound that never changes under its name.
pub fn lasting(wav: Vec<u8>) -> Response {
    let about = [
        (header::CONTENT_TYPE, "audio/wav"),
        (
            header::CACHE_CONTROL,
            "private, max-age=31536000, immutable",
        ),
    ];
    (about, wav).into_response()
}

/// A body made while it is being sent, so that what is long needs no more memory than
/// what is short. `make` hands over one part after another, and is told with each
/// whether anybody still wants the next.
pub fn made_as_sent(make: impl FnOnce(&mut dyn FnMut(Vec<u8>) -> bool) + Send + 'static) -> Body {
    // One part ahead of whoever is downloading, and no more.
    let (sender, mut parts) = tokio::sync::mpsc::channel(1);
    tokio::task::spawn_blocking(move || {
        make(&mut |part| sender.blocking_send(part).is_ok());
    });
    Body::from_stream(futures_util::stream::poll_fn(move |cx| {
        let part = std::task::ready!(parts.poll_recv(cx));
        std::task::Poll::Ready(part.map(Ok::<Vec<u8>, std::convert::Infallible>))
    }))
}

/// Serve a file to be saved under a name a person would recognise.
pub fn download(body: Body, size: usize, kind: &str, name: &str) -> Response {
    // Header values are ASCII: the plain name for old clients loses what is not,
    // and the encoded one, which every current browser prefers, keeps it.
    let plain: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " -_().".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    (
        [
            (header::CONTENT_TYPE, kind.to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{encoded}"),
            ),
            // It follows the mapping, which changes with the code.
            (header::CACHE_CONTROL, "private, no-store".to_string()),
            // Known before any of it is made: how far along it is, and whether it all came.
            (header::CONTENT_LENGTH, size.to_string()),
        ],
        body,
    )
        .into_response()
}

/// Serve sound that changes only with the program: asked about each time, and
/// usually unchanged.
pub fn revalidated(wav: Vec<u8>, headers: &HeaderMap) -> Response {
    let digest = Sha256::digest(&wav);
    let tag = format!("\"{:x}\"", u128::from_be_bytes(first_half(&digest.into())));
    let current = headers
        .get(header::IF_NONE_MATCH)
        .is_some_and(|held| held.as_bytes() == tag.as_bytes());
    let about = [
        (header::CONTENT_TYPE, "audio/wav".to_string()),
        (header::CACHE_CONTROL, "private, no-cache".to_string()),
        (header::ETAG, tag),
    ];
    if current {
        (StatusCode::NOT_MODIFIED, about).into_response()
    } else {
        (about, wav).into_response()
    }
}

fn first_half(digest: &[u8; 32]) -> [u8; 16] {
    std::array::from_fn(|i| digest[i])
}
