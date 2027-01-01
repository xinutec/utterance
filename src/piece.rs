//! A piece put together from the takes its settings name. Wiring only: what is musical
//! about it is decided in `utterance-mapping`.

use std::ops::Range;

use utterance_analysis::resample::{resample, to_mono};
use utterance_analysis::voiceprint::Voiceprint;
use utterance_analysis::wav;
use utterance_mapping::beat::{Beat, IN_A_BEAT};
use utterance_mapping::course::Course;
use utterance_mapping::mapping;
use utterance_mapping::over::{Ground, over};
use utterance_mapping::params::Params;
use utterance_mapping::path::Path;
use utterance_mapping::rounds::{Clock, Length, Returns, Round as Turn, rounds};
use utterance_mapping::score::Score;
use utterance_mapping::voice::Voice;
use utterance_realisation::arrange::{Arrangement, Level, arrange, arrange_along, at_share};
use utterance_realisation::loudness;
use utterance_realisation::perform::RENDER_RATE;
use utterance_realisation::piece::{Loop, Piece, Round, balance};
use utterance_realisation::telling::{Retold, Told};

use crate::error::AppError;
use crate::settings::{Joined, Part, Settings};
use crate::store::Store;
use crate::stretch::Stretch;

/// Longest a piece gets by coming round, in seconds.
const LONGEST_S: f32 = 1800.0;

/// Seconds between two looks at where in its take a part is.
pub const LOOK_S: f32 = 0.1;

/// How far apart a part on a path is levelled, in widths of the map. What one more voice
/// makes of it is as much as is left between.
const LEVELLED: f64 = 0.12;

/// Places it is levelled at, at most: each costs as much as a round of it.
const MOST_LEVELS: usize = 24;

/// A piece being made: its first part, which everything else is measured by.
pub struct Making<'a> {
    id: &'a str,
    store: &'a Store,
    voice: &'a Voice,
    settings: &'a Settings,
    /// Each round of the first part, or a single one that is played every time.
    first: Vec<Taken>,
    clock: Clock,
    /// The beat its first part keeps, and every other that keeps one.
    beat: Option<Beat>,
}

/// Once through a take, as one part plays it.
struct Taken {
    score: Score,
    /// The settings on the whole.
    params: Params,
    through: Vec<f32>,
    /// What it is levelled by, evenly spread; nothing where that is the same throughout.
    levels: Vec<Level>,
}

impl Taken {
    /// What is played of it, with these notes.
    fn arranged(&self, score: &Score) -> Arrangement {
        if self.levels.is_empty() {
            arrange(score)
        } else {
            arrange_along(score, &self.levels)
        }
    }
}

/// What a part plays, and where in its take it then is.
pub struct Played {
    pub plays: Loop,
    /// For each arrangement: how far through what it plays of the take, 0..1, every
    /// [`LOOK_S`]. Empty where it goes by evenly.
    pub through: Vec<Vec<f32>>,
    /// Seconds once through it takes, on the whole.
    pub round_s: f32,
}

/// What is played of a take.
pub fn trimmed(take: Voiceprint, trim: Option<Stretch>) -> Voiceprint {
    if trim.is_none() {
        return take;
    }
    let stretch = Stretch::of(trim, take.source.duration_s);
    take.between(stretch)
}

/// A part with the take it is made from, or as much of it as it plays.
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
        let take = trimmed(store.voiceprint(id)?, part.trim);
        Ok(Self { part, take, voice })
    }

    fn score(&self, course: impl Into<Course>) -> Score {
        mapping::score(&self.part.mappings, &self.take, self.voice, course)
    }

    /// How the settings go, once through. `when` says how far into the piece it is, from
    /// how far through the take and how many seconds after its beginning.
    fn course(&self, when: impl Fn(f32, f32) -> f32) -> Course {
        let Part { mappings, path, .. } = self.part;
        let (count, hop_s) = (self.take.frame.count, self.take.frame.hop_s);
        path.as_ref().map_or_else(
            || Course::steady(self.part.knobs),
            |path| {
                let along = path.along(mappings, &self.part.knobs);
                Course::along(count, hop_s, |through, seconds| {
                    along(f64::from(when(through, seconds)))
                })
            },
        )
    }

    /// Seconds once through takes.
    fn lasts_s(&self, course: &Course) -> f32 {
        course.lasts_s(&self.take)
    }

    /// The same, and when the last of its voice is heard.
    fn length(&self, course: &Course) -> Length {
        let hop_s = self.take.frame.hop_s;
        Length {
            own_s: self.lasts_s(course),
            voice_s: course.seconds(self.take.voice_s().end / hop_s, hop_s),
        }
    }

    /// What the part is levelled by along its path, if it has one: as loud and in the same
    /// room at every place as somebody has it who stays there.
    fn levels(&self) -> Option<Levels<'_>> {
        let Part { mappings, path, .. } = self.part;
        let path = path.as_ref()?;
        // Without its beat, which makes nothing louder.
        let free = Params {
            beat: 0.0,
            ..self.part.knobs
        };
        let settings = path.along(mappings, &free);
        let count = (path.length() / LEVELLED).ceil() as usize + 1;
        let count = count.min(MOST_LEVELS);
        let far = |i: usize| path.length() * i as f64 / count.saturating_sub(1).max(1) as f64;
        let places: Vec<f64> = (0..count).map(|i| path.when(far(i))).collect();
        Some(Levels {
            path,
            each: many(&places, |when| Level::of(&self.score(settings(*when)))),
        })
    }

    /// Once through, as its course says, and `when` as it was asked for that.
    fn taken(
        &self,
        course: &Course,
        levels: Option<&Levels<'_>>,
        when: impl Fn(f32, f32) -> f32,
    ) -> Taken {
        let (count, hop_s) = (self.take.frame.count, self.take.frame.hop_s);
        let through = |at_s: f32| (course.frame(at_s, hop_s) / count.max(1) as f32).min(1.0);
        let score = self.score(course.clone());
        let looks = (score.duration_s / LOOK_S).ceil() as usize;
        let level = |levels: &Levels<'_>, i: usize| {
            let at_s = score.duration_s * i as f32 / looks.max(1) as f32;
            levels.at(f64::from(when(through(at_s), at_s)))
        };
        Taken {
            params: course.mean(),
            through: if course.is_steady() {
                Vec::new()
            } else {
                (0..=looks).map(|i| through(i as f32 * LOOK_S)).collect()
            },
            levels: levels
                .map(|levels| (0..=looks).map(|i| level(levels, i)).collect())
                .unwrap_or_default(),
            score,
        }
    }
}

/// What a part on a path is levelled by.
struct Levels<'a> {
    path: &'a Path,
    /// As far along it from each to the next.
    each: Vec<Level>,
}

impl Levels<'_> {
    fn at(&self, when: f64) -> Level {
        let last = self.each.len() - 1;
        let share = self.path.gone(when) / self.path.length().max(f64::MIN_POSITIVE);
        let place = share * last as f64;
        let from = (place as usize).min(last);
        self.each[from].toward(
            self.each[(from + 1).min(last)],
            (place - from as f64) as f32,
        )
    }
}

impl<'a> Making<'a> {
    /// Begin with the take `id`.
    pub fn of(
        id: &'a str,
        settings: &'a Settings,
        voice: &'a Voice,
        store: &'a Store,
    ) -> Result<Self, AppError> {
        let reading = Reading::of(id, &settings.first, voice, store)?;
        let most = |round_s: f32| (LONGEST_S / round_s.max(f32::MIN_POSITIVE)) as u32;
        let beat;
        let (first, clock) = if settings.first.path.is_none() {
            let course = reading.course(|_, _| 0.0).on(&reading.take, None);
            beat = course.beat().map(|(beat, _)| beat);
            let round_s = reading.lasts_s(&course);
            let once = reading.taken(&course, None, |_, _| 0.0);
            let clock = Clock::even(round_s, settings.rounds.min(most(round_s)));
            (vec![once], clock)
        } else {
            let levels = reading.levels();
            let when = |round: u32, count: u32| {
                move |through: f32, _| (round as f32 + through) / count as f32
            };
            let courses = |count: u32| -> Vec<Course> {
                let rounds = 0..count;
                rounds.map(|k| reading.course(when(k, count))).collect()
            };
            let mut going = courses(settings.rounds);
            // How long it is depends on where the path goes, and that on how long it is.
            let whole_s: f32 = going.iter().map(|c| reading.lasts_s(c)).sum();
            if whole_s > LONGEST_S {
                going = courses(most(whole_s / going.len() as f32).max(1));
            }
            let count = going.len() as u32;
            // One beat for all of it, whatever its pace is on the way.
            let middle = going[going.len() / 2].clone().on(&reading.take, None);
            beat = middle.beat().map(|(beat, _)| beat);
            let going = going
                .into_iter()
                .map(|course| course.on(&reading.take, beat));
            let going: Vec<(u32, Course)> = (0..count).zip(going).collect();
            let each = many(&going, |(k, course)| {
                reading.taken(course, levels.as_ref(), when(*k, count))
            });
            let clock = clock(&each, reading.take.source.duration_s);
            (each, clock)
        };
        Ok(Self {
            id,
            store,
            voice,
            settings,
            first,
            clock,
            beat,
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
                arrangements: many(&self.first, |taken| taken.arranged(&taken.score)),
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
        let goes = joined.part.path.is_some();
        let when = |start_s: f32| {
            let count = self.clock.count();
            move |_, seconds: f32| self.clock.rounds(start_s + seconds) / count
        };
        let mut courses: Vec<Course> = Vec::new();
        let mut own = None;
        let turns = rounds(&self.clock, joined.at, joined.returns, |start_s| {
            // Without a path every one of them is the same.
            if goes || courses.is_empty() {
                let course = reading.course(when(start_s));
                // On that of the first part, or where that keeps none on one of its own.
                let round = (self.clock.rounds(start_s) + 1e-3).floor();
                let since_s = start_s - self.clock.seconds(round);
                let beat = self.beat.map(|beat| beat.from(since_s));
                let course = course.on(&reading.take, beat.or(own));
                own = course.beat().map(|(beat, _)| beat);
                courses.push(course);
            }
            reading.length(&courses[courses.len() - 1])
        });
        // Which of the rounds are another than all before: it is enough to play those.
        let hundredths = |seconds: f32| (seconds * 100.0).round() as i64;
        let mut met: Vec<[i64; 2]> = Vec::new();
        let mut others: Vec<(&Course, Turn)> = Vec::new();
        let mut plays = Vec::new();
        for (i, turn) in turns.into_iter().enumerate() {
            let here = [turn.start_s.rem_euclid(below_s), turn.lasts_s].map(hundredths);
            let known = met.iter().position(|m| *m == here).filter(|_| !goes);
            plays.push(Round {
                start_s: turn.start_s,
                plays: known.unwrap_or(others.len()),
            });
            if known.is_none() {
                met.push(here);
                others.push((&courses[if goes { i } else { 0 }], turn));
            }
        }
        let levels = reading.levels();
        let once = courses
            .first()
            .filter(|_| !goes)
            .map(|course| reading.taken(course, None, |_, _| 0.0));
        let played = |taken: &Taken, Turn { start_s, lasts_s }: Turn| {
            let from_s = start_s.rem_euclid(below_s);
            let score = match &ground {
                Some(ground) => over(taken.score.clone(), ground, from_s, &taken.params),
                None => taken.score.clone(),
            };
            let arranged = taken.arranged(&score).up_to(lasts_s);
            (arranged, taken.through.clone())
        };
        let played = many(&others, |(course, turn)| {
            once.as_ref().map_or_else(
                || {
                    let when = when(turn.start_s);
                    played(&reading.taken(course, levels.as_ref(), when), *turn)
                },
                |once| played(once, *turn),
            )
        });
        let (arrangements, through) = played.into_iter().unzip();
        Ok(Played {
            plays: Loop {
                arrangements,
                rounds: plays,
            },
            through,
            round_s: mean(courses.iter().map(|course| reading.lasts_s(course))),
        })
    }

    /// Every part that is not muted.
    pub fn parts(&self) -> Result<Vec<Heard>, AppError> {
        let Settings { first, over, .. } = self.settings;
        let parts: Vec<&Part> = std::iter::once(first)
            .chain(over.iter().map(|joined| &joined.part))
            .collect();
        // Muted ones count, so that the others stay as loud as they were.
        let gains = balance(&parts.iter().map(|part| part.level).collect::<Vec<_>>());
        let mut heard = Vec::new();
        for (i, (part, gain)) in parts.iter().zip(gains).enumerate() {
            if part.muted {
                continue;
            }
            let joined = i.checked_sub(1).map(|i| &over[i]);
            heard.push(Heard {
                trim: part.trim,
                take: joined.map_or_else(|| self.id.to_string(), |joined| joined.take.clone()),
                played: joined.map_or_else(|| Ok(self.first()), |joined| self.joined(joined))?,
                gain,
            });
        }
        Ok(heard)
    }

    /// All of it together.
    pub fn whole(&self) -> Result<Piece, AppError> {
        Ok(self.together(self.parts()?))
    }

    /// Some of its parts together, as loud as they are in it.
    pub fn together(&self, parts: Vec<Heard>) -> Piece {
        let parts = parts.into_iter();
        Piece {
            duration_s: self.duration_s(),
            parts: parts.map(|part| (part.played.plays, part.gain)).collect(),
        }
    }

    /// Seconds from one beat to the next, where it keeps one: each round begins with a bar.
    pub fn beat_s(&self) -> Option<f32> {
        Some(self.beat?.place_s * IN_A_BEAT as f32)
    }
}

/// A part of a piece as it is heard in it.
pub struct Heard {
    /// The recording it is made from, and what of it, if not all.
    pub take: String,
    pub trim: Option<Stretch>,
    pub played: Played,
    pub gain: f32,
}

impl Heard {
    /// Its recording, to be told along with it as loud as it is.
    pub fn told(&self, store: &Store) -> Result<Told, AppError> {
        let Played {
            plays,
            through,
            round_s,
        } = &self.played;
        let take = store.voiceprint(&self.take)?;
        let long_s = take.source.duration_s;
        let Range { start, end } = Stretch::of(self.trim, long_s);
        // From a share of what is played to one of all there is.
        let place = |share: f32| (start + (end - start) * share) / long_s;
        let rounds = plays.rounds.iter().filter_map(|round| {
            let lasts_s = plays.arrangements.get(round.plays)?.duration_s;
            let looks = through.get(round.plays).filter(|looks| !looks.is_empty());
            let count = (lasts_s / LOOK_S).ceil().max(1.0) as usize;
            let at = |i: usize| lasts_s * i as f32 / count as f32;
            Some(Retold {
                start_s: round.start_s,
                lasts_s,
                through: match looks {
                    // As it goes by evenly.
                    None => [0.0, (lasts_s / round_s).min(1.0)].map(place).to_vec(),
                    Some(looks) => {
                        let whole_s = (looks.len() - 1) as f32 * LOOK_S;
                        (0..=count)
                            .map(|i| place(at_share(looks, at(i) / whole_s)))
                            .collect()
                    }
                },
            })
        });
        Ok(Told {
            rounds: rounds.collect(),
            gain: self.gain * loudness::gain_to_match(&trimmed(take, self.trim).rms_db),
            samples: sound(store, &self.take)?,
        })
    }
}

/// A recording as it is played: in one channel, at the rate of everything else.
pub fn sound(store: &Store, id: &str) -> Result<Vec<f32>, AppError> {
    let heard = wav::decode(&store.audio(id)?)?;
    let one = to_mono(heard.samples, heard.channels);
    Ok(resample(&one, heard.sample_rate, RENDER_RATE))
}

/// What `make` makes of each of these, with as many hands as there are.
fn many<T: Sync, R: Send>(of: &[T], make: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let hands = std::thread::available_parallelism().map_or(1, usize::from);
    let some = of.len().div_ceil(hands).max(1);
    std::thread::scope(|scope| {
        let busy: Vec<_> = of
            .chunks(some)
            .map(|some| scope.spawn(|| some.iter().map(&make).collect::<Vec<R>>()))
            .collect();
        let done = busy.into_iter().map(|hand| {
            let result = hand.join();
            result.unwrap_or_else(|why| std::panic::resume_unwind(why))
        });
        done.flatten().collect()
    })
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
