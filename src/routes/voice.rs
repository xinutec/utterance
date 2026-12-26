//! The speaker: the scale and timbre their takes imply, and where their vowels
//! sit.

use axum::Json;
use axum::extract::{Query, State};
use serde::{Deserialize, Serialize};
use utterance_analysis::speaker::Corner;
use utterance_mapping::mapping::Mapping;
use utterance_mapping::params::{KnobQuery, bind_scale};

use super::blocking;
use crate::calibration::CalibrationStep;
use crate::error::AppError;
use crate::state::AppState;
use crate::voice;

/// One note of the speaker's derived scale, as the browser sees it: cents
/// rounded, roughness left out.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ScaleDegree {
    pub cents: f32,
    pub ratio: f32,
    /// How firmly this is a note (`utterance_mapping::tuning::Degree::depth`).
    pub depth: f32,
}

/// Something this voice cannot play, and why.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    pub mapping: Mapping,
    pub why: String,
}

/// The musical world derived from a speaker's recordings.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct VoiceSummary {
    /// Where the music centres — this speaker's median pitch.
    pub tonic_hz: f32,
    /// The scale as these settings play it, rising from the tonic.
    pub scale: Vec<ScaleDegree>,
    /// Every note there is to choose from, where the voice puts it.
    pub notes: Vec<ScaleDegree>,
    /// How rough each interval up to the octave sounds in this voice, one value per
    /// ten cents: the notes are its dips.
    pub roughness: Vec<f32>,
    /// Which recording the scale was derived from.
    pub calibration_id: String,
    pub calibration_label: String,
    /// The recordings that define the voice.
    pub takes: usize,
    /// Mappings this voice cannot be played through.
    pub refusals: Vec<Refusal>,
}

/// Query string of `GET /api/voice`, beside the knobs.
#[derive(Debug, Deserialize)]
pub struct VoiceParams {
    /// Recording to derive the scale and timbre from. Absent lets
    /// `crate::voice::calibrate` choose; present is how a listener disagrees.
    #[serde(default)]
    pub calibration: Option<String>,
}

/// `GET /api/voice` — the scale and tonic the speaker's takes imply.
pub async fn summary(
    State(app): State<AppState>,
    Query(params): Query<VoiceParams>,
    Query(query): Query<KnobQuery>,
) -> Result<Json<VoiceSummary>, AppError> {
    let knobs = query.params();
    let calibrated = blocking(move || app.voice(params.calibration.as_deref())).await?;
    let (voice, tuning) = (&calibrated.voice, &calibrated.voice.tuning);
    let shown = |degrees: &[utterance_mapping::tuning::Degree]| -> Vec<ScaleDegree> {
        degrees
            .iter()
            .map(|d| ScaleDegree {
                cents: d.cents,
                ratio: d.ratio,
                depth: d.depth,
            })
            .collect()
    };

    Ok(Json(VoiceSummary {
        tonic_hz: voice.tonic_hz,
        // As a render plays it: the scale shown is the scale heard.
        scale: shown(&bind_scale(&tuning.scale(knobs.notes), knobs.bind)),
        notes: shown(&tuning.degrees[..tuning.degrees.len() - 1]),
        roughness: tuning.curve.iter().step_by(10).copied().collect(),
        calibration_id: calibrated.source.id.clone(),
        calibration_label: calibrated.source.label.clone(),
        takes: calibrated.profile.takes,
        refusals: Mapping::ALL
            .into_iter()
            .filter_map(|mapping| {
                let why = mapping.refusal(voice)?;
                Some(Refusal { mapping, why })
            })
            .collect(),
    }))
}

/// Where one of this speaker's held vowels actually sat, with the step it was
/// recorded for — "ee" is what the person was asked to say.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SpeakerCorner {
    pub step: CalibrationStep,
    pub corner: Corner,
    pub f1_hz: f32,
    pub f2_hz: f32,
    /// Interquartile spread across the take, in Hz — how still the vowel was held.
    pub f1_spread_hz: f32,
    pub f2_spread_hz: f32,
    /// Frames the centre was measured over.
    pub frames: usize,
}

/// Where this speaker's vowel space actually has its corners.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SpeakerCorners {
    /// One per corner step recorded, front to back. Empty until they exist.
    pub corners: Vec<SpeakerCorner>,
}

/// `GET /api/speaker/corners` — this speaker's own vowel corners.
///
/// Not part of `/api/voice`: a chart wants them even when the takes are too
/// short to derive a scale from.
pub async fn corners(State(app): State<AppState>) -> Result<Json<SpeakerCorners>, AppError> {
    let corners = blocking(move || voice::corners(&app.store)).await?;
    Ok(Json(SpeakerCorners {
        corners: corners
            .into_iter()
            .map(|c| SpeakerCorner {
                step: c.step,
                corner: c.corner,
                f1_hz: c.measured.f1_hz,
                f2_hz: c.measured.f2_hz,
                f1_spread_hz: c.measured.f1_spread_hz,
                f2_spread_hz: c.measured.f2_spread_hz,
                frames: c.measured.frames,
            })
            .collect(),
    }))
}
