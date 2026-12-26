//! Listening to a sound, and to two against each other.

use serde::Serialize;

use crate::audio::Audio;
use crate::beating::{self, Roughness};
use crate::detect;
use crate::ear::{self, BANDS, Ear, Excitation};
use crate::harmony::harmony;
use crate::loudness::{self, Thirds};
use crate::quality::Quality;
use crate::spectrum::{Shape, Stft, db};
use crate::tone::{self, Partial};

/// Long window, for what needs partials told apart: 186 ms at 44.1 kHz.
const LONG: usize = 8192;
const LONG_HOP: usize = LONG / 2;

/// Seconds a quality is summed up over: about as short as an impression gets.
pub const MOMENT_S: f32 = 0.5;

/// Where bass ends and treble begins, in Hz.
const BASS_BELOW_HZ: f32 = 250.0;
const TREBLE_ABOVE_HZ: f32 = 4000.0;

/// Quietest moment whose qualities are worth comparing, in phon.
const PRESENT_PHON: f32 = 20.0;

/// What one moment of a sound is like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Moment {
    pub loudness: f32,
    pub brightness: f32,
    pub bass: f32,
    pub treble: f32,
    pub fullness: f32,
    pub roughness: f32,
    pub wobble: f32,
    pub breath: f32,
    pub motion: f32,
    /// `None` where there is more noise than anything with a pitch.
    pub harmony: Option<f32>,
}

impl Moment {
    /// This much of a quality a sound has by itself; `None` for the ones that only
    /// exist between two, and for harmony where there is none.
    pub fn of(&self, quality: Quality) -> Option<f32> {
        match quality {
            Quality::Loudness => Some(self.loudness),
            Quality::Brightness => Some(self.brightness),
            Quality::Bass => Some(self.bass),
            Quality::Treble => Some(self.treble),
            Quality::Fullness => Some(self.fullness),
            Quality::Roughness => Some(self.roughness),
            Quality::Wobble => Some(self.wobble),
            Quality::Breath => Some(self.breath),
            Quality::Motion => Some(self.motion),
            Quality::Harmony => self.harmony,
            Quality::Pitch | Quality::Tuning | Quality::Notes => None,
        }
    }
}

/// A sound as a listener has it.
pub struct Heard {
    /// Its qualities, [`MOMENT_S`] apart.
    pub moments: Vec<Moment>,
    /// Its partials, ascending by frequency, [`Heard::note_step_s`] apart.
    pub notes: Vec<Vec<Partial>>,
    pub note_step_s: f32,
    ears: Vec<Excitation>,
}

/// Listen to a sound.
pub fn listen(audio: &Audio) -> Heard {
    let rate = audio.rate;
    let length = audio.len();
    let model = Ear::new(rate);
    let ears: Vec<Excitation> = audio
        .channels
        .iter()
        .map(|c| model.listen(&c[..length]))
        .collect();

    // What is not about the space between two ears is read off their sum.
    let middle: Vec<f32> = (0..length)
        .map(|i| audio.channels.iter().map(|c| c[i]).sum::<f32>() / audio.channels.len() as f32)
        .collect();

    let stft = Stft::new(LONG, LONG_HOP, Shape::Blackman);
    let thirds = Thirds::new(rate, LONG);
    let bin_hz = rate as f32 / LONG as f32;
    let heard = ear::transmissions(stft.bins(), bin_hz);
    let mut roughness = Roughness::new(rate, LONG);
    let (mut patterns, mut rough, mut breath) = (Vec::new(), Vec::new(), Vec::new());
    stft.each(&middle, |_, spectrum| {
        patterns.push(loudness::pattern(
            &thirds.levels(|k| spectrum[k].norm_sqr()),
        ));
        rough.push(roughness.asper(spectrum));
        breath.push(tone::breath_db(&tone::passed(spectrum, &heard)));
    });

    let notes = tone::partials(&middle, rate, LONG, LONG_HOP);
    let harmony: Vec<Option<f32>> = notes
        .iter()
        .zip(&breath)
        .map(|(notes, breath)| harmony(notes).filter(|_| *breath < 0.0))
        .collect();
    let note_step_s = LONG_HOP as f32 / rate as f32;
    let wobble = ears
        .first()
        .map_or_else(Vec::new, |e| beating::wobble(e, MOMENT_S));
    let changing: Vec<f32> = (0..notes.len())
        .map(|n| tone::moved(&notes[n.saturating_sub(1)], &notes[n]).changed / note_step_s)
        .collect();

    let count = (audio.duration_s() / MOMENT_S).ceil() as usize;
    let moments = (0..count)
        .map(|m| {
            let from = (m as f32 * MOMENT_S / note_step_s) as usize;
            let to = (((m + 1) as f32 * MOMENT_S / note_step_s) as usize)
                .max(from + 1)
                .min(patterns.len());
            if from >= to {
                return Moment::default();
            }
            let sones: Vec<f32> = patterns[from..to].iter().map(loudness::sones).collect();
            let whole: f32 = sones.iter().sum();
            // Louder instants shape the impression of a moment more.
            let weighted = |value: &dyn Fn(usize) -> Option<f32>| -> Option<f32> {
                let had = (from..to).filter_map(|i| Some((value(i)?, sones[i - from])));
                let (sum, all) = had.fold((0.0, 0.0), |(s, a), (v, w)| (s + v * w, a + w));
                (all > 0.0).then(|| sum / all)
            };
            let mean = |value: &dyn Fn(usize) -> f32| -> f32 {
                weighted(&|i| Some(value(i))).unwrap_or(0.0)
            };
            Moment {
                loudness: loudness::phons(whole / sones.len() as f32),
                brightness: mean(&|i| loudness::acums(&patterns[i])),
                bass: region(&ears, m, |hz| hz < BASS_BELOW_HZ),
                treble: region(&ears, m, |hz| hz > TREBLE_ABOVE_HZ),
                fullness: mean(&|i| loudness::breadth(&patterns[i])),
                roughness: mean(&|i| rough[i]),
                wobble: wobble.get(m).copied().unwrap_or(0.0),
                breath: mean(&|i| breath[i]),
                motion: changing[from..to].iter().sum::<f32>() / (to - from) as f32,
                harmony: weighted(&|i| harmony[i]),
            }
        })
        .collect();

    Heard {
        moments,
        notes,
        note_step_s,
        ears,
    }
}

/// Mean level over part of the cochlea during one moment, in dB. Averaged in dB,
/// band by band, so losing the top of the treble shows although the loudest
/// treble is untouched.
fn region(ears: &[Excitation], moment: usize, inside: impl Fn(f32) -> bool) -> f32 {
    let bands: Vec<usize> = (0..BANDS).filter(|k| inside(ear::centre_hz(*k))).collect();
    let mut levels = Vec::new();
    for ear in ears {
        let from = (moment as f32 * MOMENT_S / ear.step_s) as usize;
        let to = (((moment + 1) as f32 * MOMENT_S / ear.step_s) as usize).min(ear.masked.len());
        for frame in ear.masked.get(from..to).unwrap_or_default() {
            levels.push(bands.iter().map(|k| db(frame[*k])).sum::<f32>() / bands.len() as f32);
        }
    }
    levels.iter().sum::<f32>() / levels.len().max(1) as f32
}

/// How different two sounds are to a listener.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// Nobody would tell them apart.
    Same,
    /// A careful listener might, side by side.
    Slight,
    /// Anyone would.
    Clear,
}

/// One quality that changed, from the first sound to the second.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub quality: Quality,
    /// Over the whole, in just-noticeable steps; negative is less of it.
    pub steps: f32,
    /// The same in the quality's own unit.
    pub amount: f32,
    /// Where it changed most, in steps — leaving out the most extreme twentieth of
    /// moments, which any two sounds have.
    pub most: f32,
    /// When that was, in seconds.
    pub at_s: f32,
}

/// What a listener would say about two sounds, one after the other.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Difference {
    pub verdict: Verdict,
    /// Share of listeners who would notice, 0..1.
    pub noticed: f32,
    /// Share of the time a difference can be heard, 0..1.
    pub audible: f32,
    /// How strong it is in its plainest moments, in steps above hearing summed
    /// along the cochlea.
    pub plainest: f32,
    /// How strong it is over time, [`MOMENT_S`] apart, the same way.
    pub over_time: Vec<f32>,
    /// Every quality, most changed first.
    pub changes: Vec<Change>,
}

/// Steps above hearing, in the plainest moments, from which a difference is
/// clear rather than slight. Where the listeners of ODAQ stop calling a changed
/// recording excellent (`docs/hearing.md`).
const CLEAR_STEPS: f32 = 3.0;

/// Compare two sounds that share a timeline.
pub fn compare(a: &Heard, b: &Heard) -> Difference {
    let found = detect::audibility(&a.ears, &b.ears);
    let noticed = found.noticed();
    let mut sorted = found.steps.clone();
    sorted.sort_by(f32::total_cmp);
    let plainest = sorted.get(sorted.len() * 95 / 100).copied().unwrap_or(0.0);
    let verdict = if noticed < 0.5 {
        Verdict::Same
    } else if plainest < CLEAR_STEPS {
        Verdict::Slight
    } else {
        Verdict::Clear
    };

    let mut changes: Vec<Change> = Quality::ALL
        .into_iter()
        .filter_map(|q| change(q, a, b))
        .collect();
    changes.sort_by(|x, y| y.weight().total_cmp(&x.weight()));

    let per_moment = (MOMENT_S / found.step_s).max(1.0) as usize;
    Difference {
        verdict,
        noticed,
        plainest,
        audible: found.chance.iter().filter(|c| **c > 0.5).count() as f32
            / found.chance.len().max(1) as f32,
        over_time: found
            .steps
            .chunks(per_moment)
            .map(|c| c.iter().sum::<f32>() / c.len() as f32)
            .collect(),
        changes,
    }
}

impl Change {
    /// How much this change is worth mentioning.
    fn weight(&self) -> f32 {
        self.steps.abs().max(self.most.abs() / 2.0)
    }

    /// Whether a listener would notice this quality change at all.
    pub fn heard(&self) -> bool {
        self.throughout() || self.most.abs() >= 2.0
    }

    /// Whether it changed for the whole of the sound and not in one place.
    fn throughout(&self) -> bool {
        self.steps.abs() >= 1.0
    }

    /// Which way it went, in a word or two.
    pub fn word(&self) -> &'static str {
        self.called(if self.throughout() {
            self.steps
        } else {
            self.most
        })
    }

    /// What going this way is called.
    fn called(&self, way: f32) -> &'static str {
        let (more, less) = self.quality.words();
        if way < 0.0 { less } else { more }
    }
}

/// How one quality differs, or `None` when nothing sounds long enough to say.
fn change(quality: Quality, a: &Heard, b: &Heard) -> Option<Change> {
    let count = a.moments.len().min(b.moments.len());
    // Per moment: how loud it is, how far apart in the unit, and in steps.
    let each: Vec<(usize, f32, f32, f32)> = (0..count)
        .filter_map(|m| {
            let (x, y) = (&a.moments[m], &b.moments[m]);
            let loud = x.loudness.max(y.loudness);
            if loud < PRESENT_PHON {
                return None;
            }
            let (apart, had) = if quality.takes_two() {
                (between(quality, a, b, m)?, 0.0)
            } else {
                let (x, y) = (x.of(quality)?, y.of(quality)?);
                (y - x, x.min(y))
            };
            Some((m, loud, apart, apart / quality.step(had)))
        })
        .collect();
    let whole: f32 = each.iter().map(|e| e.1).sum();
    if whole <= 0.0 {
        return None;
    }
    let mean = |value: fn(&(usize, f32, f32, f32)) -> f32| {
        each.iter().map(|e| value(e) * e.1).sum::<f32>() / whole
    };
    let mut by_size: Vec<&(usize, f32, f32, f32)> = each.iter().collect();
    by_size.sort_by(|x, y| x.3.abs().total_cmp(&y.3.abs()));
    let most = by_size.get(by_size.len() * 95 / 100)?;
    Some(Change {
        quality,
        steps: mean(|e| e.3),
        amount: mean(|e| e.2),
        most: most.3,
        at_s: most.0 as f32 * MOMENT_S,
    })
}

/// The qualities that only exist between two sounds, over one moment.
fn between(quality: Quality, a: &Heard, b: &Heard, moment: usize) -> Option<f32> {
    let from = (moment as f32 * MOMENT_S / a.note_step_s) as usize;
    let to = (((moment + 1) as f32 * MOMENT_S / a.note_step_s) as usize).max(from + 1);
    let moves: Vec<tone::Moved> = (from..to)
        .filter_map(|n| Some((a.notes.get(n)?, b.notes.get(n)?)))
        .filter(|(x, y)| !x.is_empty() || !y.is_empty())
        .map(|(x, y)| tone::moved(x, y))
        .collect();
    if moves.is_empty() {
        return None;
    }
    // The middle one, so a single window that lined up by luck says nothing.
    let typical = |value: fn(&tone::Moved) -> f32| {
        let mut all: Vec<f32> = moves.iter().map(value).collect();
        all.sort_by(f32::total_cmp);
        all[all.len() / 2]
    };
    Some(match quality {
        Quality::Pitch => typical(|m| m.transposed),
        Quality::Tuning => typical(|m| m.retuned),
        _ => 100.0 * typical(|m| m.changed),
    })
}

impl Difference {
    /// What changed in a word or two each, plainest first, for somebody who has just
    /// changed it: whatever holds for the whole of the sound, or failing that whatever
    /// half does. What comes and goes is another thing a second later, and is left out.
    pub fn words(&self) -> Vec<&'static str> {
        let mut lasting: Vec<&Change> = self.changes.iter().collect();
        lasting.sort_by(|x, y| y.steps.abs().total_cmp(&x.steps.abs()));
        let from = |least: f32| -> Vec<&'static str> {
            let plain = lasting.iter().filter(|c| c.steps.abs() >= least);
            plain.map(|c| c.called(c.steps)).collect()
        };
        let plain = from(1.0);
        if plain.is_empty() { from(0.5) } else { plain }
    }

    /// The verdict in a sentence.
    pub fn sentence(&self) -> String {
        let said: Vec<String> = self
            .changes
            .iter()
            .filter(|c| c.heard())
            .map(|c| {
                if c.throughout() {
                    c.word().to_string()
                } else {
                    format!(
                        "{} around {}:{:02}",
                        c.word(),
                        c.at_s as u32 / 60,
                        c.at_s as u32 % 60
                    )
                }
            })
            .collect();
        match (self.verdict, said.as_slice()) {
            (Verdict::Same, _) => "Sounds the same.".to_string(),
            (Verdict::Slight, []) => "Slightly different, in no way that has a name.".to_string(),
            (Verdict::Clear, []) => "Different, in no way that has a name.".to_string(),
            (Verdict::Slight, said) => format!("Slightly different: {}.", said.join(", ")),
            (Verdict::Clear, said) => format!("Clearly different: {}.", said.join(", ")),
        }
    }
}
