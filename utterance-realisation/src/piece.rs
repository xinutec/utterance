//! A whole piece: one part or several, each coming round in its own time.

use serde::Serialize;

use crate::arrange::Arrangement;

/// What one part plays, time after time.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Loop {
    /// Once through it: one, or as many as differ. Over another part it meets other
    /// chords each time.
    pub arrangements: Vec<Arrangement>,
    /// Ascending by when they start.
    pub rounds: Vec<Round>,
}

/// One time through a part.
#[derive(Clone, Copy, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Round {
    /// Seconds into the piece.
    pub start_s: f32,
    /// Which of the arrangements it plays.
    pub plays: usize,
}

/// Everything that sounds together.
#[derive(Clone, Debug)]
pub struct Piece {
    /// When it would begin again. What is still sounding by then sounds on.
    pub duration_s: f32,
    /// Each part, and the gain on it.
    pub parts: Vec<(Loop, f32)>,
}

impl From<Arrangement> for Piece {
    /// One part, once.
    fn from(arrangement: Arrangement) -> Self {
        let once = Round {
            start_s: 0.0,
            plays: 0,
        };
        Self {
            duration_s: arrangement.duration_s,
            parts: vec![(
                Loop {
                    arrangements: vec![arrangement],
                    rounds: vec![once],
                },
                1.0,
            )],
        }
    }
}

impl Piece {
    /// Every round of every part: when it starts, what it plays, and how loud.
    pub fn rounds(&self) -> impl Iterator<Item = (f32, &Arrangement, f32)> {
        self.parts.iter().flat_map(|(part, gain)| {
            let known = |round: &Round| {
                let plays = part.arrangements.get(round.plays)?;
                Some((round.start_s, plays, *gain))
            };
            part.rounds.iter().filter_map(known)
        })
    }

    /// When the last of it has died away.
    pub fn ends_s(&self) -> f32 {
        self.rounds()
            .map(|(start_s, plays, _)| start_s + plays.sounds_s())
            .fold(self.duration_s, f32::max)
    }

    /// `seconds` of it from `from_s` on, or as near as there is, as a piece of its own.
    pub fn excerpt(&self, from_s: f32, seconds: f32) -> Self {
        let from = from_s.clamp(0.0, (self.duration_s - seconds).max(0.0));
        let to = (from + seconds).min(self.duration_s);
        let parts = self.parts.iter().map(|(part, gain)| {
            let heard = part.rounds.iter().filter_map(|round| {
                let plays = part.arrangements.get(round.plays)?;
                let (begins, ends) = (round.start_s, round.start_s + plays.duration_s);
                let (first, last) = (from.max(begins), to.min(ends));
                (first < last).then(|| (first - from, plays.excerpt(first - begins, last - first)))
            });
            let (starts, arrangements): (Vec<f32>, Vec<_>) = heard.unzip();
            let rounds = starts.into_iter().enumerate();
            let rounds = rounds.map(|(plays, start_s)| Round { start_s, plays });
            (
                Loop {
                    rounds: rounds.collect(),
                    arrangements,
                },
                *gain,
            )
        });
        Self {
            duration_s: to - from,
            parts: parts.collect(),
        }
    }
}

/// The gains that keep these parts as loud against each other as asked, 0..1, and all of
/// them together as loud as one alone.
pub fn balance(levels: &[f32]) -> Vec<f32> {
    let all = levels.iter().map(|l| l * l).sum::<f32>().sqrt();
    levels
        .iter()
        .map(|level| level / all.max(f32::MIN_POSITIVE))
        .collect()
}
