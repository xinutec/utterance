//! When each part of a piece plays: loops that come round, all measured by the first.

use serde::{Deserialize, Serialize};

/// How a part comes back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum Returns {
    /// With the first part: every round of it, or every second or third if it is
    /// that much longer.
    #[default]
    Together,
    /// As soon as it is over, so that it meets the first part somewhere else every time.
    Freely,
}

/// One time through a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub start_s: f32,
    /// Less than all of it where the piece ends first.
    pub lasts_s: f32,
}

/// How much longer than a round of the first part something may be and still fit in it,
/// as a share: a hand stops a recording late.
const LATE: f32 = 0.02;

/// Shortest part there is, in seconds: a shorter one would come round without end.
const SHORTEST_S: f32 = 0.5;

/// When a part of `own_s` seconds plays, in a piece that is `count` rounds of a first
/// part `first_s` long. It joins `at` rounds in.
///
/// The piece begins again when it is over, and so does the part: what still sounds then
/// has until the part joins in again.
pub fn rounds(own_s: f32, first_s: f32, count: u32, at: f32, returns: Returns) -> Vec<Round> {
    let (own_s, first_s) = (own_s.max(SHORTEST_S), first_s.max(SHORTEST_S));
    let whole_s = first_s * count.max(1) as f32;
    let joins_s = (at.max(0.0) * first_s).rem_euclid(whole_s);
    let every_s = match returns {
        Returns::Together => first_s * (own_s / first_s - LATE).ceil().max(1.0),
        Returns::Freely => own_s,
    };
    let starts = (0..).map(|n| joins_s + n as f32 * every_s);
    starts
        // A hundredth short of the end is the end, after so many additions.
        .take_while(|start_s| *start_s < whole_s - 0.01)
        .map(|start_s| Round {
            start_s,
            lasts_s: own_s.min(every_s).min(whole_s + joins_s - start_s),
        })
        .collect()
}
