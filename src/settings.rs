//! What somebody has chosen for a take, as text: one string is a link, a request, a mood
//! and a kept version, all the same.

use axum::extract::Query;
use axum::http::Uri;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use url::form_urlencoded::{self, Serializer};
use utterance_mapping::mapping::{self, Mapping};
use utterance_mapping::params::{KNOBS, KnobQuery, Params};
use utterance_mapping::path::Path;
use utterance_mapping::rounds::Returns;

use crate::error::AppError;
use crate::stretch::Stretch;

/// Parts there can be over the first one: a phone has to perform them all.
const MOST_OVER: usize = 7;

/// Rounds a piece can last.
const MOST_ROUNDS: u32 = 100;

/// Everything a piece depends on besides the take it is made from.
#[derive(Clone, Debug)]
pub struct Settings {
    /// How that take is played.
    pub first: Part,
    /// The recording that the scale and the timbre are derived from, or `None` to let
    /// `crate::voice::calibrate` choose.
    pub calibration: Option<String>,
    /// How many rounds of the first part the piece lasts.
    pub rounds: u32,
    /// What is played over it.
    pub over: Vec<Joined>,
}

/// How one take is played.
#[derive(Clone, Debug)]
pub struct Part {
    /// What it plays of its take, where that is not all of it.
    pub trim: Option<Stretch>,
    pub mappings: Vec<Mapping>,
    pub knobs: Params,
    /// The way it goes over the map as the piece goes by, if it does not stay where it is.
    pub path: Option<Path>,
    /// How loud against the other parts, 0..1.
    pub level: f32,
    pub muted: bool,
}

/// A take that is played over the first.
#[derive(Clone, Debug)]
pub struct Joined {
    pub take: String,
    pub part: Part,
    /// Rounds of the first part until it joins in.
    pub at: f32,
    pub returns: Returns,
}

/// What a query string says besides its knobs. A `part` is another one within it.
#[derive(Debug, Deserialize)]
struct Said {
    /// Which mappings to hear, comma separated. `field` (the default) and `tonnetz` make
    /// a texture, `notes` makes events; a texture and `notes` can sound together.
    mapping: Option<String>,
    calibration: Option<String>,
    rounds: Option<u32>,
    take: Option<String>,
    at: Option<f32>,
    #[serde(default)]
    returns: Returns,
    level: Option<f32>,
    #[serde(default)]
    muted: bool,
    path: Option<String>,
    trim: Option<String>,
}

/// One of the things a query string says.
fn said<T: DeserializeOwned>(query: &str) -> Result<T, AppError> {
    let why = |e: &dyn std::fmt::Display| AppError::BadRequest(format!("those settings: {e}"));
    let uri: Uri = format!("/?{query}").parse().map_err(|e| why(&e))?;
    let Query(said) = Query::try_from_uri(&uri).map_err(|e| why(&e))?;
    Ok(said)
}

impl Settings {
    pub fn read(query: &str) -> Result<Self, AppError> {
        let own: Said = said(query)?;
        let over = form_urlencoded::parse(query.as_bytes())
            .filter(|(name, _)| name == "part")
            .map(|(_, part)| Joined::read(&part))
            .collect::<Result<Vec<_>, _>>()?;
        if over.len() > MOST_OVER {
            return Err(AppError::BadRequest(format!(
                "a piece has at most {} parts",
                MOST_OVER + 1
            )));
        }
        Ok(Self {
            first: Part::read(query, &own)?,
            calibration: own.calibration,
            rounds: own.rounds.unwrap_or(1).clamp(1, MOST_ROUNDS),
            over,
        })
    }

    /// Every knob written out, moved or not: what somebody kept must go on sounding
    /// the way it did when a default is set elsewhere.
    pub fn in_full(&self) -> String {
        let mut query = Serializer::new(String::new());
        self.first.write(&mut query);
        if let Some(id) = &self.calibration {
            query.append_pair("calibration", id);
        }
        if self.rounds > 1 {
            query.append_pair("rounds", &self.rounds.to_string());
        }
        for joined in &self.over {
            query.append_pair("part", &joined.in_full());
        }
        query.finish()
    }
}

impl Joined {
    fn read(query: &str) -> Result<Self, AppError> {
        let own: Said = said(query)?;
        let part = Part::read(query, &own)?;
        let take = own
            .take
            .ok_or_else(|| AppError::BadRequest("a part has no take".into()))?;
        Ok(Self {
            take,
            part,
            at: own.at.unwrap_or(0.0).clamp(0.0, MOST_ROUNDS as f32),
            returns: own.returns,
        })
    }

    fn in_full(&self) -> String {
        let mut query = Serializer::new(String::new());
        query.append_pair("take", &self.take);
        query.append_pair("at", &self.at.to_string());
        if self.returns == Returns::Freely {
            query.append_pair("returns", "freely");
        }
        self.part.write(&mut query);
        query.finish()
    }
}

impl Part {
    fn read(query: &str, said_too: &Said) -> Result<Self, AppError> {
        let mappings = chosen_mappings(said_too.mapping.as_deref())?;
        // Refused rather than one silently losing.
        if let Some((one, other)) = mapping::rivals(&mappings) {
            return Err(AppError::BadRequest(format!(
                "{} and {} are two ways of making the same {} — ask for one",
                one.name(),
                other.name(),
                one.makes().name()
            )));
        }
        let path = said_too.path.as_deref().map(str::parse).transpose();
        let trim = said_too.trim.as_deref().map(str::parse).transpose();
        Ok(Self {
            trim: trim.map_err(AppError::BadRequest)?,
            path: path.map_err(AppError::BadRequest)?,
            mappings,
            knobs: said::<KnobQuery>(query)?.params(),
            level: said_too.level.unwrap_or(1.0).clamp(0.0, 1.0),
            muted: said_too.muted,
        })
    }

    fn write(&self, query: &mut Serializer<'_, String>) {
        let mappings: Vec<&str> = self.mappings.iter().map(|m| m.name()).collect();
        query.append_pair("mapping", &mappings.join(","));
        for knob in KNOBS {
            query.append_pair(knob.name.name(), &self.knobs.get(knob.name).to_string());
        }
        if let Some(trim) = &self.trim {
            query.append_pair("trim", &trim.to_string());
        }
        if let Some(path) = &self.path {
            query.append_pair("path", &path.to_string());
        }
        if self.level < 1.0 {
            query.append_pair("level", &self.level.to_string());
        }
        if self.muted {
            query.append_pair("muted", "true");
        }
    }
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
