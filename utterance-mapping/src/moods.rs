//! Places to start: settings that go together, by a name.
//!
//! A wall of sliders is a set of things to get wrong, and the interesting sounds are
//! several of them moved at once. Beside the knobs, because a mood is nothing but
//! where to put them.
//!
//! They are also the landmarks of the map ([`crate::map`]), and what lies between them is
//! a blend of them. So there has to be one in every corner, or a corner has no character.

use crate::mapping::Mapping::{self, Field, Notes, Tonnetz};
use crate::params::KnobName::{
    self, AIR, ARTICULATION, BEAT, BIND, CONSONANTS, DRIFT, HEIGHT, HOLD, NOTES, PACE, REACH, RING,
    SETTLE, SMOOTH, SPACE, SPREAD, TONE, VOICES,
};
use crate::params::Params;

/// Settings that go together.
#[derive(Clone, Copy, Debug)]
pub struct Mood {
    pub name: &'static str,
    /// What it is like, in a few words.
    pub about: &'static str,
    pub mappings: &'static [Mapping],
    /// The knobs it moves; the rest stay where they start.
    pub knobs: &'static [(KnobName, f32)],
}

impl Mood {
    /// Every knob, the ones it moves and the rest.
    pub fn params(&self) -> Params {
        let start = Params::default();
        let moved = self.knobs.iter();
        moved.fold(start, |params, (knob, to)| params.with(*knob, *to))
    }

    /// The settings as a render's query string, which is how a page holds them.
    pub fn settings(&self) -> String {
        let mappings: Vec<&str> = self.mappings.iter().map(|m| m.name()).collect();
        std::iter::once(format!("mapping={}", mappings.join(",")))
            .chain(self.knobs.iter().map(|(knob, to)| format!("{knob}={to}")))
            .collect::<Vec<_>>()
            .join("&")
    }
}

/// The moods, in the order a person should meet them. The first is where a take is
/// opened.
pub const MOODS: &[Mood] = &[
    Mood {
        name: "Choir",
        about: "Chords that breathe with the voice",
        mappings: &[Tonnetz],
        knobs: &[
            (VOICES, 7.0),
            (SPREAD, 2.5),
            (SMOOTH, 0.3),
            (AIR, 0.4),
            (CONSONANTS, 0.4),
            (SPACE, 0.5),
        ],
    },
    Mood {
        name: "Slow tide",
        about: "Half asleep, and nothing stops",
        mappings: &[Field],
        knobs: &[
            (NOTES, 6.0),
            (VOICES, 6.0),
            (SPREAD, 3.0),
            (PACE, 0.4),
            (SMOOTH, 0.8),
            (REACH, 0.6),
            (TONE, -0.3),
            (AIR, 0.3),
            (CONSONANTS, 0.15),
            (SPACE, 0.7),
        ],
    },
    Mood {
        name: "Glass",
        about: "Bells, far apart, ringing on",
        mappings: &[Notes],
        knobs: &[
            (NOTES, 6.0),
            (PACE, 0.7),
            (REACH, 1.5),
            (RING, 5.0),
            (TONE, 0.4),
            (CONSONANTS, 0.0),
            (SPACE, 0.6),
        ],
    },
    Mood {
        name: "Cathedral",
        about: "Twelve voices in a great deal of stone",
        mappings: &[Tonnetz],
        knobs: &[
            (VOICES, 12.0),
            (SPREAD, 3.5),
            (PACE, 0.35),
            (SMOOTH, 0.7),
            (HOLD, 0.6),
            (TONE, -0.2),
            (CONSONANTS, 0.2),
            (SPACE, 1.0),
        ],
    },
    Mood {
        name: "Music box",
        about: "Small bells over quiet chords",
        mappings: &[Tonnetz, Notes],
        knobs: &[
            (NOTES, 5.0),
            (VOICES, 3.0),
            (SPREAD, 1.5),
            (SMOOTH, 0.5),
            (REACH, 1.5),
            (RING, 1.5),
            (TONE, 0.3),
            (CONSONANTS, 0.2),
            (SPACE, 0.3),
        ],
    },
    Mood {
        name: "Clockwork",
        about: "Small bells, on a steady beat",
        mappings: &[Tonnetz, Notes],
        knobs: &[
            (NOTES, 8.0),
            (VOICES, 5.0),
            (SPREAD, 4.0),
            (BEAT, 1.0),
            (SMOOTH, 0.1),
            (REACH, 1.5),
            (RING, 0.9),
            (TONE, 0.6),
            (CONSONANTS, 0.9),
            (SPACE, 0.2),
        ],
    },
    Mood {
        name: "Strings",
        about: "Four players, close by, following every word",
        mappings: &[Field],
        knobs: &[
            (VOICES, 4.0),
            (SPREAD, 2.0),
            (SMOOTH, 0.1),
            (DRIFT, 0.5),
            (ARTICULATION, 1.0),
            (AIR, 0.2),
            (CONSONANTS, 0.3),
            (SPACE, 0.15),
        ],
    },
    Mood {
        name: "Drone",
        about: "One chord, changing colour",
        mappings: &[Field],
        knobs: &[
            (NOTES, 3.0),
            (VOICES, 5.0),
            (SPREAD, 2.5),
            (PACE, 0.5),
            (SMOOTH, 1.5),
            (REACH, 0.0),
            (DRIFT, 0.1),
            (TONE, -0.5),
            (AIR, 0.6),
            (CONSONANTS, 0.0),
            (SPACE, 0.6),
        ],
    },
    Mood {
        name: "Heartbeat",
        about: "Low chords, on a steady beat",
        mappings: &[Tonnetz],
        knobs: &[
            (VOICES, 4.0),
            (SPREAD, 1.5),
            (PACE, 0.55),
            (BEAT, 1.0),
            (SMOOTH, 0.3),
            (HOLD, 0.5),
            (TONE, -0.5),
            (AIR, 0.1),
            (CONSONANTS, 0.25),
            (SPACE, 0.3),
        ],
    },
    Mood {
        name: "Every word",
        about: "As near to talking as it gets",
        mappings: &[Tonnetz],
        knobs: &[
            (VOICES, 4.0),
            (SPREAD, 1.5),
            (SMOOTH, 0.0),
            (DRIFT, 0.8),
            (HOLD, 0.1),
            (SETTLE, 0.02),
            (ARTICULATION, 1.2),
            (AIR, 0.6),
            (CONSONANTS, 1.6),
            (SPACE, 0.1),
        ],
    },
    Mood {
        name: "On the piano",
        about: "Bright chords, in everybody's tuning",
        mappings: &[Tonnetz],
        knobs: &[
            (BIND, 0.0),
            (VOICES, 6.0),
            (SPREAD, 3.0),
            (SMOOTH, 0.3),
            (TONE, 0.3),
            (CONSONANTS, 0.3),
        ],
    },
    Mood {
        name: "Dawn",
        about: "High and wide, and hardly moving",
        mappings: &[Field],
        knobs: &[
            (VOICES, 8.0),
            (SPREAD, 3.5),
            (PACE, 0.4),
            (SMOOTH, 1.0),
            (HOLD, 0.5),
            (TONE, 0.5),
            (AIR, 0.5),
            (CONSONANTS, 0.1),
            (SPACE, 0.8),
        ],
    },
    Mood {
        name: "Swallows",
        about: "Quick and high, and never still",
        mappings: &[Field],
        knobs: &[
            (NOTES, 8.0),
            (SPREAD, 3.0),
            (PACE, 1.2),
            (SMOOTH, 0.0),
            (REACH, 1.8),
            (DRIFT, 0.5),
            (ARTICULATION, 1.0),
            (TONE, 0.4),
            (CONSONANTS, 0.6),
            (SPACE, 0.2),
        ],
    },
    Mood {
        name: "Embers",
        about: "Low and close, crackling",
        mappings: &[Tonnetz],
        knobs: &[
            (NOTES, 5.0),
            (VOICES, 3.0),
            (SPREAD, 1.0),
            (SMOOTH, 0.0),
            (HOLD, 0.1),
            (SETTLE, 0.02),
            (ARTICULATION, 1.0),
            (TONE, -0.5),
            (AIR, 0.5),
            (CONSONANTS, 1.2),
            (SPACE, 0.1),
        ],
    },
    Mood {
        name: "Rain",
        about: "Bells, short and bright and many",
        mappings: &[Notes],
        knobs: &[
            (NOTES, 8.0),
            (PACE, 1.4),
            (REACH, 2.0),
            (HOLD, 0.1),
            (RING, 0.5),
            (TONE, 0.4),
            (CONSONANTS, 0.3),
            (SPACE, 0.2),
        ],
    },
    Mood {
        name: "Gongs",
        about: "Bells, low and slow and long",
        mappings: &[Notes],
        knobs: &[
            (NOTES, 4.0),
            (PACE, 0.4),
            (REACH, 0.5),
            (RING, 7.0),
            (TONE, -0.6),
            (CONSONANTS, 0.0),
            (SPACE, 0.6),
        ],
    },
];

/// What a part can be to the one it plays over, in the order to offer them.
pub const ROLES: &[Mood] = &[
    Mood {
        name: "High bells",
        about: "Struck notes, an octave above",
        mappings: &[Notes],
        knobs: &[(HEIGHT, 1.0), (RING, 3.5), (CONSONANTS, 0.0), (SPACE, 0.5)],
    },
    Mood {
        name: "High choir",
        about: "More voices, an octave above",
        mappings: &[Tonnetz],
        knobs: &[
            (VOICES, 4.0),
            (SPREAD, 1.5),
            (HEIGHT, 1.0),
            (SMOOTH, 0.3),
            (AIR, 0.3),
            (CONSONANTS, 0.2),
            (SPACE, 0.5),
        ],
    },
    Mood {
        name: "Bass",
        about: "Two low voices, an octave below",
        mappings: &[Field],
        knobs: &[
            (VOICES, 2.0),
            (SPREAD, 1.0),
            (HEIGHT, -1.0),
            (SMOOTH, 0.5),
            (TONE, -0.3),
            (CONSONANTS, 0.0),
            (SPACE, 0.3),
        ],
    },
];
