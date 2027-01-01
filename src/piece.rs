//! A piece put together from the takes its settings name. Wiring only: what is musical
//! about it is decided in `utterance-mapping`.

use utterance_analysis::voiceprint::Voiceprint;
use utterance_mapping::course::Course;
use utterance_mapping::mapping;
use utterance_mapping::over::{Ground, over};
use utterance_mapping::params::Params;
use utterance_mapping::rounds::{Clock, Returns, Round as Turn, rounds};
use utterance_mapping::score::Score;
use utterance_mapping::voice::Voice;
use utterance_realisation::arrange::arrange;
use utterance_realisation::piece::{Loop, Piece, Round, balance};

use crate::error::AppError;
use crate::settings::{Joined, Part, Settings};
use crate::store::Store;

/// Longest a piece gets by coming round, in seconds.
const LONGEST_S: f32 = 1800.0;

/// Seconds between two looks at where in its take a part is.
pub const LOOK_S: f32 = 0.25;

/// A piece being made: its first part, which everything else is measured by.
pub struct Making<'a> {
    store: &'a Store,
    voice: &'a Voice,
    settings: &'a Settings,
    /// Each round of the first part, or a single one that is played every time.
    first: Vec<Taken>,
    clock: Clock,
}

/// Once through a take, as one part plays it.
struct Taken {
    score: Score,
    /// The settings on the whole.
    params: Params,
    through: Vec<f32>,
}

/// What a part plays, and where in its take it then is.
pub struct Played {
    pub plays: Loop,
    /// For each arrangement: how far through the take, 0..1, every [`LOOK_S`]. Empty where
    /// it goes by evenly.
    pub through: Vec<Vec<f32>>,
    /// Seconds once through it takes, on the whole.
    pub round_s: f32,
}

/// A part with the take it is made from.
struct Reading<'a> {
    part: &'a Part,
    take: Voiceprint,
    voice: &'a Voice,
}

impl<'a> Reading<'a> {
    fn of(id: &str, part: &'a Part, voice: &'a Voice, store: &Store) -> Result<Self, AppError> {
        // Refused before anything is made: a mapping that cannot apply still produces a
        // score, with no field, which sounds like consonants over silence.
        if let Some(why) = part.mappings.iter().find_map(|m| m.refusal(voice)) {
            return Err(AppError::Unplayable(why));
        }
        let take = store.voiceprint(id)?;
        Ok(Self { part, take, voice })
    }

    /// Once through, with the settings as they go. `when` says how far into the piece it
    /// is, from how far through the take and how many seconds after its beginning.
    fn taken(&self, when: impl Fn(f32, f32) -> f32) -> Taken {
        let Part {
            mappings,
            knobs,
            path,
            ..
        } = self.part;
        let (count, hop_s) = (self.take.frame.count, self.take.frame.hop_s);
        let course = path.as_ref().map_or_else(
            || Course::steady(*knobs),
            |path| {
                let along = path.along(mappings, knobs);
                Course::along(count, hop_s, |through, seconds| {
                    along(f64::from(when(through, seconds)))
                })
            },
        );
        let score = mapping::score(mappings, &self.take, self.voice, course.clone());
        let looks = (score.duration_s / LOOK_S).ceil() as usize + 1;
        let through = (0..looks).map(|i| {
            let frame = course.frame(i as f32 * LOOK_S, hop_s);
            (frame / count.max(1) as f32).min(1.0)
        });
        Taken {
            params: course.mean(),
            through: if course.is_steady() {
                Vec::new()
            } else {
                through.collect()
            },
            score,
        }
    }
}

impl<'a> Making<'a> {
    /// Begin with the take `id`.
    pub fn of(
        id: &str,
        settings: &'a Settings,
        voice: &'a Voice,
        store: &'a Store,
    ) -> Result<Self, AppError> {
        let reading = Reading::of(id, &settings.first, voice, store)?;
        let long_s = reading.take.source.duration_s.max(f32::MIN_POSITIVE);
        let (first, clock) = if settings.first.path.is_none() {
            let once = reading.taken(|_, _| 0.0);
            let round_s = once.score.duration_s;
            let most = (LONGEST_S / round_s.max(f32::MIN_POSITIVE)) as u32;
            let clock = Clock::even(round_s, settings.rounds.min(most));
            (vec![once], clock)
        } else {
            let most = (LONGEST_S / long_s) as u32;
            let count = settings.rounds.min(most).max(1);
            let each =
                (0..count).map(|k| reading.taken(|through, _| (k as f32 + through) / count as f32));
            let each: Vec<Taken> = each.collect();
            let clock = clock(&each, long_s);
            (each, clock)
        };
        Ok(Self {
            store,
            voice,
            settings,
            first,
            clock,
        })
    }

    /// Seconds until the piece begins again.
    pub fn duration_s(&self) -> f32 {
        self.clock.whole_s()
    }

    /// Seconds in a round of the first part, on the whole.
    pub fn round_s(&self) -> f32 {
        self.clock.whole_s() / self.clock.count()
    }

    /// What the first part plays.
    pub fn first(&self) -> Played {
        let turns = rounds(&self.clock, 0.0, Returns::Freely, |start_s| {
            self.taken_at(start_s).score.duration_s
        });
        // Every round of them is another, or all are the same.
        let same = self.first.len() == 1;
        Played {
            plays: Loop {
                rounds: turns
                    .iter()
                    .enumerate()
                    .map(|(i, turn)| Round {
                        start_s: turn.start_s,
                        plays: if same { 0 } else { i },
                    })
                    .collect(),
                arrangements: self.first.iter().map(|t| arrange(&t.score)).collect(),
            },
            through: self.first.iter().map(|t| t.through.clone()).collect(),
            round_s: self.round_s(),
        }
    }

    /// The round of the first part that plays at a moment.
    fn taken_at(&self, seconds: f32) -> &Taken {
        // A hundredth of a round on, since a round begins where the last one ended.
        let round = (self.clock.rounds(seconds) + 0.01) as usize;
        &self.first[round.min(self.first.len() - 1)]
    }

    /// What another part plays, over the first. Rounds that meet it at the same moment are
    /// the same, for as long as neither of the two goes its way over the map.
    pub fn joined(&self, joined: &Joined) -> Result<Played, AppError> {
        let reading = Reading::of(&joined.take, &joined.part, self.voice, self.store)?;
        let starts = |i: usize| self.clock.seconds(i as f32);
        let below: Vec<(f32, &Score)> = (self.first.iter().enumerate())
            .map(|(i, taken)| (starts(i), &taken.score))
            .collect();
        let even = self.first.len() == 1;
        let below_s = if even {
            self.round_s()
        } else {
            self.duration_s()
        };
        // Over silence there is nothing to follow.
        let ground = Ground::of(&below, below_s);
        let count = self.clock.count();
        let from =
            |start_s: f32| reading.taken(|_, seconds| self.clock.rounds(start_s + seconds) / count);
        let goes = joined.part.path.is_some();
        let once = (!goes).then(|| from(0.0));
        let mut each: Vec<Taken> = Vec::new();
        let turns = rounds(&self.clock, joined.at, joined.returns, |start_s| {
            once.as_ref().map_or_else(
                || {
                    each.push(from(start_s));
                    each[each.len() - 1].score.duration_s
                },
                |once| once.score.duration_s,
            )
        });
        let hundredths = |seconds: f32| (seconds * 100.0).round() as i64;
        let mut met: Vec<[i64; 2]> = Vec::new();
        let mut played = Played {
            plays: Loop {
                arrangements: Vec::new(),
                rounds: Vec::new(),
            },
            through: Vec::new(),
            round_s: mean(once.iter().chain(&each).map(|t| t.score.duration_s)),
        };
        for (i, Turn { start_s, lasts_s }) in turns.into_iter().enumerate() {
            let from_s = start_s.rem_euclid(below_s);
            let here = [from_s, lasts_s].map(hundredths);
            let known = (!goes)
                .then(|| met.iter().position(|m| *m == here))
                .flatten();
            let plays = known.unwrap_or_else(|| {
                let taken = once.as_ref().unwrap_or_else(|| &each[i]);
                let own = taken.score.clone();
                let score = match &ground {
                    Some(ground) => over(own, ground, from_s, &taken.params),
                    None => own,
                };
                played
                    .plays
                    .arrangements
                    .push(arrange(&score).up_to(lasts_s));
                played.through.push(taken.through.clone());
                met.push(here);
                met.len() - 1
            });
            played.plays.rounds.push(Round { start_s, plays });
        }
        Ok(played)
    }

    /// All of it together.
    pub fn whole(&self) -> Result<Piece, AppError> {
        let Settings { first, over, .. } = self.settings;
        let parts: Vec<&Part> = std::iter::once(first)
            .chain(over.iter().map(|joined| &joined.part))
            .collect();
        // Muted ones count, so that the others stay as loud as they were.
        let gains = balance(&parts.iter().map(|part| part.level).collect::<Vec<_>>());
        let sounds = |i: usize| (!parts[i].muted).then_some(gains[i]);
        let mut playing = Vec::new();
        if let Some(gain) = sounds(0) {
            playing.push((self.first().plays, gain));
        }
        for (i, joined) in over.iter().enumerate() {
            if let Some(gain) = sounds(i + 1) {
                playing.push((self.joined(joined)?.plays, gain));
            }
        }
        Ok(Piece {
            duration_s: self.duration_s(),
            parts: playing,
        })
    }
}

/// The mean of some values.
fn mean(values: impl Iterator<Item = f32>) -> f32 {
    let (sum, count) = values.fold((0.0, 0.0f32), |(sum, count), v| (sum + v, count + 1.0));
    sum / count.max(1.0)
}

/// The clock of a first part whose rounds differ, from where in the take each of them is.
fn clock(each: &[Taken], take_s: f32) -> Clock {
    let mut marks = Vec::new();
    let mut start_s = 0.0;
    for (i, Taken { score, through, .. }) in each.iter().enumerate() {
        let looks = through.iter().enumerate().skip(1);
        let within = looks.map(|(look, share)| (*share, look as f32 * LOOK_S));
        // Up to where the next look would be the end.
        let inside = within.take_while(|(share, at)| {
            *share < 1.0 - 0.01 / take_s && *at < score.duration_s - 0.01
        });
        marks.extend(inside.map(|(share, at)| (i as f32 + share, start_s + at)));
        start_s += score.duration_s;
        marks.push(((i + 1) as f32, start_s));
    }
    Clock::of(marks)
}
