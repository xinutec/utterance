//! The mappings, as a closed set.
//!
//! An enum rather than names, so a misspelling cannot compile. A variant added
//! here fails to compile until it says what it makes and how it sounds, and the
//! route that combines them never names one.

use serde::{Deserialize, Serialize};
use utterance_analysis::voiceprint::Voiceprint;

use crate::course::Course;
use crate::lattice::Lattice;
use crate::score::Score;
use crate::streams::Streams;
use crate::voice::Voice;
use crate::{consonants, field, notes, tonnetz};

/// What a mapping produces, and so what it competes for: a score holds one field
/// and one list of events. Clashes follow from the material, so a new mapping
/// needs no new rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum Material {
    /// The continuously sounding layer.
    Texture,
    /// Discrete events at onsets.
    Events,
}

impl Material {
    /// The wire spelling, for a refusal that has to name what clashed.
    pub fn name(self) -> &'static str {
        match self {
            Material::Texture => "texture",
            Material::Events => "events",
        }
    }
}

/// One mapping a render may ask for. [`Mapping::name`] restates serde's spelling
/// for error messages and URLs; `name_round_trips_through_serde` holds them
/// together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum Mapping {
    Field,
    Tonnetz,
    Notes,
}

impl Mapping {
    /// Every mapping, in the order a UI offers them. A sized array, so adding a
    /// variant fails to compile until it is listed.
    pub const ALL: [Mapping; 3] = [Mapping::Field, Mapping::Tonnetz, Mapping::Notes];

    /// The wire spelling, from the same serde attribute that writes it.
    pub fn name(self) -> &'static str {
        match self {
            Mapping::Field => "field",
            Mapping::Tonnetz => "tonnetz",
            Mapping::Notes => "notes",
        }
    }

    /// The wire spelling read back through serde, or `None` for a name no
    /// mapping has.
    pub fn from_name(name: &str) -> Option<Self> {
        use serde::de::value::StrDeserializer;
        Self::deserialize(StrDeserializer::<serde::de::value::Error>::new(name)).ok()
    }

    /// What to call it in front of a person.
    pub fn label(self) -> &'static str {
        match self {
            Mapping::Field => "Flow",
            Mapping::Tonnetz => "Chords",
            Mapping::Notes => "Bells",
        }
    }

    /// The material it makes, and so what it cannot be heard beside.
    pub fn makes(self) -> Material {
        match self {
            Mapping::Field | Mapping::Tonnetz => Material::Texture,
            Mapping::Notes => Material::Events,
        }
    }

    /// What it does, for someone deciding whether to pick it.
    pub fn about(self) -> &'static str {
        match self {
            Mapping::Field => "The tones slide with the voice and never stop.",
            Mapping::Tonnetz => {
                "Chords built from the two clearest intervals of the voice. They hold \
                 while the mouth holds, and change a note or two at a time."
            }
            Mapping::Notes => "A struck note, left to ring, each time the voice moves to another.",
        }
    }

    /// Why this voice cannot be played this way, if it cannot. Only the lattice can
    /// fail: it needs two intervals pointing different ways, where the others play
    /// whatever notes there are.
    pub fn refusal(self, voice: &Voice) -> Option<String> {
        match self {
            Mapping::Field | Mapping::Notes => None,
            Mapping::Tonnetz => Lattice::from_tuning(&voice.tuning)
                .err()
                .map(|why| format!("{} cannot be played from this voice: {why}", self.label())),
        }
    }
}

/// The first two mappings asked for that make the same material, and so cannot both
/// be heard. The same one twice is only redundant.
pub fn rivals(chosen: &[Mapping]) -> Option<(Mapping, Mapping)> {
    chosen.iter().enumerate().find_map(|(i, one)| {
        chosen[i + 1..]
            .iter()
            .find(|other| *other != one && other.makes() == one.makes())
            .map(|other| (*one, *other))
    })
}

/// Everything a take sounds like through the mappings chosen, one of each material
/// at most, with the speaker's own consonants.
///
/// How high it is and how it is tuned do not change on the way. The room is the one it has on
/// the whole: how that changes is for whoever levels the piece.
pub fn score(
    chosen: &[Mapping],
    vp: &Voiceprint,
    voice: &Voice,
    course: impl Into<Course>,
) -> Score {
    // On the beat of the piece if there is one, or else on its own.
    let course = course.into();
    let course = &if course.beat().is_none() {
        course.on(vp, None)
    } else {
        course
    };
    let heard = Streams::read(vp, voice, course);
    let mut score = Score {
        duration_s: vp.source.duration_s,
        palette: voice.palette.clone(),
        detune_cents: voice.detune_cents,
        field: None,
        events: Vec::new(),
        noise: consonants::compose(vp, |i| course.at(i).consonants),
        space: course.mean().space,
    };
    for mapping in chosen {
        match mapping {
            Mapping::Field => score.field = field::compose(vp, voice, &heard, course),
            Mapping::Tonnetz => score.field = tonnetz::compose(vp, voice, &heard, course),
            Mapping::Notes => score.events = notes::compose(vp, voice, &heard, course),
        }
    }
    if let (Some((beat, strict)), Some(field)) = (course.beat(), &mut score.field) {
        for line in &mut field.gains {
            for (i, gain) in line.iter_mut().enumerate() {
                let pulse = beat.pulse(course.seconds(i as f32, vp.frame.hop_s));
                *gain *= 1.0 + strict * (pulse - 1.0);
            }
        }
    }
    let score = at_height(score, course.at(0).height);
    if course.is_steady() {
        at_pace(score, course.at(0).pace)
    } else {
        in_time(score, course, vp.frame.hop_s)
    }
}

/// The same piece, whole octaves higher or lower.
fn at_height(mut score: Score, octaves: f32) -> Score {
    let by = 2f32.powf(octaves.round());
    let lines = score.field.iter_mut().flat_map(|f| &mut f.voices).flatten();
    for hz in lines.chain(score.events.iter_mut().map(|e| &mut e.hz)) {
        *hz *= by;
    }
    score
}

/// The same piece, `pace` times as fast. What moves is when things happen: a bell
/// rings and a consonant hisses as long as it did.
fn at_pace(mut score: Score, pace: f32) -> Score {
    score.duration_s /= pace;
    if let Some(field) = &mut score.field {
        field.hop_s /= pace;
    }
    for event in &mut score.events {
        event.start_s /= pace;
    }
    for event in &mut score.noise {
        event.start_s /= pace;
    }
    score
}

/// The same piece at a pace that changes.
fn in_time(mut score: Score, course: &Course, hop_s: f32) -> Score {
    let passes = |second: f32| course.seconds(second / hop_s, hop_s);
    score.duration_s = passes(score.duration_s);
    let whole_s = score.duration_s;
    // What begins at a moment begins on the beat, or as near to it as it is to keep to it.
    let when = |second: f32| {
        let at_s = passes(second);
        course.beat().map_or(at_s, |(beat, strict)| {
            // At the end the next round has it.
            let latest = (beat.nearest_to(whole_s) - beat.place_s).max(0.0);
            at_s + strict * (beat.nearest_to(at_s).clamp(0.0, latest) - at_s)
        })
    };
    for event in &mut score.events {
        event.start_s = when(event.start_s);
    }
    // Two at one moment on one note are one.
    score.events.dedup_by(|b, a| {
        let one = b.start_s - a.start_s < 1e-3 && (b.hz / a.hz - 1.0).abs() < 1e-3;
        if one {
            a.amplitude = a.amplitude.max(b.amplitude);
        }
        one
    });
    for event in &mut score.noise {
        event.start_s = when(event.start_s);
    }
    if let Some(field) = &mut score.field {
        // As close together as where it goes by fastest.
        let step_s = hop_s / course.fastest();
        let count = (score.duration_s / step_s).round().max(1.0) as usize;
        let places: Vec<f32> = (0..count)
            .map(|i| course.frame(i as f32 * step_s, hop_s))
            .collect();
        *field = field.read_at(&places, step_s);
    }
    score
}

/// Every mapping. A `const` because `Knob::mappings` is one.
pub const EVERY: &[Mapping] = &Mapping::ALL;

/// Mappings that sound a continuous texture, and those that strike notes;
/// `the_sets_agree_with_what_each_mapping_makes` holds them to
/// [`Mapping::makes`].
pub const CONTINUOUS: &[Mapping] = &[Mapping::Field, Mapping::Tonnetz];
pub const STRUCK: &[Mapping] = &[Mapping::Notes];
