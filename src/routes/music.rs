//! The music: what can be turned, the piece a setting makes, and what a listener
//! would notice between two.

use axum::Json;
use axum::extract::{Path, Query, RawQuery, State};
use axum::http::HeaderMap;
use axum::response::Response;
use serde::{Deserialize, Serialize};
use utterance_analysis::stats::median;
use utterance_hearing::audio::Audio;
use utterance_hearing::compare::{Verdict, compare, listen};
use utterance_mapping::map::{SHEETS, Sheets};
use utterance_mapping::mapping::{Mapping, Material};
use utterance_mapping::moods::{MOODS, Mood, ROLES};
use utterance_mapping::params::{KNOBS, Knob, Params, bind_scale};
use utterance_realisation::perform::{RENDER_RATE, Stereo};
use utterance_realisation::piece::{Loop, Piece};
use utterance_realisation::{loudness, perform, room, wav};

use super::{blocking, media};
use crate::error::AppError;
use crate::piece::Making;
use crate::settings::Settings;
use crate::state::AppState;

/// One mapping a render may ask for, with the label and blurb a UI offers it by.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct MappingChoice {
    pub name: Mapping,
    pub label: String,
    /// The material this mapping makes. Two of a kind cannot sound together, so
    /// the UI turns one off when the other is chosen.
    pub makes: Material,
    pub about: String,
}

/// A place to start: settings that go together, by a name.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct MoodChoice {
    pub name: String,
    pub about: String,
    /// A render's query string, as a kept setting is.
    pub settings: String,
}

/// Everything a person can turn, described by the code that obeys it.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Controls {
    pub knobs: Vec<Knob>,
    pub mappings: Vec<MappingChoice>,
    pub moods: Vec<MoodChoice>,
    /// What a part can be to the one it plays over.
    pub roles: Vec<MoodChoice>,
    /// How much of what the knobs carry a sound through fits on the map.
    pub map: Sheets,
}

impl From<&Mood> for MoodChoice {
    fn from(mood: &Mood) -> Self {
        Self {
            name: mood.name.to_string(),
            about: mood.about.to_string(),
            settings: mood.settings(),
        }
    }
}

/// `GET /api/controls` — the knobs, their ranges and what each one does. The UI
/// builds its controls from this, so a knob added in Rust needs no UI change.
pub async fn controls() -> Json<Controls> {
    Json(Controls {
        // Forwarded, not copied. The table is the wire shape.
        knobs: KNOBS.to_vec(),
        mappings: Mapping::ALL
            .iter()
            .map(|m| MappingChoice {
                name: *m,
                label: m.label().to_string(),
                makes: m.makes(),
                about: m.about().to_string(),
            })
            .collect(),
        moods: MOODS.iter().map(MoodChoice::from).collect(),
        roles: ROLES.iter().map(MoodChoice::from).collect(),
        map: SHEETS,
    })
}

/// Frames of a take in one point of its melody: 40 ms, which is two pixels as a page
/// draws it.
const MELODY_FRAMES: usize = 4;

/// One part of a piece, and what a page shows beside it.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Part {
    /// Seconds until the whole piece begins again, and this with it.
    pub duration_s: f32,
    pub plays: Loop,
    /// The notes there are, in cents above the tonic, as these settings tune them.
    pub scale: Vec<f32>,
    pub tonic_hz: f32,
    /// The melody the speaker sang or spoke, in hertz, spread evenly over once through
    /// it; nothing where they had no pitch.
    pub melody: Vec<Option<f32>>,
    /// How long once through it is, though the piece may end before it does.
    pub round_s: f32,
    /// For each arrangement: how far through the recording it is, 0..1, every quarter of a
    /// second. Empty where it goes by evenly.
    #[serde(serialize_with = "ten_thousandths")]
    pub through: Vec<Vec<f32>>,
    /// Gain that plays the recording itself as loud as the part.
    pub voice_gain: f32,
}

/// A tenth of a thousandth of a take is a few milliseconds.
fn ten_thousandths<S: serde::Serializer>(all: &[Vec<f32>], out: S) -> Result<S::Ok, S::Error> {
    let rounded = |v: &f32| (f64::from(*v) * 1e4).round() / 1e4;
    out.collect_seq(
        all.iter()
            .map(|one| one.iter().map(rounded).collect::<Vec<f64>>()),
    )
}

/// `GET /api/recordings/{id}/part` — this take as music, for the browser to perform; or
/// with a `part` in its settings that one, as it plays over this take. Made on demand,
/// tens of milliseconds behind the hand that asked.
pub async fn part(
    State(app): State<AppState>,
    Path(id): Path<String>,
    RawQuery(query): RawQuery,
) -> Result<Json<Part>, AppError> {
    let settings = Settings::read(&query.unwrap_or_default())?;
    if settings.over.len() > 1 {
        return Err(AppError::BadRequest("one part at a time".into()));
    }
    blocking(move || {
        let calibrated = app.voice(settings.calibration.as_deref())?;
        let voice = &calibrated.voice;
        let making = Making::of(&id, &settings, voice, &app.store)?;
        let (take, own, played) = match settings.over.first() {
            Some(joined) => (&joined.take, &joined.part, making.joined(joined)?),
            None => (&id, &settings.first, making.first()),
        };
        let take = app.store.voiceprint(take)?;
        let Params { notes, bind, .. } = own.knobs;
        Ok(Json(Part {
            duration_s: making.duration_s(),
            plays: played.plays,
            through: played.through,
            scale: bind_scale(&voice.tuning.scale(notes), bind)
                .iter()
                .map(|d| d.cents)
                .collect(),
            tonic_hz: voice.tonic_hz,
            melody: take
                .pitch
                .hz
                .chunks(MELODY_FRAMES)
                .map(|frames| median(&frames.iter().flatten().copied().collect::<Vec<_>>()))
                // Whole hertz show as steps in a low voice drawn large.
                .map(|hz| hz.map(|hz| (hz * 10.0).round() / 10.0))
                .collect(),
            round_s: played.round_s,
            voice_gain: loudness::gain_to_match(&take.rms_db),
        }))
    })
    .await
}

/// `GET /api/recordings/{id}/render` — the whole piece as a file to keep.
pub async fn render(
    State(app): State<AppState>,
    Path(id): Path<String>,
    RawQuery(query): RawQuery,
) -> Result<Response, AppError> {
    let settings = Settings::read(&query.unwrap_or_default())?;
    let (label, piece) = blocking(move || -> Result<_, AppError> {
        Ok((app.store.meta(&id)?.label, whole(&app, &id, &settings)?))
    })
    .await?;
    // `take.wav` played back is `take`, not `take.wav.wav`.
    let name = label.strip_suffix(".wav").unwrap_or(&label);
    // Until the room is quiet again.
    let seconds = piece.ends_s() + room::LENGTH_S;
    let samples = perform::length(seconds);
    Ok(media::download(
        media::made_as_sent(move |send| {
            let sounds = perform::stretches(&piece, seconds).map(|sound| wav::samples(&sound));
            // To the end, or until nobody is downloading it any more.
            std::iter::once(wav::header(samples))
                .chain(sounds)
                .all(send);
        }),
        wav::size(samples),
        &format!("{name} (utterance)"),
    ))
}

/// Everything these settings make of a take.
fn whole(app: &AppState, id: &str, settings: &Settings) -> Result<Piece, AppError> {
    let calibrated = app.voice(settings.calibration.as_deref())?;
    Making::of(id, settings, &calibrated.voice, &app.store)?.whole()
}

/// `GET /api/room` — how the room answers a click, for the browser to ring its own
/// performance with. Each ear is scaled to its loudest: 16 bits would lose the
/// tail of the real one, and its energy is one by definition.
pub async fn echoes(headers: HeaderMap) -> Response {
    let sound = blocking(|| {
        let [left, right] = room::echoes().each_ref().map(|ear| {
            let peak = ear.iter().fold(0.0f32, |most, x| most.max(x.abs()));
            ear.iter()
                .map(|x| x / peak.max(f32::MIN_POSITIVE))
                .collect()
        });
        wav::encode(&Stereo { left, right })
    })
    .await;
    media::revalidated(sound, &headers)
}

/// Seconds of a piece compared: enough to hear a chord change, and few enough to
/// answer while somebody waits.
const EXCERPT_S: f32 = 8.0;

/// Query string of `GET /api/recordings/{id}/difference`.
#[derive(Debug, Deserialize)]
pub struct DifferenceParams {
    /// The two settings, each a whole query string.
    pub a: String,
    pub b: String,
    /// Where in the piece to listen, as a share of it.
    #[serde(default)]
    pub at: f32,
}

/// What a listener would notice going from one setting to another.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Noticed {
    pub verdict: Verdict,
    /// The qualities that changed, plainest first: "brighter", "less bass".
    pub words: Vec<&'static str>,
}

/// `GET /api/recordings/{id}/difference` — what somebody would notice between two
/// settings, by the ear model of `utterance-hearing`.
pub async fn difference(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Query(params): Query<DifferenceParams>,
) -> Result<Json<Noticed>, AppError> {
    let (a, b) = (Settings::read(&params.a)?, Settings::read(&params.b)?);
    blocking(move || {
        let heard = |settings: &Settings| -> Result<_, AppError> {
            let piece = whole(&app, &id, settings)?;
            let from = params.at.clamp(0.0, 1.0) * piece.duration_s - EXCERPT_S / 2.0;
            let sound = perform::perform(&piece.excerpt(from, EXCERPT_S), EXCERPT_S);
            Ok(listen(&Audio {
                rate: RENDER_RATE,
                channels: vec![sound.left, sound.right],
            }))
        };
        let (a, b) = std::thread::scope(|scope| {
            let a = scope.spawn(|| heard(&a));
            (
                a.join().unwrap_or_else(|e| std::panic::resume_unwind(e)),
                heard(&b),
            )
        });
        let found = compare(&a?, &b?);
        Ok(Json(Noticed {
            verdict: found.verdict,
            words: found.words(),
        }))
    })
    .await
}
