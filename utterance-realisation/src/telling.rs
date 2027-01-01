//! The recording a part is made from, told along with it, at the pace it goes.
//!
//! It is played as it is, a stretch at a time. Where that gets ahead of the music or falls
//! behind, it goes on from elsewhere: from the place near where it should be that sounds most
//! like going on. So a voice keeps its pitch however time is bent, and keeps to the beat.
//! `frontend/src/app/audio/telling.ts` does the same as a page plays; the same is asked of
//! both by their tests.

use std::collections::VecDeque;

use crate::perform::RENDER_RATE;

const RATE: f32 = RENDER_RATE as f32;

/// Seconds a recording may be ahead of the music or behind it: below what anybody hears as
/// late.
const ASTRAY_S: f32 = 0.024;

/// How far about the place for it is looked, farther than one turn of a low voice, and how
/// much of it is compared.
const ABOUT_S: f32 = 0.008;
const LIKE_S: f32 = 0.014;

/// Seconds in which one stretch gives way to the next.
const FADE_S: f32 = 0.01;

/// How closely it is looked when a stretch has to end, and how far ahead for which way it
/// goes.
const LOOK_S: f32 = 0.005;
const WAY_S: f32 = 0.05;

/// A recording, and where in it somebody is from moment to moment of a round of music.
pub struct Told {
    /// In one channel, at the rate of everything.
    pub samples: Vec<f32>,
    /// What plays it as loud as the part.
    pub gain: f32,
    /// Each time through it.
    pub rounds: Vec<Retold>,
}

/// One time through a recording.
#[derive(Clone, Debug)]
pub struct Retold {
    /// Seconds into the piece, and how long it takes.
    pub start_s: f32,
    pub lasts_s: f32,
    /// How far through the recording it is, 0..1, evenly spread over the seconds it takes.
    pub through: Vec<f32>,
}

impl Told {
    /// Seconds into the recording at a moment of a round.
    fn place(&self, round: &Retold, at_s: f32) -> f32 {
        let share = crate::arrange::at_share(&round.through, at_s / round.lasts_s);
        share * self.samples.len() as f32 / RATE
    }

    /// Tell it, a few samples at a time.
    pub fn telling(&self) -> Telling<'_> {
        let rounds = self.rounds.iter().map(|time| Round {
            time,
            at_s: 0.0,
            from_s: self.place(time, 0.0),
            playing: VecDeque::new(),
        });
        Telling {
            told: self,
            rounds: rounds.collect(),
            at: 0,
        }
    }
}

/// A stretch of a recording as it is, in samples: when in the piece it is heard, and from
/// where in the recording on.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    at: usize,
    from: usize,
    lasts: usize,
}

/// A round as far as it has been cut into stretches.
struct Round<'a> {
    time: &'a Retold,
    at_s: f32,
    from_s: f32,
    /// Those not yet heard to their end.
    playing: VecDeque<Stretch>,
}

/// A recording being told.
pub struct Telling<'a> {
    told: &'a Told,
    rounds: Vec<Round<'a>>,
    at: usize,
}

impl Telling<'_> {
    /// The next so many samples of it.
    pub fn next(&mut self, count: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; count];
        let (from, to) = (self.at, self.at + count);
        self.at = to;
        let fade = (FADE_S * RATE) as usize;
        for round in &mut self.rounds {
            // None of them is shorter than it is looked at, but for the last.
            for _ in 0..count / (LOOK_S * RATE) as usize + 2 {
                let begins = (round.time.start_s + round.at_s) * RATE;
                if round.at_s >= round.time.lasts_s || begins >= to as f32 {
                    break;
                }
                let stretch = round.cut(self.told);
                round.playing.push_back(stretch);
            }
            for stretch in &round.playing {
                let ends = stretch.at + stretch.lasts.max(fade) + fade;
                for place in stretch.at.max(from)..ends.min(to) {
                    let since = place - stretch.at;
                    let level = (since as f32 / fade as f32)
                        .min((ends - place) as f32 / fade as f32)
                        .min(1.0);
                    let sample = self.told.samples.get(stretch.from + since);
                    out[place - from] += self.told.gain * level * sample.copied().unwrap_or(0.0);
                }
            }
            round
                .playing
                .retain(|stretch| stretch.at + stretch.lasts.max(fade) + fade > to);
        }
        out
    }
}

impl Round<'_> {
    /// The next stretch: as long as it keeps near enough to where it should be.
    fn cut(&mut self, told: &Told) -> Stretch {
        let (at_s, from_s, until_s) = (self.at_s, self.from_s, self.time.lasts_s);
        let place = |at_s: f32| told.place(self.time, at_s);
        let looks = ((until_s - at_s) / LOOK_S).ceil().max(1.0) as usize;
        let strays = (2..=looks).find(|look| {
            let on_s = *look as f32 * LOOK_S;
            (from_s + on_s - place(at_s + on_s)).abs() > ASTRAY_S
        });
        let lasts_s = (strays.map_or(looks, |look| look - 1) as f32 * LOOK_S).min(until_s - at_s);
        let next_s = at_s + lasts_s;
        // To where it takes longest to go astray again: ahead where it falls behind.
        let there = place(next_s);
        let quick = place(next_s + WAY_S) - there > WAY_S;
        let aim = there + if quick { 1.0 } else { -1.0 } * (ASTRAY_S - ABOUT_S);
        self.from_s = alike(&told.samples, from_s + lasts_s, aim);
        self.at_s = next_s;
        let samples = |seconds: f32| (seconds.max(0.0) * RATE).round() as usize;
        let begins = samples(self.time.start_s + at_s);
        Stretch {
            at: begins,
            from: samples(from_s),
            lasts: samples(self.time.start_s + next_s) - begins,
        }
    }
}

/// The place about `aim` from which on it sounds most as it does from `like` on. All in
/// seconds.
fn alike(samples: &[f32], like: f32, aim: f32) -> f32 {
    let index = |seconds: f32| (seconds.max(0.0) * RATE).round() as usize;
    let count = index(LIKE_S);
    let model = samples.get(index(like)..).unwrap_or_default();
    let model = &model[..model.len().min(count)];
    let likeness = |place: usize| {
        let there = samples.get(place..).unwrap_or_default();
        let pairs = there.iter().zip(model).step_by(2);
        let (both, power) = pairs.fold((0.0f32, 1e-9f32), |(both, power), (x, y)| {
            (both + x * y, power + x * x)
        });
        both / power.sqrt()
    };
    let middle = index(aim);
    let about = index(ABOUT_S);
    let best = |places: &mut dyn Iterator<Item = usize>, or: usize| {
        places.fold((or, likeness(or)), |best, place| {
            let here = likeness(place);
            if here > best.1 { (place, here) } else { best }
        })
    };
    let rough = best(
        &mut (middle.saturating_sub(about)..=middle + about).step_by(4),
        middle,
    );
    let fine = best(&mut (rough.0.saturating_sub(3)..=rough.0 + 3), rough.0);
    fine.0 as f32 / RATE
}
