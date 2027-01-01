//! The takes: storing, listing, naming and playing back what was recorded.

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::response::Response;
use serde::{Deserialize, Serialize};
use utterance_analysis::voiceprint::Voiceprint;
use utterance_realisation::wav;

use super::{blocking, media};
use crate::error::AppError;
use crate::piece;
use crate::settings::Settings;
use crate::state::AppState;
use crate::store::{Kept, RecordingMeta, Role};

/// Longest name a take or a kept setting may have, and longest settings.
const MAX_NAME: usize = 120;
const MAX_SETTINGS: usize = 8_000;

/// Query string of `POST /api/recordings`.
#[derive(Debug, Deserialize)]
pub struct UploadParams {
    /// Human label for the take. Optional; the id is used when absent.
    #[serde(default)]
    pub label: Option<String>,
    /// Whether this take defines the speaker or is only material to render.
    /// Absent means material: an upload that did not say what it was for must
    /// not shape the sound world.
    #[serde(default)]
    pub role: Role,
}

/// A recording and everything measured in it.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RecordingDetail {
    pub meta: RecordingMeta,
    pub voiceprint: Voiceprint,
}

/// `POST /api/recordings?label=…` — body is the raw WAV file. Analysed before
/// answering: seconds at most, which a job queue would not be worth.
pub async fn upload(
    State(app): State<AppState>,
    Query(params): Query<UploadParams>,
    body: Bytes,
) -> Result<Json<RecordingMeta>, AppError> {
    if body.is_empty() {
        return Err(AppError::BadRequest("request body was empty".into()));
    }

    blocking(move || {
        let voiceprint = utterance_analysis::analyse_wav(&body)?;
        let meta = app.store.put(
            &body,
            params.label.as_deref().unwrap_or_default(),
            &voiceprint,
            params.role,
        )?;
        tracing::info!(
            "stored {} ({:.1}s, {:.0}% voiced, {} onsets)",
            meta.id,
            meta.duration_s,
            meta.voiced_fraction * 100.0,
            meta.onset_count
        );
        Ok(Json(meta))
    })
    .await
}

/// `GET /api/recordings` — every stored recording, newest first.
pub async fn list(State(app): State<AppState>) -> Result<Json<Vec<RecordingMeta>>, AppError> {
    blocking(move || Ok(Json(app.store.list()?))).await
}

/// `GET /api/recordings/{id}` — one recording with its voiceprint.
pub async fn detail(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<RecordingDetail>, AppError> {
    blocking(move || {
        Ok(Json(RecordingDetail {
            meta: app.store.meta(&id)?,
            voiceprint: app.store.voiceprint(&id)?,
        }))
    })
    .await
}

/// `GET /api/recordings/{id}/sound` — the recording as a page plays it under the music: in
/// one channel, at the rate of everything else there.
pub async fn sound(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, AppError> {
    let sound = blocking(move || piece::sound(&app.store, &id)).await?;
    let file = [wav::header(sound.len(), 1), wav::written(&sound)].concat();
    Ok(media::lasting(file))
}

/// Body of `POST /api/recordings/{id}/cut`: what to keep of it, in seconds.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cut {
    pub from_s: f32,
    pub to_s: f32,
}

/// What is added to the name of a take for the one cut from it.
const CUT: &str = ", cut";

/// `POST /api/recordings/{id}/cut` — a piece of a take, as another take. The one it is from
/// stays as it is, so that a wrong cut costs nothing. It is material, whatever that one is
/// for: two of the same vowel would count twice.
pub async fn cut(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Cut>,
) -> Result<Json<RecordingMeta>, AppError> {
    if body.from_s >= body.to_s {
        return Err(AppError::BadRequest(
            "a cut has to end after it begins".into(),
        ));
    }
    blocking(move || {
        let whole = app.store.meta(&id)?;
        let audio = utterance_analysis::wav::cut(&app.store.audio(&id)?, body.from_s, body.to_s)?;
        let voiceprint = utterance_analysis::analyse_wav(&audio)?;
        let label = format!("{}{CUT}", whole.label.trim_end_matches(CUT));
        Ok(Json(app.store.put(
            &audio,
            &label,
            &voiceprint,
            Role::Material,
        )?))
    })
    .await
}

/// Body of `PATCH /api/recordings/{id}`: what to change, and nothing else.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Amendment {
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub role: Option<Role>,
}

/// `PATCH /api/recordings/{id}` — rename a take, or say what it is for.
pub async fn amend(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Amendment>,
) -> Result<Json<RecordingMeta>, AppError> {
    if let Some(label) = &body.label {
        check_name(label)?;
    }
    blocking(move || {
        Ok(Json(app.store.amend(
            &id,
            body.label.as_deref(),
            body.role,
        )?))
    })
    .await
}

/// `DELETE /api/recordings/{id}`.
pub async fn delete(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Deleted>, AppError> {
    blocking(move || {
        app.store.delete(&id)?;
        Ok(Json(Deleted { id }))
    })
    .await
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Deleted {
    pub id: String,
}

/// `GET /api/recordings/{id}/kept` — settings somebody liked for a take, newest
/// first.
pub async fn kept(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Vec<Kept>>, AppError> {
    blocking(move || Ok(Json(app.store.kept(&id)?))).await
}

/// Body of `POST /api/recordings/{id}/kept`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Keep {
    pub name: String,
    pub settings: String,
}

/// `POST /api/recordings/{id}/kept` — keep settings under a name.
pub async fn keep(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Keep>,
) -> Result<Json<Vec<Kept>>, AppError> {
    let name = check_name(&body.name)?.to_string();
    if body.settings.len() > MAX_SETTINGS {
        return Err(AppError::BadRequest("those settings are too long".into()));
    }
    // Kept to be played again, so they must be playable now.
    let settings = Settings::read(&body.settings)?.in_full();
    blocking(move || Ok(Json(app.store.keep(&id, &name, &settings)?))).await
}

/// `DELETE /api/recordings/{id}/kept/{at}` — let go of the ones kept at that time.
pub async fn unkeep(
    State(app): State<AppState>,
    Path((id, at)): Path<(String, u64)>,
) -> Result<Json<Vec<Kept>>, AppError> {
    blocking(move || Ok(Json(app.store.unkeep(&id, at)?))).await
}

fn check_name(name: &str) -> Result<&str, AppError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(AppError::BadRequest(format!(
            "a name is between one and {MAX_NAME} characters"
        )));
    }
    Ok(name)
}
