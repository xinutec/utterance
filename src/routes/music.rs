//! The music: what can be turned, the piece a setting makes, and what a listener
//! would notice between two.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, Uri};
use axum::response::Response;
use serde::{Deserialize, Serialize};
use utterance_analysis::stats::median;
use utterance_analysis::voiceprint::Voiceprint;
use utterance_hearing::audio::Audio;
use utterance_hearing::compare::{Verdict, compare, listen};
use utterance_mapping::mapping::{self, Mapping, Material};
use utterance_mapping::moods::MOODS;
use utterance_mapping::params::{KNOBS, Knob, KnobQuery, Params, bind_scale};
use utterance_mapping::score::Score;
use utterance_mapping::voice::Voice;
use utterance_realisation::arrange::{Arrangement, arrange};
use utterance_realisation::perform::{RENDER_RATE, Stereo};
use utterance_realisation::{loudness, perform, room, wav};

use super::{blocking, media};
use crate::error::AppError;
use crate::state::AppState;

/// Query string of the endpoints that need a speaker's musical world.
#[derive(Clone, Debug, Deserialize)]
pub struct VoiceParams {
    /// Recording to derive the scale and timbre from. Absent lets
    /// `crate::voice::calibrate` choose; present is how a listener disagrees.
    #[serde(default)]
    pub calibration: Option<String>,
    /// Which mappings to hear, comma separated. `field` (the default) and
    /// `tonnetz` make a texture, `notes` makes events; a texture and `notes`
    /// can sound together.
    #[serde(default)]
    pub mapping: Option<String>,
}

/// Everything a render depends on besides the take.
#[derive(Clone, Debug)]
pub struct Settings {
    mappings: Vec<Mapping>,
    calibration: Option<String>,
    knobs: Params,
}

impl Settings {
    fn new(params: VoiceParams, knobs: &KnobQuery) -> Result<Self, AppError> {
        let mappings = chosen_mappings(params.mapping.as_deref())?;
        // Refused rather than one silently losing.
        if let Some((one, other)) = mapping::rivals(&mappings) {
            return Err(AppError::BadRequest(format!(
                "{} and {} are two ways of making the same {} — ask for one",
                one.name(),
                other.name(),
                one.makes().name()
            )));
        }
        Ok(Self {
            mappings,
            calibration: params.calibration,
            knobs: knobs.params(),
        })
    }

    /// Every knob written out, moved or not: what somebody kept must go on sounding
    /// the way it did when a default is set elsewhere.
    pub fn in_full(&self) -> String {
        let mappings: Vec<&str> = self.mappings.iter().map(|m| m.name()).collect();
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("mapping", &mappings.join(","));
        if let Some(id) = &self.calibration {
            query.append_pair("calibration", id);
        }
        for knob in KNOBS {
            query.append_pair(knob.name.name(), &self.knobs.get(knob.name).to_string());
        }
        query.finish()
    }
}

/// Settings from a query string held as text: one of two to compare, or one to
/// keep.
pub fn settings(query: &str) -> Result<Settings, AppError> {
    let said = |e: &dyn std::fmt::Display| AppError::BadRequest(format!("those settings: {e}"));
    let uri: Uri = format!("/?{query}").parse().map_err(|e| said(&e))?;
    let Query(params) = Query::<VoiceParams>::try_from_uri(&uri).map_err(|e| said(&e))?;
    let Query(knobs) = Query::<KnobQuery>::try_from_uri(&uri).map_err(|e| said(&e))?;
    Settings::new(params, &knobs)
}

/// The mappings a query asked for, defaulting to `field`. Blanks are dropped,
/// so `field,` means `field`; an unknown name is refused rather than silently
/// replaced by the default.
fn chosen_mappings(asked: Option<&str>) -> Result<Vec<Mapping>, AppError> {
    let asked: Vec<&str> = asked
        .unwrap_or(Mapping::Field.name())
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();

    if asked.is_empty() {
        return Err(AppError::BadRequest("no mapping asked for".into()));
    }
    asked
        .into_iter()
        .map(|name| {
            Mapping::from_name(name).ok_or_else(|| {
                let known: Vec<&str> = Mapping::ALL.iter().map(|m| m.name()).collect();
                AppError::BadRequest(format!(
                    "no mapping called {name} — try {}, or several at once",
                    known.join(", ")
                ))
            })
        })
        .collect()
}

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
}

/// `GET /api/controls` — the knobs, their ranges and what each one does. The UI
/// builds its controls from this, so a knob added in Rust needs no UI change.
pub async fn controls() -> Json<Controls> {
    Json(Controls {
        // Forwarded, not copied. The table is the wire shape.
        knobs: utterance_mapping::params::KNOBS.to_vec(),
        mappings: Mapping::ALL
            .iter()
            .map(|m| MappingChoice {
                name: *m,
                label: m.label().to_string(),
                makes: m.makes(),
                about: m.about().to_string(),
            })
            .collect(),
        moods: MOODS
            .iter()
            .map(|m| MoodChoice {
                name: m.name.to_string(),
                about: m.about.to_string(),
                settings: m.settings(),
            })
            .collect(),
    })
}

/// The score some settings make of a take.
fn build(app: &AppState, id: &str, settings: &Settings) -> Result<Score, AppError> {
    let calibrated = app.voice(settings.calibration.as_deref())?;
    compose(&calibrated.voice, &app.store.voiceprint(id)?, settings)
}

fn compose(voice: &Voice, take: &Voiceprint, settings: &Settings) -> Result<Score, AppError> {
    // Refused before rendering: a mapping that cannot apply still produces a
    // score, with no field, which sounds like consonants over silence.
    if let Some(why) = settings.mappings.iter().find_map(|m| m.refusal(voice)) {
        return Err(AppError::Unplayable(why));
    }
    Ok(mapping::score(
        &settings.mappings,
        take,
        voice,
        settings.knobs,
    ))
}

/// Frames of a take in one point of its melody: 40 ms, which is two pixels as a page
/// draws it.
const MELODY_FRAMES: usize = 4;

/// A take as music, and what a page shows beside it.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Piece {
    pub arrangement: Arrangement,
    /// The notes there are, in cents above the tonic, as these settings tune them.
    pub scale: Vec<f32>,
    pub tonic_hz: f32,
    /// The melody the speaker sang or spoke, in hertz, spread evenly over the piece;
    /// nothing where they had no pitch.
    pub melody: Vec<Option<f32>>,
    /// Gain that plays the recording itself as loud as the piece.
    pub voice_gain: f32,
}

/// `GET /api/recordings/{id}/piece` — this take as music, for the browser to
/// perform. Made on demand, tens of milliseconds behind the hand that asked.
pub async fn piece(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Query(params): Query<VoiceParams>,
    Query(knobs): Query<KnobQuery>,
) -> Result<Json<Piece>, AppError> {
    let settings = Settings::new(params, &knobs)?;
    blocking(move || {
        let calibrated = app.voice(settings.calibration.as_deref())?;
        let voice = &calibrated.voice;
        let take = app.store.voiceprint(&id)?;
        let Params { notes, bind, .. } = settings.knobs;
        Ok(Json(Piece {
            arrangement: arrange(&compose(voice, &take, &settings)?),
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
            voice_gain: loudness::gain_to_match(&take.rms_db),
        }))
    })
    .await
}

/// `GET /api/recordings/{id}/render` — the same piece as a file to keep.
pub async fn render(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Query(params): Query<VoiceParams>,
    Query(knobs): Query<KnobQuery>,
) -> Result<Response, AppError> {
    let settings = Settings::new(params, &knobs)?;
    let (label, piece) = blocking(move || -> Result<_, AppError> {
        let label = app.store.meta(&id)?.label;
        Ok((label, arrange(&build(&app, &id, &settings)?)))
    })
    .await?;
    // `take.wav` played back is `take`, not `take.wav.wav`.
    let name = label.strip_suffix(".wav").unwrap_or(&label);
    let samples = perform::length(&piece);
    Ok(media::download(
        media::made_as_sent(move |send| {
            let sounds = perform::stretches(&piece).map(|sound| wav::samples(&sound));
            // To the end, or until nobody is downloading it any more.
            std::iter::once(wav::header(samples))
                .chain(sounds)
                .all(send);
        }),
        wav::size(samples),
        &format!("{name} (utterance)"),
    ))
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
    let (a, b) = (settings(&params.a)?, settings(&params.b)?);
    blocking(move || {
        let heard = |settings: &Settings| -> Result<_, AppError> {
            let piece = arrange(&build(&app, &id, settings)?);
            let from = params.at.clamp(0.0, 1.0) * piece.duration_s - EXCERPT_S / 2.0;
            let sound = perform::perform(&piece.excerpt(from, EXCERPT_S));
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
