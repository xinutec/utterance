//! The things an ear notices about a sound, and how much of each it takes.

use serde::Serialize;

use crate::harmony;

/// One quality of a sound, in the terms a listener would use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Loudness,
    Brightness,
    Bass,
    Treble,
    Fullness,
    Roughness,
    Wobble,
    Breath,
    Motion,
    Harmony,
    Pitch,
    Tuning,
    Notes,
}

impl Quality {
    /// Every quality, in the order to list them.
    pub const ALL: [Quality; 13] = [
        Quality::Loudness,
        Quality::Brightness,
        Quality::Bass,
        Quality::Treble,
        Quality::Fullness,
        Quality::Roughness,
        Quality::Wobble,
        Quality::Breath,
        Quality::Motion,
        Quality::Harmony,
        Quality::Pitch,
        Quality::Tuning,
        Quality::Notes,
    ];

    /// Whether it only exists between two sounds.
    pub fn takes_two(self) -> bool {
        matches!(self, Quality::Pitch | Quality::Tuning | Quality::Notes)
    }

    /// What more of it is called, and less. The last two have no direction.
    pub fn words(self) -> (&'static str, &'static str) {
        match self {
            Quality::Loudness => ("louder", "softer"),
            Quality::Brightness => ("brighter", "darker"),
            Quality::Bass => ("more bass", "less bass"),
            Quality::Treble => ("more treble", "less treble"),
            Quality::Fullness => ("fuller", "thinner"),
            Quality::Roughness => ("rougher", "smoother"),
            Quality::Wobble => ("more wavering", "steadier"),
            Quality::Breath => ("breathier", "clearer"),
            Quality::Motion => ("busier", "calmer"),
            Quality::Harmony => ("more harmonious", "more discordant"),
            Quality::Pitch => ("higher", "lower"),
            Quality::Tuning => ("tuned differently", "tuned differently"),
            Quality::Notes => ("different notes", "different notes"),
        }
    }

    /// What it is measured in.
    pub fn unit(self) -> &'static str {
        match self {
            Quality::Loudness => "phon",
            Quality::Brightness => "acum",
            Quality::Fullness => "Bark",
            Quality::Roughness => "asper",
            Quality::Wobble => "vacil",
            Quality::Bass | Quality::Treble | Quality::Breath => "dB",
            Quality::Motion => "changes a second",
            Quality::Harmony => "points",
            Quality::Pitch | Quality::Tuning => "cents",
            Quality::Notes => "%",
        }
    }

    /// The smallest change a listener notices, for a sound that has `amount` of
    /// it already.
    ///
    /// Published where a figure exists: loudness 1 dB, roughness 17 % (Zwicker
    /// and Fastl); sharpness 0.08 acum, roughness 0.04 asper and fluctuation
    /// 0.012 vacil at the least (You and Jeon 2008); noise against tone 3 dB
    /// (`McShefferty` and others 2015). Pitch and tuning are 10 cents, between a
    /// trained ear and an untrained one. Harmony is what it misses by itself. Bass,
    /// treble, fullness, motion, notes and the tenth of a strong wobble are estimates:
    /// no published figure fits.
    pub fn step(self, amount: f32) -> f32 {
        match self {
            Quality::Loudness | Quality::Fullness => 1.0,
            Quality::Brightness => 0.08,
            Quality::Bass | Quality::Treble => 2.0,
            Quality::Roughness => (0.17 * amount).max(0.04),
            Quality::Wobble => (0.1 * amount).max(0.012),
            Quality::Breath => 3.0,
            Quality::Motion => (0.2 * amount).max(0.5),
            Quality::Harmony => harmony::OFF,
            Quality::Pitch | Quality::Tuning | Quality::Notes => 10.0,
        }
    }
}
