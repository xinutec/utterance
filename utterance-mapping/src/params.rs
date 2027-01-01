//! The knobs: every arguable number in the mappings, in one type, so it can be
//! swept by ear instead of edited and rebuilt.
//!
//! They live in mapping, never analysis: a knob in analysis would invalidate
//! every stored voiceprint each time it moved. A default is what somebody hears
//! before touching anything, so it is a setting that sounds well.

use serde::{Deserialize, Serialize};

use crate::mapping::{CONTINUOUS, EVERY, Mapping, STRUCK};
use crate::tuning::{Degree, cents_to_ratio};

/// What a knob changes in what is heard, for a page to sort them by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum Group {
    /// Which notes sound together.
    Harmony,
    /// How they change.
    Movement,
    /// What they are made of, and where.
    Tone,
}

/// How a knob's numbers go along with how much is heard to change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum Scale {
    /// As much for every step.
    Even,
    /// As much for every doubling.
    Ratio,
    /// Most at the bottom, and ever less.
    Root,
}

/// How far a knob carries the sound across the map from its lowest setting to its
/// highest, right toward bright and up toward lively, in steps of what a listener
/// notices. As it was heard: `src/bin/map.rs` measures it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Carries {
    /// In anything with a texture in it.
    pub texture: [f32; 2],
    /// In bells alone.
    pub bells: [f32; 2],
}

/// One knob, described well enough that a UI can offer it without being told.
///
/// The range lives here, not in the UI, so a slider can never offer a value the
/// mapping clamps away. It is also the wire type: the API forwards it unchanged.
#[derive(Clone, Copy, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Knob {
    /// Which knob: its name is both the query parameter and the `Params` field.
    pub name: KnobName,
    /// What to call it in front of a person.
    pub label: &'static str,
    /// What the lowest and the highest setting sound like, in a word each.
    pub ends: [&'static str; 2],
    pub min: f32,
    pub max: f32,
    /// Smallest move worth offering. 1.0 where the value counts things.
    pub step: f32,
    /// What its numbers are of, or nothing where they only count. A `%` is of the
    /// value itself: 0.4 reads as 40%.
    pub unit: &'static str,
    pub default: f32,
    /// What moving it does.
    pub about: &'static str,
    pub group: Group,
    /// Mappings this knob reaches. A slider shown beside a mapping that ignores it
    /// moves and changes nothing, so the knob says, and `tests/sound.rs` listens.
    pub mappings: &'static [Mapping],
    pub scale: Scale,
    /// Which way it carries the sound on the map ([`crate::map`]), or `None` for one that
    /// the map leaves alone.
    pub carries: Option<Carries>,
    /// Whether to offer this one before anybody asks for it.
    ///
    /// Primary knobs decide what kind of piece this is; the rest adjust a piece
    /// you have.
    pub primary: bool,
}

impl Knob {
    /// The nearest value this knob actually accepts.
    pub fn clamped(&self, value: f32) -> f32 {
        value.clamp(self.min, self.max)
    }

    /// Whether this knob does anything to the given mapping.
    pub fn reaches(&self, mapping: Mapping) -> bool {
        self.mappings.contains(&mapping)
    }
}

/// A value a knob can hold. The table speaks `f32` and some fields count things,
/// so one conversion rule is applied everywhere the macro generates.
pub trait KnobValue: Copy {
    fn from_knob(value: f32) -> Self;
    fn to_knob(self) -> f32;
}

impl KnobValue for f32 {
    fn from_knob(value: f32) -> Self {
        value
    }
    fn to_knob(self) -> f32 {
        self
    }
}

impl KnobValue for usize {
    /// Rounded, not truncated: a slider stopped just under 5 means 5.
    fn from_knob(value: f32) -> Self {
        value.round().max(0.0) as usize
    }
    fn to_knob(self) -> f32 {
        self as f32
    }
}

/// Declare the knobs once.
///
/// A knob appears in the `Knob` const, the `Params` field, `Default`, `sane`,
/// `with`, `KnobName` and `KnobQuery`. Written by hand, one missing would not
/// always fail to compile — and a knob missing from the query is a slider
/// connected to nothing. The cost: `Params::bind` jumps to this macro.
macro_rules! knobs {
    ($(
        $(#[$field_doc:meta])*
        $variant:ident $name:ident: $ty:ty = {
            label: $label:expr,
            ends: $ends:expr,
            range: ($min:expr, $max:expr, $step:expr),
            unit: $unit:expr,
            default: $default:expr,
            about: $about:expr,
            group: $group:expr,
            mappings: $mappings:expr,
            scale: $scale:expr,
            carries: $carries:expr,
            primary: $primary:expr,
        }
    )*) => {
        /// Which knob, as a value, so a name that is not a knob cannot be written.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS))]
        #[cfg_attr(feature = "ts", ts(export))]
        #[serde(rename_all = "lowercase")]
        pub enum KnobName {
            $( #[doc = $label] $variant, )*
        }

        impl KnobName {
            /// The wire spelling, which is also the `Params` field name — from
            /// `stringify!`, and held to serde's by `name_round_trips_through_serde`.
            pub fn name(self) -> &'static str {
                match self {
                    $( KnobName::$variant => stringify!($name), )*
                }
            }

            /// The wire spelling read back, or `None` for a name no knob has.
            pub fn from_name(name: &str) -> Option<Self> {
                use serde::de::value::StrDeserializer;
                use serde::Deserialize;
                Self::deserialize(StrDeserializer::<serde::de::value::Error>::new(name)).ok()
            }
        }

        impl std::fmt::Display for KnobName {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.name())
            }
        }

        $(
            #[doc = $about]
            pub const $variant: Knob = Knob {
                name: KnobName::$variant,
                label: $label,
                ends: $ends,
                min: $min,
                max: $max,
                step: $step,
                unit: $unit,
                default: $default,
                about: $about,
                group: $group,
                mappings: $mappings,
                scale: $scale,
                carries: $carries,
                primary: $primary,
            };
        )*

        /// Every knob, in the order a person should meet them.
        pub const KNOBS: &[Knob] = &[ $( $variant, )* ];

        /// How the voice binds, and what it drives.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Params {
            $( $(#[$field_doc])* pub $name: $ty, )*
        }

        impl Default for Params {
            fn default() -> Self {
                Params { $( $name: <$ty as KnobValue>::from_knob($variant.default), )* }
            }
        }

        impl Params {
            /// Clamp everything into a range that produces sound: an out-of-range
            /// knob is someone exploring, and the answer is the nearest thing
            /// that works.
            pub fn sane(self) -> Self {
                Params {
                    $( $name: <$ty as KnobValue>::from_knob(
                        $variant.clamped(self.$name.to_knob())
                    ), )*
                }
            }

            /// The same parameters with one knob moved, chosen by name. Total,
            /// since [`KnobName`] cannot name a knob that does not exist.
            pub fn with(self, knob: KnobName, value: f32) -> Self {
                match knob {
                    $( KnobName::$variant => Params {
                        $name: <$ty as KnobValue>::from_knob($variant.clamped(value)),
                        ..self
                    }, )*
                }
            }

            /// What this knob is currently set to, on the table's `f32` scale.
            pub fn get(&self, knob: KnobName) -> f32 {
                match knob {
                    $( KnobName::$variant => self.$name.to_knob(), )*
                }
            }
        }

        /// The knobs as a query string gives them: each absent or given.
        ///
        /// Its own extractor rather than part of `VoiceParams`: `serde_urlencoded`
        /// cannot flatten a nested struct without losing the numbers.
        #[derive(Debug, Default, Deserialize)]
        pub struct KnobQuery {
            $( #[serde(default)] pub $name: Option<f32>, )*
        }

        impl KnobQuery {
            /// The knobs, defaulted where the caller said nothing, then clamped.
            pub fn params(&self) -> Params {
                let mut params = Params::default();
                $( if let Some(value) = self.$name {
                    params = params.with(KnobName::$variant, value);
                } )*
                params.sane()
            }
        }
    };
}

/// For the table below.
const fn carries(texture: [f32; 2], bells: [f32; 2]) -> Carries {
    Carries { texture, bells }
}

knobs! {
    /// How far the speaker's own scale is used, 0..1: the axis from convention to
    /// speaker that the project is about. Between the ends each note is
    /// interpolated in cents.
    BIND bind: f32 = {
        label: "Tuning",
        ends: ["Piano", "Voice"],
        range: (0.0, 1.0, 0.05),
        unit: "%",
        default: 1.0,
        about: "Where the notes sit: on the piano's twelve, or exactly where the sound \
                of this voice puts them.",
        group: Group::Harmony,
        mappings: EVERY,
        scale: Scale::Even,
        carries: None,
        primary: true,
    }

    /// How many different notes there are: of the scale in the field and the notes,
    /// of each chord in the lattice.
    NOTES notes: usize = {
        label: "Notes",
        ends: ["Few", "Many"],
        range: (3.0, 12.0, 1.0),
        unit: "",
        default: 7.0,
        about: "How many different notes there are to play with. A few of the firmest \
                sound open and plain; all of them, rich and close.",
        group: Group::Harmony,
        mappings: EVERY,
        scale: Scale::Even,
        carries: Some(carries([0.0, -1.0], [2.0, 2.0])),
        primary: true,
    }

    /// How many voices sound at once in the continuous mappings.
    VOICES voices: usize = {
        label: "Voices",
        ends: ["One", "Twelve"],
        range: (1.0, 12.0, 1.0),
        unit: "",
        default: crate::field::VOICES as f32,
        about: "How many tones sound at once. The higher ones join in as the voice \
                gets louder.",
        group: Group::Harmony,
        mappings: CONTINUOUS,
        scale: Scale::Even,
        carries: Some(carries([2.5, -1.5], [0.0, 0.0])),
        primary: true,
    }

    /// Octaves from the lowest voice to the highest, however many there are
    /// between.
    SPREAD spread: f32 = {
        label: "Spread",
        ends: ["Close", "Wide"],
        range: (0.5, 4.0, 0.25),
        unit: "octaves",
        default: 2.0,
        about: "How far apart the lowest and the highest tone are, in octaves.",
        group: Group::Harmony,
        mappings: CONTINUOUS,
        scale: Scale::Even,
        carries: Some(carries([7.0, 0.5], [0.0, 0.0])),
        primary: true,
    }

    /// Whole octaves the music is moved by: where one part keeps out of the way of
    /// another.
    HEIGHT height: f32 = {
        label: "Height",
        ends: ["Low", "High"],
        range: (-2.0, 2.0, 1.0),
        unit: "octaves",
        default: 0.0,
        about: "How high it plays: whole octaves below or above the voice.",
        group: Group::Harmony,
        mappings: EVERY,
        scale: Scale::Even,
        carries: None,
        primary: true,
    }

    /// How far the third formant reaches the chord. It separates mouth shapes the
    /// vowel chart cannot, rounded from spread, and moves while the vowel holds.
    VOICING voicing: f32 = {
        label: "Lips",
        ends: ["Unheard", "Heard"],
        range: (0.0, 1.0, 0.05),
        unit: "%",
        default: 0.5,
        about: "How much rounded or spread lips show in the chord. They pull its top \
                away or in, or shift the weight between its top and its bottom.",
        group: Group::Harmony,
        mappings: CONTINUOUS,
        scale: Scale::Even,
        carries: Some(carries([0.0, 0.0], [0.0, 0.0])),
        primary: false,
    }

    /// Speed against the take's own. Speech changes its vowel several times a
    /// second, which is too fast for a chord; slowed down, the same changes are a
    /// harmony.
    PACE pace: f32 = {
        label: "Pace",
        ends: ["Slow", "Fast"],
        range: (0.2, 2.0, 0.05),
        unit: "×",
        default: 1.0,
        about: "How fast it goes by, against the voice. Slowed down, speech turns into \
                long chords.",
        group: Group::Movement,
        mappings: EVERY,
        scale: Scale::Ratio,
        carries: Some(carries([0.0, 14.5], [6.0, 3.0])),
        primary: true,
    }

    /// How far time is pulled from the speaker's own to a steady beat, 0..1: what
    /// [`Self::bind`] is for pitch, the other way about.
    BEAT beat: f32 = {
        label: "Beat",
        ends: ["Free", "Strict"],
        range: (0.0, 1.0, 0.05),
        unit: "%",
        default: 0.0,
        about: "How far it keeps to a steady beat. Every syllable goes to the nearest \
                place on it, loud ones to the strong places, and the chords pulse along.",
        group: Group::Movement,
        mappings: EVERY,
        scale: Scale::Even,
        carries: None,
        primary: true,
    }

    /// Seconds every stream is averaged over beyond its own timescale, and so
    /// which of the voice's rhythms are left to hear.
    SMOOTH smooth: f32 = {
        label: "Smoothness",
        ends: ["Syllables", "Phrases"],
        range: (0.0, 2.0, 0.05),
        unit: "s",
        default: 0.15,
        about: "How much of the voice's quick movement is smoothed over. At one end \
                every syllable shows, at the other only whole phrases do.",
        group: Group::Movement,
        mappings: CONTINUOUS,
        scale: Scale::Root,
        carries: Some(carries([0.0, -10.0], [0.0, 0.0])),
        primary: true,
    }

    /// How far the vowel moves the music: octaves the field's root travels, cells
    /// of lattice crossed, octaves the struck notes reach over.
    REACH reach: f32 = {
        label: "Follow the vowels",
        ends: ["Still", "Far"],
        range: (0.0, 3.0, 0.05),
        unit: "×",
        default: 1.0,
        about: "How far the music travels when the vowel changes.",
        group: Group::Movement,
        mappings: EVERY,
        scale: Scale::Even,
        carries: Some(carries([0.0, 2.0], [8.5, -1.5])),
        primary: false,
    }

    /// Octaves the music transposes for an octave of the speaker's pitch. Near 1 it
    /// reads as a parallel melody, the naive mapping this project avoids, so the
    /// default sits low.
    DRIFT drift: f32 = {
        label: "Follow the pitch",
        ends: ["Still", "Closely"],
        range: (0.0, 2.0, 0.05),
        unit: "×",
        default: 0.25,
        about: "How far the music rises and falls when the voice does, over a phrase.",
        group: Group::Movement,
        mappings: EVERY,
        scale: Scale::Even,
        carries: Some(carries([2.5, 1.5], [3.5, -1.5])),
        primary: false,
    }

    /// How far past a boundary the mouth must go before the harmony follows.
    HOLD hold: f32 = {
        label: "Patience",
        ends: ["Restless", "Patient"],
        range: (0.0, 1.0, 0.05),
        unit: "%",
        default: 0.35,
        about: "How far the mouth must move before the notes follow. A patient chord \
                rings long enough to hear how it is tuned.",
        group: Group::Movement,
        mappings: EVERY,
        scale: Scale::Even,
        carries: Some(carries([0.0, -1.0], [-1.0, -1.5])),
        primary: false,
    }

    /// Seconds the mouth must stay away before the harmony follows. [`Self::hold`]
    /// asks how far and this how long, so a mouth that crosses a line and comes
    /// straight back leaves the chord alone.
    SETTLE settle: f32 = {
        label: "Settling",
        ends: ["At once", "Later"],
        range: (0.0, 0.5, 0.01),
        unit: "s",
        default: 0.1,
        about: "How long the mouth must stay somewhere new before the notes follow, \
                in seconds of the voice.",
        group: Group::Movement,
        mappings: EVERY,
        scale: Scale::Even,
        carries: Some(carries([0.0, 0.0], [0.0, 0.0])),
        primary: false,
    }

    /// How much spectral change stirs the texture: rhythm without cutting anything
    /// into notes.
    ARTICULATION articulation: f32 = {
        label: "Stir",
        ends: ["Calm", "Lively"],
        range: (0.0, 1.5, 0.05),
        unit: "×",
        default: 0.5,
        about: "How much a busy mouth brings out the higher tones.",
        group: Group::Movement,
        mappings: CONTINUOUS,
        scale: Scale::Even,
        carries: Some(carries([1.0, 1.0], [0.0, 0.0])),
        primary: false,
    }

    /// Seconds a struck note takes to die away.
    RING ring: f32 = {
        label: "Ring",
        ends: ["Short", "Long"],
        range: (0.2, 8.0, 0.1),
        unit: "s",
        default: 2.5,
        about: "How long a struck note rings, in seconds.",
        group: Group::Movement,
        mappings: STRUCK,
        scale: Scale::Ratio,
        carries: Some(carries([0.0, 0.0], [1.5, -17.0])),
        primary: true,
    }

    /// Where the tone sits among the speaker's own vowels, dark to bright, on top
    /// of what the voice does itself.
    TONE tone: f32 = {
        label: "Brightness",
        ends: ["Dark", "Bright"],
        range: (-1.0, 1.0, 0.05),
        unit: "%",
        default: 0.0,
        about: "Darker or brighter, between the darkest and the brightest vowel of this \
                voice. In the middle it follows the voice.",
        group: Group::Tone,
        mappings: EVERY,
        scale: Scale::Even,
        carries: Some(carries([5.0, -0.5], [3.5, 0.5])),
        primary: true,
    }

    /// How much the high band's noise breathes through the vowels. The whole
    /// voice's aperiodicity is near zero in a vowel, so without this only the
    /// consonants breathe.
    AIR air: f32 = {
        label: "Breath",
        ends: ["Clear", "Breathy"],
        range: (0.0, 1.0, 0.05),
        unit: "%",
        default: 0.0,
        about: "How much of the breath in the voice goes into the tones.",
        group: Group::Tone,
        mappings: CONTINUOUS,
        scale: Scale::Even,
        carries: Some(carries([1.0, 0.0], [0.0, 0.0])),
        primary: true,
    }

    /// How loud the consonants are against the tones. At 0 they are silent.
    CONSONANTS consonants: f32 = {
        label: "Consonants",
        ends: ["None", "Loud"],
        range: (0.0, 2.0, 0.05),
        unit: "×",
        default: 1.0,
        about: "How loud the hiss of the consonants is.",
        group: Group::Tone,
        mappings: EVERY,
        scale: Scale::Even,
        carries: Some(carries([0.5, 3.0], [1.0, 1.0])),
        primary: false,
    }

    /// The room it sounds in: how much it rings, and how far apart the voices sit.
    SPACE space: f32 = {
        label: "Space",
        ends: ["Close", "Hall"],
        range: (0.0, 1.0, 0.05),
        unit: "%",
        default: 0.35,
        about: "Where it sounds: right beside you, or all around in a hall.",
        group: Group::Tone,
        mappings: EVERY,
        scale: Scale::Even,
        carries: Some(carries([0.0, -1.0], [0.0, -7.0])),
        primary: true,
    }
}

/// Cents in an equal-tempered semitone.
const SEMITONE_CENTS: f32 = 100.0;

/// Pull one pitch toward the nearest equal-tempered one by `1 - bind`,
/// interpolating in cents, where the perceptual midpoint is.
///
/// The Tonnetz binds each sounding pitch rather than its axes: a lattice point is
/// `x·a + y·b`, so binding the axes would move far-out chords by more than a
/// quarter tone and eventually into different notes — a structural change wearing
/// a tuning knob's name.
pub fn bind_cents(cents: f32, bind: f32) -> f32 {
    if bind >= 1.0 {
        return cents;
    }
    let tempered = (cents / SEMITONE_CENTS).round() * SEMITONE_CENTS;
    tempered + (cents - tempered) * bind.clamp(0.0, 1.0)
}

/// Pull a scale toward equal temperament by `1 - bind`. At 0 neighbouring notes
/// can land on one, so the scale may shrink — which is what conventional tuning
/// does to a spectrum that did not ask for it.
pub fn bind_scale(scale: &[Degree], bind: f32) -> Vec<Degree> {
    let mut bound: Vec<Degree> = scale
        .iter()
        .map(|d| {
            let cents = bind_cents(d.cents, bind);
            Degree {
                cents,
                ratio: cents_to_ratio(cents),
                ..*d
            }
        })
        .collect();
    // Two that landed on one note are one note, or a voice would double another.
    bound.dedup_by(|a, b| (a.cents - b.cents).abs() < 1.0);
    bound
}
