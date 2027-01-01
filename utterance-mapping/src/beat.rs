//! A steady beat, and a take set to it, as a songwriter sets words to music.
//!
//! No voice here keeps a beat of its own (`docs/roadmap.md`), so it is given one, and keeps
//! what it does have: its syllables, and which of them are loud. Each goes to a place on
//! the beat near where it was, the loud ones to the strong places, for as little bending of
//! time as that takes. It is for timing what [`crate::params::bind_cents`] is for pitch:
//! from the speaker's own to what everybody knows.

use utterance_analysis::voiceprint::Voiceprint;

use crate::streams::{level, smooth};

/// Places in a beat, and in a bar of four: sixteenths.
pub const IN_A_BEAT: usize = 4;
pub const IN_A_BAR: usize = 16;

/// How strong each place in a bar is.
const STRONG: [f32; IN_A_BAR] = [
    1.0, 0.05, 0.2, 0.05, 0.5, 0.05, 0.2, 0.05, 0.8, 0.05, 0.2, 0.05, 0.5, 0.05, 0.2, 0.05,
];

/// Seconds of the quickest beat and the slowest, which are 120 and 70 a minute: outside of
/// these a foot taps twice as often, or half.
const QUICKEST_S: f32 = 0.5;
const SLOWEST_S: f32 = 60.0 / 70.0;

/// The beat that is taken where others do no better, which is 92 a minute: quick ones have a
/// place near anything. And what it costs to be twice or half as quick.
const EASY_S: f32 = 0.65;
const HURRY: f32 = 0.5;

/// Beats tried between those two.
const TRIED: u16 = 32;

/// Farthest a syllable is moved, in seconds.
const FARTHEST_S: f32 = 0.7;

/// What it costs to play something twice as long or half as long as it was, against having
/// the loudest syllable in the strongest place. Time between two syllables closer together
/// than [`CLOSE_S`] is worth less, the closer they are.
const BENT: f32 = 2.0;
const ACCENT: f32 = 0.9;
const CLOSE_S: f32 = 0.16;

/// What it costs to be a second away from where it was.
const ASTRAY: f32 = 0.3;

/// How loud each beat of a bar is struck, what is left of it in the end, and how fast it falls
/// to that; and what all of it is on the whole, by power.
const ACCENTS: [f32; IN_A_BAR / IN_A_BEAT] = [1.0, 0.8, 0.9, 0.8];
const SUSTAINED: f32 = 0.4;
const FALLING: f32 = 3.0;
const EVEN: f32 = 0.536;

/// Frames the loudness is smoothed over to see syllables in it, twice.
const SYLLABLE_FRAMES: usize = 7;

/// Where a voice sets in, and how loud it gets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Syllable {
    pub frame: usize,
    /// Against the loudest of the take, 0..1.
    pub weight: f32,
}

/// The syllables of a take: every rise in loudness that is clearly one.
pub fn syllables(vp: &Voiceprint) -> Vec<Syllable> {
    // About as loud as it seems: a tenth of the amplitude is a quarter as loud.
    let seems: Vec<f32> = level(vp).iter().map(|l| l.powf(0.6)).collect();
    let loud = smooth(&smooth(&seems, SYLLABLE_FRAMES), SYLLABLE_FRAMES);
    let mut found = Vec::new();
    // The lowest it has been since the last one, and the highest since it began to rise.
    let (mut low, mut high) = (0, None);
    for i in 0..loud.len() {
        match high {
            None if loud[i] < loud[low] => low = i,
            None if loud[i] > 1.25 * loud[low] + 0.02 => high = Some(i),
            Some(top) if loud[i] > loud[top] => high = Some(i),
            Some(top) if loud[i] < 0.8 * loud[top] - 0.01 || i + 1 == loud.len() => {
                found.push((low, top));
                (low, high) = (i, None);
            }
            _ => {}
        }
    }
    let loudest = found.iter().map(|(_, top)| loud[*top]).fold(0.0, f32::max);
    found
        .into_iter()
        .map(|(low, top)| {
            // Where it rises most, which is where it is heard to set in.
            let steepest = (low + 1..=top)
                .max_by(|a, b| (loud[*a] - loud[a - 1]).total_cmp(&(loud[*b] - loud[b - 1])));
            Syllable {
                frame: steepest.unwrap_or(top),
                weight: loud[top] / loudest.max(f32::MIN_POSITIVE),
            }
        })
        .collect()
}

/// A moment at which a syllable sets in, in seconds, and how loud that is.
pub type Moment = (f32, f32);

/// A beat, and where in its first bar something begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    /// Seconds from one place to the next.
    pub place_s: f32,
    /// Seconds of the bar that are gone when it begins.
    pub from_s: f32,
}

impl Beat {
    /// The one that these syllables are nearest to, of something that lasts so long and
    /// begins with a bar.
    pub fn nearest(moments: &[Moment], lasts_s: f32) -> Self {
        let beats = (0..=TRIED).map(|i| {
            let share = f32::from(i) / f32::from(TRIED);
            let beat_s = QUICKEST_S * (SLOWEST_S / QUICKEST_S).powf(share);
            Self {
                place_s: beat_s / IN_A_BEAT as f32,
                from_s: 0.0,
            }
        });
        beats
            .map(|beat| {
                let hurry = (beat.place_s * IN_A_BEAT as f32 / EASY_S).log2();
                let cost = beat.settled(moments, lasts_s).1;
                (cost + HURRY * hurry * hurry, beat)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(
                Self {
                    place_s: QUICKEST_S / IN_A_BEAT as f32,
                    from_s: 0.0,
                },
                |(_, beat)| beat,
            )
    }

    /// The same for something that begins so many seconds into the piece.
    pub fn from(self, start_s: f32) -> Self {
        Self {
            from_s: start_s.rem_euclid(self.bar_s()),
            ..self
        }
    }

    pub fn bar_s(self) -> f32 {
        self.place_s * IN_A_BAR as f32
    }

    /// Which place of the bars a moment is, or how far between two.
    pub fn place(self, seconds: f32) -> f32 {
        (self.from_s + seconds) / self.place_s
    }

    /// When a place comes.
    pub fn seconds(self, place: f32) -> f32 {
        place * self.place_s - self.from_s
    }

    /// The nearest place to a moment, in seconds.
    pub fn nearest_to(self, seconds: f32) -> f32 {
        self.seconds(self.place(seconds).round())
    }

    /// Which beat of the piece it is at a moment.
    pub fn count(self, seconds: f32) -> i32 {
        // A hair on, since a beat begins exactly where the last one ends.
        (self.place(seconds) / IN_A_BEAT as f32 + 1e-3).floor() as i32
    }

    /// How loud something is that is struck at every beat and dies away until the next, over
    /// what it would be if it went on: on the whole as loud.
    pub fn pulse(self, seconds: f32) -> f32 {
        let beats = self.place(seconds) / IN_A_BEAT as f32;
        let count = self.count(seconds);
        let since = (beats - count as f32).clamp(0.0, 1.0);
        let accent = ACCENTS[count.rem_euclid(ACCENTS.len() as i32) as usize];
        accent * (SUSTAINED + (1.0 - SUSTAINED) * (-FALLING * since).exp()) / EVEN
    }

    fn strong(place: i32) -> f32 {
        STRONG[place.rem_euclid(IN_A_BAR as i32) as usize]
    }

    /// Where each moment goes, and the end of it all: pairs of when something was and when
    /// it is on the beat, ascending, and at the end as many whole bars later as it began.
    /// And how much that bends and misses, for each of them.
    fn settled(self, moments: &[Moment], lasts_s: f32) -> (Vec<(f32, f32)>, f32) {
        let about = (FARTHEST_S / self.place_s).round() as i32;
        let bending = |was: f32, is: f32| {
            let share = (is.max(1e-3) / was.max(1e-3)).log2();
            BENT * share * share * (was / CLOSE_S).min(1.0)
        };
        // What the cheapest way costs that has the last moment in each place near it, and
        // where the one before was then.
        let mut ways: Vec<Vec<(i32, f32, Option<usize>)>> = Vec::with_capacity(moments.len());
        for (i, &(at_s, weight)) in moments.iter().enumerate() {
            let middle = self.place(at_s).round() as i32;
            let here = (middle - about..=middle + about).filter(|place| {
                let seconds = self.seconds(*place as f32);
                seconds >= 0.0 && seconds < lasts_s + FARTHEST_S
            });
            let way = here.filter_map(|place| {
                let seconds = self.seconds(place as f32);
                let here =
                    ASTRAY * (seconds - at_s).powi(2) - ACCENT * weight * Self::strong(place);
                let Some(before) = i.checked_sub(1) else {
                    // What is silent before it may be as long as it likes.
                    return Some((place, here, None));
                };
                let was_s = at_s - moments[before].0;
                ways[before]
                    .iter()
                    .enumerate()
                    .filter(|(_, (last, _, _))| *last < place)
                    .map(|(k, (last, cost, _))| {
                        (
                            k,
                            cost + bending(was_s, (place - last) as f32 * self.place_s),
                        )
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(k, cost)| (place, here + cost, Some(k)))
            });
            let way = way.collect();
            ways.push(way);
        }
        // Whole bars, as near as can be to how long it was, and none too few for its last
        // syllable.
        let bar_s = self.bar_s();
        let end = |last_s: f32| {
            let count = (lasts_s / bar_s).round().max(1.0);
            bar_s * count.max((last_s / bar_s).floor() + 1.0)
        };
        let ends = ways.last().into_iter().flatten().enumerate();
        let last = moments.last().map_or(0.0, |(at_s, _)| *at_s);
        let cheapest = ends
            .map(|(k, (place, cost, _))| {
                let seconds = self.seconds(*place as f32);
                (k, cost + bending(lasts_s - last, end(seconds) - seconds))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((mut k, cost)) = cheapest else {
            // Nothing to go by but how long it is.
            let end = end(0.0);
            return (vec![(lasts_s, end)], bending(lasts_s, end));
        };
        let mut pins = Vec::with_capacity(moments.len() + 1);
        for (way, (at_s, _)) in ways.iter().zip(moments).rev() {
            let (place, _, before) = way[k];
            pins.push((*at_s, self.seconds(place as f32)));
            k = before.unwrap_or(0);
        }
        pins.reverse();
        let sung_s = pins.last().map_or(0.0, |(_, is)| *is);
        pins.push((lasts_s, end(sung_s)));
        (pins, cost / moments.len() as f32)
    }

    /// What it takes to set something to this beat that lasts so long by itself.
    pub fn set(self, moments: &[Moment], lasts_s: f32) -> Set {
        Set {
            pins: self.settled(moments, lasts_s).0,
        }
    }
}

/// Something set to a beat: what was between two syllables goes by evenly between the
/// places they have now.
#[derive(Clone, Debug)]
pub struct Set {
    /// When something was and when it is on the beat, ascending.
    pins: Vec<(f32, f32)>,
}

impl Set {
    /// When something comes that was so many seconds in.
    pub fn seconds(&self, was_s: f32) -> f32 {
        let after = self.pins.partition_point(|(was, _)| *was <= was_s);
        let from = after.checked_sub(1).map_or((0.0, 0.0), |i| self.pins[i]);
        let to = self.pins.get(after).copied();
        let Some(to) = to else {
            return from.1 + was_s - from.0;
        };
        let share = (was_s - from.0) / (to.0 - from.0).max(f32::MIN_POSITIVE);
        from.1 + (to.1 - from.1) * share
    }
}
