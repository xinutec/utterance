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

/// How long a part takes from where it begins, in seconds.
#[derive(Clone, Copy, Debug)]
pub struct Length {
    /// Once through it.
    pub own_s: f32,
    /// Until the last of its voice: a hand stops a recording late.
    pub voice_s: f32,
}

impl From<f32> for Length {
    /// Of something that sounds to its end.
    fn from(own_s: f32) -> Self {
        let voice_s = own_s;
        Self { own_s, voice_s }
    }
}

/// How much later than a round of the first part a voice may end and still fit in it, in
/// seconds and as a share of the round. What is lost is the end of a last note, as the
/// same begins again: better than to be heard every second round.
const LATE_S: f32 = 0.5;
const LATE: f32 = 0.05;

/// Shortest part there is, in seconds: a shorter one would come round without end.
const SHORTEST_S: f32 = 0.5;

/// When every moment of every round of the first part comes. Its rounds are equally long,
/// unless its pace changes on the way.
#[derive(Clone, Debug)]
pub struct Clock {
    /// Rounds gone by and seconds, ascending, from nought to the end; even in between.
    marks: Vec<(f32, f32)>,
}

impl Clock {
    /// So many rounds, all as long.
    pub fn even(round_s: f32, count: u32) -> Self {
        let count = count.max(1) as f32;
        Self::of(vec![(count, round_s.max(SHORTEST_S) * count)])
    }

    /// From what it shows after the beginning.
    pub fn of(later: Vec<(f32, f32)>) -> Self {
        let mut marks = vec![(0.0, 0.0)];
        marks.extend(later);
        Self { marks }
    }

    fn end(&self) -> (f32, f32) {
        self.marks.last().copied().unwrap_or_default()
    }

    /// How many rounds there are.
    pub fn count(&self) -> f32 {
        self.end().0
    }

    /// Seconds until the piece begins again.
    pub fn whole_s(&self) -> f32 {
        self.end().1
    }

    /// When so many rounds have gone by. After the last comes the first again.
    pub fn seconds(&self, rounds: f32) -> f32 {
        let (count, whole_s) = self.end();
        let times = (rounds / count).floor();
        times * whole_s + self.read(rounds - times * count, |m| m.0, |m| m.1)
    }

    /// How many rounds have gone by at a moment of the piece.
    pub fn rounds(&self, seconds: f32) -> f32 {
        self.read(seconds.rem_euclid(self.whole_s()), |m| m.1, |m| m.0)
    }

    fn read(&self, at: f32, by: fn(&(f32, f32)) -> f32, of: fn(&(f32, f32)) -> f32) -> f32 {
        let last = self.marks.len() - 1;
        let after = self.marks.partition_point(|m| by(m) <= at).clamp(1, last);
        let (from, to) = (&self.marks[after - 1], &self.marks[after]);
        let share = (at - by(from)) / (by(to) - by(from)).max(f32::MIN_POSITIVE);
        of(from) + (of(to) - of(from)) * share
    }
}

/// When a part plays that joins `at` rounds of the first one in. How long it takes may
/// depend on when that begins: `length` says.
///
/// The piece begins again when it is over, and so does the part: what still sounds then
/// has until the part joins in again.
pub fn rounds<L: Into<Length>>(
    clock: &Clock,
    at: f32,
    returns: Returns,
    mut length: impl FnMut(f32) -> L,
) -> Vec<Round> {
    let whole_s = clock.whole_s();
    let late_s = LATE_S.min(LATE * whole_s / clock.count());
    // By rounds and not by seconds, or sums of them would drift.
    let mut from = at.max(0.0).rem_euclid(clock.count());
    let joins_s = clock.seconds(from);
    let mut start_s = joins_s;
    std::iter::from_fn(|| {
        // A hundredth short of the end is the end, after so many additions.
        if start_s >= whole_s - 0.01 {
            return None;
        }
        let Length { own_s, voice_s } = length(start_s).into();
        let own_s = own_s.max(SHORTEST_S);
        let next_s = match returns {
            Returns::Together => {
                let over = |rounds: &f32| clock.seconds(*rounds) - start_s >= voice_s - late_s;
                let next = (1..=u16::MAX).map(|n| from + f32::from(n)).find(over);
                from = next.unwrap_or(from);
                next.map_or(f32::INFINITY, |rounds| clock.seconds(rounds))
            }
            Returns::Freely => start_s + own_s,
        };
        let round = Round {
            start_s,
            lasts_s: own_s.min(next_s - start_s).min(whole_s + joins_s - start_s),
        };
        start_s = next_s;
        Some(round)
    })
    .collect()
}
