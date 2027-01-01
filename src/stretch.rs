//! A stretch of a recording: which part of a take is played, and where the voice is in one.

use std::fmt;
use std::ops::Range;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Shortest there is any music to be made of, in seconds.
const SHORTEST_S: f32 = 0.5;

/// From one moment of a recording to another, in seconds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Stretch {
    pub from_s: f32,
    pub to_s: f32,
}

impl Stretch {
    /// What is played of a recording so long: as much of the stretch as there is, or all of it
    /// where none was asked for.
    pub fn of(trim: Option<Self>, long_s: f32) -> Range<f32> {
        trim.map_or(0.0..long_s, |Self { from_s, to_s }| {
            let from_s = from_s.min(long_s - SHORTEST_S).max(0.0);
            from_s..to_s.max(from_s + SHORTEST_S).min(long_s)
        })
    }
}

impl From<Range<f32>> for Stretch {
    fn from(Range { start, end }: Range<f32>) -> Self {
        Self {
            from_s: start,
            to_s: end,
        }
    }
}

/// As settings say it: `0.3_44.8`.
impl fmt::Display for Stretch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}_{}", self.from_s, self.to_s)
    }
}

impl FromStr for Stretch {
    type Err = String;

    fn from_str(said: &str) -> Result<Self, String> {
        let moment = |said: &str| said.parse().ok().filter(|s: &f32| s.is_finite());
        said.split_once('_')
            .and_then(|(from, to)| Some((moment(from)?, moment(to)?)))
            .filter(|(from_s, to_s)| *from_s >= 0.0 && to_s > from_s)
            .map(|(from_s, to_s)| Self { from_s, to_s })
            .ok_or_else(|| format!("{said} is no stretch of a take: that is as in 0.3_44.8"))
    }
}
