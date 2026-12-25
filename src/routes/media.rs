//! Serving bytes a browser plays or keeps.

use axum::body::Body;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};

/// Serve a stored recording so a browser can seek in it.
///
/// An `<audio>` element only moves its playhead to a position it can fetch, and
/// without `Accept-Ranges` it cannot ask — so a seek is silently dropped and the
/// page looks broken.
pub fn seekable(bytes: Vec<u8>, headers: &HeaderMap) -> Response {
    let total = bytes.len() as u64;
    let common = [
        (header::CONTENT_TYPE, "audio/wav"),
        // A recording's file never changes under its id.
        (
            header::CACHE_CONTROL,
            "private, max-age=31536000, immutable",
        ),
        // Advertised even on a full response: it is how the element learns that
        // seeking is available.
        (header::ACCEPT_RANGES, "bytes"),
    ];
    let range = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|r| parse_range(r, total));
    let Some((start, end)) = range else {
        return (common, bytes).into_response();
    };
    (
        StatusCode::PARTIAL_CONTENT,
        common,
        [(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{total}"),
        )],
        bytes[start as usize..=end as usize].to_vec(),
    )
        .into_response()
}

/// The inclusive byte range a `Range` header asks for, if we serve it.
///
/// Only the single-range `bytes=start-end` forms, which is all a media element
/// sends; anything else gets the whole file, which is correct if wasteful.
fn parse_range(header: &str, total: u64) -> Option<(u64, u64)> {
    let spec = header.strip_prefix("bytes=")?;
    if spec.contains(',') || total == 0 {
        return None;
    }
    let (from, to) = spec.split_once('-')?;

    let (start, end) = match (from.trim(), to.trim()) {
        // `bytes=-500`: the last 500 bytes.
        ("", last) => {
            let len: u64 = last.parse().ok()?;
            (total.saturating_sub(len), total - 1)
        }
        (first, "") => (first.parse().ok()?, total - 1),
        (first, last) => (
            first.parse().ok()?,
            last.parse::<u64>().ok()?.min(total - 1),
        ),
    };

    (start <= end && start < total).then_some((start, end))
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

/// Serve a WAV to be saved under a name a person would recognise.
pub fn download(body: Body, size: usize, name: &str) -> Response {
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
            (header::CONTENT_TYPE, "audio/wav".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{plain}.wav\"; filename*=UTF-8''{encoded}.wav"),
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
