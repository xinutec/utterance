//! A score worked out into what each oscillator does: the last decisions, so that
//! playing it takes none.
//!
//! An [`Arrangement`] is what a player needs and all it needs: lines of pitch and
//! gain, a band of moving noise, struck tones, short bursts, a room.
//! [`crate::perform`] plays it into a file; the browser plays the same one live.
//! Whatever is settled here sounds the same in both.

use serde::Serialize;
use utterance_mapping::score::{Event, Field, NoiseEvent, Score};

use crate::loudness::{self, STRETCH_S, Weights};
use crate::perform::RENDER_RATE;

/// Harmonics a tone keeps: past these they are above 5 kHz and few.
pub const HARMONICS: usize = 24;

/// Seconds between points of a sustained line, at least. Everything in it was
/// smoothed over four times as long, and it is what the browser downloads.
const STEP_S: f32 = 0.02;

/// How far toward the dark end a struck note's colour sinks as it dies away: high
/// partials go first, and a tone that kept its attack's brightness sounds made.
const DARKENING: f32 = 0.6;

/// How loudness grows with a partial's amplitude. Partials far enough apart to be
/// heard apart add up in loudness, not in power, so this is what makes two tones
/// of one gain equally loud whatever their colour.
const LOUDNESS_GROWTH: f32 = 0.6;

/// Loudest a consonant gets against the loudest moment of the tones.
const BURST_LEVEL: f32 = 0.7;

/// Noise goes through its band twice, which narrows it to this much of its width;
/// each pass is made wider to match.
const TWICE: f32 = 0.643_594;

/// The breath band's centre over its width, which is nine tenths of it: wide
/// enough to read as air, narrow enough to belong to the notes.
const BREATH_Q: f32 = TWICE / 0.9;

/// How far the outermost voices sit to the side in the driest room and the widest.
const WIDTH: [f32; 2] = [0.25, 0.85];

/// Fractional part of the golden ratio: steps by it never line up.
const GOLDEN: f32 = 0.618_034;

/// Everything needed to play a piece, with nothing left to decide.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Arrangement {
    pub duration_s: f32,
    /// The colours a tone moves between, dark to bright: amplitude per harmonic,
    /// each as loud as the others.
    pub waves: Vec<Vec<f32>>,
    /// Where each harmonic starts, in turns. All together they would peak together,
    /// and the whole would have to be quieter to fit.
    pub phases: Vec<f32>,
    /// What sounds throughout, where the mapping makes it.
    pub chorus: Option<Chorus>,
    /// The struck notes.
    pub strikes: Vec<Strike>,
    /// The consonants.
    pub bursts: Vec<Burst>,
    /// Gain on the notes themselves and on what the room makes of them, from
    /// [`crate::room::echoes`]: one for all of it, or a curve from its beginning to its end
    /// with its points evenly spread ([`at_share`]).
    pub dry: Vec<f32>,
    pub wet: Vec<f32>,
}

/// Where a curve is that goes from the beginning of something to its end, its points evenly
/// spread, a `share` of the way through. A single point is the same throughout.
pub fn at_share(curve: &[f32], share: f32) -> f32 {
    let (from, to, over) = points(curve.len(), share);
    match (curve.get(from), curve.get(to)) {
        (Some(from), Some(to)) => from + (to - from) * over,
        _ => 0.0,
    }
}

/// The two points of `count` evenly spread ones that a `share` of the way through lies
/// between, and how far it is from the one to the other.
fn points(count: usize, share: f32) -> (usize, usize, f32) {
    let last = count.saturating_sub(1);
    // Of something that lasts no time at all it is no number.
    let share = if share > 0.0 { share.min(1.0) } else { 0.0 };
    let place = share * last as f32;
    let from = (place as usize).min(last);
    (from, (from + 1).min(last), place - from as f32)
}

/// What a piece is levelled by: its room, and how loud everything in it is against what the
/// score says. One whose settings change on the way is to be as loud everywhere as it would
/// be with the settings it has there, so it takes one of these every so often.
#[derive(Clone, Copy, Debug)]
pub struct Level {
    /// From 0, close and dry, to 1, a hall.
    space: f32,
    /// The loudest its tones get, which its consonants go by.
    loudest: f32,
    /// What brings it to the loudness of every piece.
    gain: f32,
}

impl Level {
    /// What a score is levelled by that is the same throughout.
    pub fn of(score: &Score) -> Self {
        Tones::of(score, |_| score.space).level(score)
    }

    /// Some of the way from this one to another.
    pub fn toward(self, other: Self, share: f32) -> Self {
        // By ratio, which is how loudness is heard.
        let between = |from: f32, to: f32| from * (to / from).powf(share);
        Self {
            space: self.space + (other.space - self.space) * share,
            loudest: between(self.loudest, other.loudest),
            gain: between(self.gain, other.gain),
        }
    }

    /// The further off, the less of what is heard comes straight from the notes.
    fn room(space: f32) -> (f32, f32) {
        let space = space.clamp(0.0, 1.0);
        (1.0 - 0.45 * space, 0.9 * space)
    }
}

/// How long a part takes to fade where the piece ends before it does.
const FADE_S: f32 = 2.0;

impl Arrangement {
    /// The first `seconds` of the piece, fading at the end if there is more of it.
    pub fn up_to(self, seconds: f32) -> Self {
        // A step more or less is all of it.
        if seconds >= self.duration_s - STEP_S {
            return self;
        }
        let mut cut = self.excerpt(0.0, seconds);
        if let Some(chorus) = &mut cut.chorus {
            let last = chorus.colour.len().saturating_sub(1) as f32;
            let left = |i: usize| ((last - i as f32) * chorus.step_s / FADE_S).min(1.0);
            let lines = chorus.lines.iter_mut().map(|line| &mut line.gain);
            for gain in lines.chain(chorus.breath.iter_mut().map(|b| &mut b.gain)) {
                for (i, g) in gain.iter_mut().enumerate() {
                    *g *= left(i);
                }
            }
        }
        cut
    }

    /// Seconds until the last of its tones has died away.
    pub fn sounds_s(&self) -> f32 {
        let struck = self.strikes.iter().map(|s| s.start_s + s.ring_s);
        let hissed = self.bursts.iter().map(|b| b.start_s + b.duration_s);
        struck.chain(hissed).fold(self.duration_s, f32::max)
    }

    /// `seconds` of the piece from `from_s` on, or as near as there is, as a piece
    /// of its own.
    pub fn excerpt(&self, from_s: f32, seconds: f32) -> Self {
        let from = from_s.clamp(0.0, (self.duration_s - seconds).max(0.0));
        let to = (from + seconds).min(self.duration_s);
        let levels = |curve: &[f32]| -> Vec<f32> {
            let apart_s = self.duration_s / curve.len().saturating_sub(1).max(1) as f32;
            let last = if curve.len() < 2 {
                0
            } else {
                ((to - from) / apart_s).ceil().max(1.0) as usize
            };
            let at = |i: usize| from + (to - from) * i as f32 / last.max(1) as f32;
            (0..=last)
                .map(|i| at_share(curve, at(i) / self.duration_s))
                .collect()
        };
        let cut = |step_s: f32, curve: &[f32]| -> Vec<f32> {
            let last = curve.len().saturating_sub(1);
            curve
                .get((from / step_s) as usize..=((to / step_s).ceil() as usize).min(last))
                .unwrap_or_default()
                .to_vec()
        };
        Self {
            duration_s: to - from,
            waves: self.waves.clone(),
            chorus: self.chorus.as_ref().map(|t| Chorus {
                step_s: t.step_s,
                colour: cut(t.step_s, &t.colour),
                lines: t
                    .lines
                    .iter()
                    .map(|line| Line {
                        pan: line.pan,
                        hz: cut(t.step_s, &line.hz),
                        gain: cut(t.step_s, &line.gain),
                    })
                    .collect(),
                breath: t.breath.as_ref().map(|b| Breath {
                    hz: cut(t.step_s, &b.hz),
                    q: b.q,
                    gain: cut(t.step_s, &b.gain),
                }),
            }),
            strikes: self
                .strikes
                .iter()
                .filter(|s| s.start_s < to && s.start_s + s.ring_s > from)
                .map(|s| s.after(from))
                .collect(),
            bursts: self
                .bursts
                .iter()
                .filter(|b| b.start_s < to && b.start_s + b.duration_s > from)
                .map(|b| Burst {
                    start_s: (b.start_s - from).max(0.0),
                    duration_s: b.duration_s - (from - b.start_s).max(0.0),
                    ..*b
                })
                .collect(),
            phases: self.phases.clone(),
            dry: levels(&self.dry),
            wet: levels(&self.wet),
        }
    }
}

/// Voices that sound from beginning to end. Every curve here has a point each
/// `step_s`, and straight lines between.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Chorus {
    pub step_s: f32,
    /// Position among the waves, 0..1, the same for every voice.
    #[serde(serialize_with = "thousandths")]
    pub colour: Vec<f32>,
    pub lines: Vec<Line>,
    pub breath: Option<Breath>,
}

/// One voice.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Line {
    /// Where it sits, -1 left to 1 right.
    pub pan: f32,
    #[serde(serialize_with = "hundredths")]
    pub hz: Vec<f32>,
    #[serde(serialize_with = "thousandths")]
    pub gain: Vec<f32>,
}

/// White noise through a band that moves with the notes, twice. All noise here is
/// spread evenly over -1..1.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Breath {
    /// Centre of the band, and its centre over its width.
    #[serde(serialize_with = "hundredths")]
    pub hz: Vec<f32>,
    pub q: f32,
    /// Gain on the noise once it has been through.
    #[serde(serialize_with = "ten_thousandths")]
    pub gain: Vec<f32>,
}

/// A tone struck once: loudest at the start, 60 dB down after `ring_s`.
#[derive(Clone, Copy, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Strike {
    pub start_s: f32,
    pub ring_s: f32,
    pub hz: f32,
    pub gain: f32,
    pub pan: f32,
    /// Position among the waves when struck and when gone.
    pub colour: [f32; 2],
}

/// A consonant: noise through a band twice, faded in and out.
#[derive(Clone, Copy, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Burst {
    pub start_s: f32,
    pub duration_s: f32,
    pub hz: f32,
    pub q: f32,
    /// Gain on the noise once it has been through.
    pub gain: f32,
    pub pan: f32,
}

/// Digits that cannot be heard are digits to download: a hundredth of a hertz is a
/// tenth of a cent, and a thousandth of full gain is 60 dB down.
macro_rules! rounded {
    ($($name:ident: $places:expr),*) => {$(
        fn $name<S: serde::Serializer>(values: &[f32], out: S) -> Result<S::Ok, S::Error> {
            out.collect_seq(values.iter().map(|v| (f64::from(*v) * $places).round() / $places))
        }
    )*};
}
rounded!(hundredths: 100.0, thousandths: 1000.0, ten_thousandths: 10_000.0);

/// Work a score out.
pub fn arrange(score: &Score) -> Arrangement {
    let tones = Tones::of(score, |_| score.space);
    let level = tones.level(score);
    tones.arranged(score, &[level])
}

/// The same for one whose settings change on the way, with levels from its beginning to its
/// end, evenly spread.
pub fn arrange_along(score: &Score, levels: &[Level]) -> Arrangement {
    let space = |at_s: f32| level_at(levels, at_s / score.duration_s).map_or(0.0, |l| l.space);
    Tones::of(score, space).arranged(score, levels)
}

/// The level a `share` of the way through.
fn level_at(levels: &[Level], share: f32) -> Option<Level> {
    let (from, to, over) = points(levels.len(), share);
    Some(levels.get(from)?.toward(*levels.get(to)?, over))
}

/// How far to the side things sit in a room.
fn width(space: f32) -> f32 {
    WIDTH[0] + (WIDTH[1] - WIDTH[0]) * space
}

/// What a score sounds with, before anything is levelled.
struct Tones {
    waves: Vec<Vec<f32>>,
    chorus: Option<Chorus>,
    strikes: Vec<Strike>,
}

impl Tones {
    /// In a room that may be another from moment to moment. The voices that sound throughout
    /// keep the seats they have in the one it is on the whole.
    fn of(score: &Score, space: impl Fn(f32) -> f32) -> Self {
        let waves = waves(&score.palette);
        // No spectrum, no tones: inventing one would put energy where the tract put
        // none.
        let toned = !waves.is_empty();
        let chorus = score
            .field
            .as_ref()
            .filter(|_| toned)
            .and_then(|field| chorus(field, score, &waves, width(score.space)));
        let strikes = score
            .events
            .iter()
            .filter(|e| toned && e.hz > 0.0 && e.duration_s > 0.0)
            .enumerate()
            .map(|(i, e)| strike(i, e, score.detune_cents, width(space(e.start_s))))
            .collect();
        Self {
            waves,
            chorus,
            strikes,
        }
    }

    /// What they are levelled by, as one piece.
    fn level(&self, score: &Score) -> Level {
        let powers = |weights: &Weights| {
            let chorus = self.chorus.as_ref();
            powers(
                chorus,
                &self.strikes,
                &self.waves,
                score.duration_s,
                weights,
            )
        };
        let loudest = powers(&Weights::flat())
            .into_iter()
            .fold(0.0f32, f32::max)
            .sqrt();
        // Consonants alone still sound: their own loudest stands in for the tones'.
        let loudest = if loudest > 0.0 { loudest } else { 1.0 };
        let (dry, wet) = Level::room(score.space);
        let weights = Weights::heard(dry, wet);
        let mut heard = powers(&weights);
        if heard.iter().all(|p| *p <= 0.0) {
            // Nothing sustained: go by the loudest consonant.
            let one = |b: Burst| (b.gain / noise_gain(b.hz, b.q)).powi(2) * weights.at(b.hz, b.pan);
            let bursts = bursts(score, |_| (loudest, score.space));
            heard.fill(bursts.map(one).fold(0.0, f32::max));
        }
        Level {
            space: score.space,
            loudest,
            gain: loudness::gain(&heard),
        }
    }

    fn arranged(self, score: &Score, levels: &[Level]) -> Arrangement {
        let gains = |of: fn((f32, f32)) -> f32| -> Vec<f32> {
            let gain = |level: &Level| level.gain * of(Level::room(level.space));
            levels.iter().map(gain).collect()
        };
        let here = |at_s: f32| {
            let level = level_at(levels, at_s / score.duration_s);
            level.map_or((1.0, 0.0), |level| (level.loudest, level.space))
        };
        Arrangement {
            duration_s: score.duration_s,
            waves: self.waves,
            phases: (0..HARMONICS)
                .map(|k| ((k * k) as f32 * GOLDEN).fract())
                .collect(),
            chorus: self.chorus,
            strikes: self.strikes,
            bursts: bursts(score, here).collect(),
            dry: gains(|(dry, _)| dry),
            wet: gains(|(_, wet)| wet),
        }
    }
}

/// The consonants, given the loudest the tones get about a moment, and the room there.
fn bursts(score: &Score, here: impl Fn(f32) -> (f32, f32)) -> impl Iterator<Item = Burst> {
    score
        .noise
        .iter()
        .filter(|n| n.duration_s > 0.0)
        .enumerate()
        .map(move |(i, n)| {
            let (loudest, space) = here(n.start_s);
            burst(i, n, loudest * BURST_LEVEL, width(space))
        })
}

impl Strike {
    /// The same tone once `from_s` of the piece has gone by: as far down and as dark
    /// as it then is, falling as fast as before.
    fn after(&self, from_s: f32) -> Self {
        let gone = (from_s - self.start_s).max(0.0) / self.ring_s;
        let [struck, end] = self.colour;
        Self {
            start_s: (self.start_s - from_s).max(0.0),
            gain: self.gain * 0.001f32.powf(gone),
            colour: [struck, end].map(|c| c + (end - struck) * gone),
            ..*self
        }
    }
}

/// The palette as waves of equal loudness.
fn waves(palette: &[Vec<f32>]) -> Vec<Vec<f32>> {
    palette
        .iter()
        .map(|spectrum| {
            let kept = &spectrum[..spectrum.len().min(HARMONICS)];
            let loudness: f32 = kept.iter().map(|a| a.max(0.0).powf(LOUDNESS_GROWTH)).sum();
            let scale = loudness.max(f32::MIN_POSITIVE).powf(-1.0 / LOUDNESS_GROWTH);
            kept.iter()
                .map(|a| a.max(0.0) * scale)
                .collect::<Vec<f32>>()
        })
        .filter(|wave| wave.iter().any(|a| *a > 0.0))
        .collect()
}

/// How much of each wave sounds at a colour: the two either side of it, blended.
pub fn blend(colour: f32, waves: usize) -> impl Fn(usize) -> f32 {
    let position = colour.clamp(0.0, 1.0) * waves.saturating_sub(1) as f32;
    move |wave| (1.0 - (position - wave as f32).abs()).max(0.0)
}

/// The continuously sounding field, and the breath in it.
fn chorus(field: &Field, score: &Score, waves: &[Vec<f32>], width: f32) -> Option<Chorus> {
    let frames = field.frames();
    if frames == 0 || field.voices.is_empty() {
        return None;
    }
    // A slow piece moves slowly, so it takes no more points than a fast one.
    let step_s = STEP_S.max(2.0 * field.hop_s);
    let points = (score.duration_s / step_s).ceil() as usize + 1;
    let at = |series: &[f32], i: usize| -> f32 {
        // The mean over one step, so nothing between two points is lost.
        let from = ((i as f32 * step_s / field.hop_s) as usize).min(frames - 1);
        let to = (((i + 1) as f32 * step_s / field.hop_s) as usize).clamp(from + 1, frames);
        series[from..to].iter().sum::<f32>() / (to - from) as f32
    };
    // Silent at both ends, so neither clicks.
    let edge = |i: usize| i == 0 || i + 1 == points;
    let colour: Vec<f32> = (0..points).map(|i| at(&field.colour, i)).collect();
    let share: Vec<f32> = (0..points)
        .map(|i| at(&field.breath, i).clamp(0.0, 1.0))
        .collect();

    let count = field.voices.len();
    let lines = field
        .voices
        .iter()
        .zip(&field.gains)
        .enumerate()
        .map(|(v, (hz, gain))| Line {
            pan: seat(v, count) * width,
            hz: (0..points)
                .map(|i| {
                    let astray = wander(v, i as f32 * step_s) * score.detune_cents;
                    at(hz, i) * 2f32.powf(astray / 1200.0)
                })
                .collect(),
            gain: (0..points)
                .map(|i| {
                    if edge(i) {
                        return 0.0;
                    }
                    // What becomes breath is taken from the tone, power for power.
                    at(gain, i).max(0.0) * (1.0 - share[i] * share[i]).sqrt()
                })
                .collect(),
        })
        .collect();

    let breath = share.iter().any(|b| *b > 0.0).then(|| {
        let centres: Vec<f32> = waves.iter().map(|w| centroid(w)).collect();
        let (hz, gain) = (0..points)
            .map(|i| {
                let gains: f32 = field.gains.iter().map(|g| at(g, i)).sum();
                let middle = field
                    .voices
                    .iter()
                    .zip(&field.gains)
                    .map(|(h, g)| at(h, i) * at(g, i))
                    .sum::<f32>()
                    / gains.max(f32::MIN_POSITIVE);
                let blend = blend(colour[i], waves.len());
                let brightness: f32 = centres.iter().enumerate().map(|(w, c)| c * blend(w)).sum();
                let loud = rms(waves, colour[i]);
                let tone = field
                    .gains
                    .iter()
                    .map(|g| (at(g, i) * loud).powi(2))
                    .sum::<f32>()
                    .sqrt();
                // Where the notes' own energy sits; anywhere else it reads as hiss
                // laid over them.
                let hz = (middle * brightness).clamp(60.0, 12_000.0);
                let level = if edge(i) { 0.0 } else { tone * share[i] };
                (hz, level * noise_gain(hz, BREATH_Q))
            })
            .unzip();
        Breath {
            hz,
            q: BREATH_Q,
            gain,
        }
    });

    Some(Chorus {
        step_s,
        colour,
        lines,
        breath,
    })
}

/// One struck note.
fn strike(index: usize, event: &Event, detune_cents: f32, width: f32) -> Strike {
    let astray = wander(index, index as f32) * detune_cents;
    Strike {
        start_s: event.start_s,
        ring_s: event.duration_s,
        hz: event.hz * 2f32.powf(astray / 1200.0),
        gain: event.amplitude,
        pan: scattered(index) * width,
        colour: [event.colour_from, event.colour_to * (1.0 - DARKENING)],
    }
}

/// A place from -1 to 1 for one of many, no two neighbours alike.
fn scattered(index: usize) -> f32 {
    (index as f32 * GOLDEN).fract() * 2.0 - 1.0
}

fn burst(index: usize, event: &NoiseEvent, loudest: f32, width: f32) -> Burst {
    let hz = event.centre_hz.clamp(100.0, 16_000.0);
    let q = (TWICE * hz / event.bandwidth_hz.max(1.0)).clamp(0.3, 20.0);
    Burst {
        start_s: event.start_s.max(0.0),
        duration_s: event.duration_s,
        hz,
        q,
        gain: event.amplitude * loudest * noise_gain(hz, q),
        // Nearer the middle than the voices: they are one mouth's.
        pan: scattered(index) * width / 2.0,
    }
}

/// The gain that brings white noise to an RMS of one once it has been through a
/// band twice. The band is the RBJ cookbook's, which browsers have too.
fn noise_gain(hz: f32, q: f32) -> f32 {
    let turn = std::f32::consts::TAU * hz / RENDER_RATE as f32;
    let alpha = turn.sin() / (2.0 * q);
    // Power through one pass is a/(1+a); this is the same integral for two. The
    // noise itself has a third.
    let power = alpha * (0.5 + alpha) / ((1.0 + alpha) * (1.0 + alpha));
    (3.0 / power).sqrt()
}

/// Where voice `v` of `count` sits: the lowest in the middle, the rest turn about,
/// further out the higher.
fn seat(v: usize, count: usize) -> f32 {
    if count < 2 {
        return 0.0;
    }
    let out = v as f32 / (count - 1) as f32;
    if v % 2 == 1 { -out } else { out }
}

/// A slow drift in -1..1, its own for every voice: singers in a choir are never
/// quite together, and voices locked to the last digit sound like a machine.
fn wander(voice: usize, t: f32) -> f32 {
    let own = (voice as f32 * GOLDEN).fract();
    let sway =
        |hz: f32, phase: f32| (std::f32::consts::TAU * (hz * (0.7 + 0.6 * own) * t + phase)).sin();
    0.6 * sway(0.11, own) + 0.4 * sway(0.29, own * 7.0)
}

/// Power of every harmonic of the tone at a colour, for a line at full gain.
fn harmonics(waves: &[Vec<f32>], colour: f32) -> [f32; HARMONICS] {
    let share = blend(colour, waves.len());
    std::array::from_fn(|k| {
        let amplitude: f32 = waves
            .iter()
            .enumerate()
            .map(|(w, wave)| share(w) * wave.get(k).copied().unwrap_or(0.0))
            .sum();
        amplitude * amplitude / 2.0
    })
}

/// RMS of the tone at a colour, for a line at full gain.
fn rms(waves: &[Vec<f32>], colour: f32) -> f32 {
    harmonics(waves, colour).iter().sum::<f32>().sqrt()
}

/// Where a wave's energy sits, as a multiple of its fundamental.
fn centroid(wave: &[f32]) -> f32 {
    let total: f32 = wave.iter().sum();
    wave.iter()
        .enumerate()
        .map(|(k, a)| (k + 1) as f32 * a)
        .sum::<f32>()
        / total.max(f32::MIN_POSITIVE)
}

/// How fast a struck tone's power falls: 60 dB is a factor of a million.
const FALL: f32 = 13.815_51;

/// Mean power of the tones and breath in every [`STRETCH_S`].
fn powers(
    chorus: Option<&Chorus>,
    strikes: &[Strike],
    waves: &[Vec<f32>],
    duration_s: f32,
    weights: &Weights,
) -> Vec<f32> {
    let mut out = vec![0.0f32; (duration_s / STRETCH_S).ceil() as usize];
    if let Some(chorus) = chorus {
        for (i, colour) in chorus.colour.iter().enumerate() {
            let tone = harmonics(waves, *colour);
            let tones: f32 = chorus
                .lines
                .iter()
                .filter(|l| l.gain[i] > 0.0)
                .map(|l| l.gain[i].powi(2) * weights.tone(&tone, l.hz[i], l.pan))
                .sum();
            let breath = chorus.breath.as_ref().map_or(0.0, |b| {
                (b.gain[i] / noise_gain(b.hz[i], b.q)).powi(2) * weights.at(b.hz[i], 0.0)
            });
            // A step may be longer than a stretch, on a slow piece.
            let covers = |slot: usize| (slot as f32 * STRETCH_S, (slot + 1) as f32 * STRETCH_S);
            let (from, to) = (i as f32 * chorus.step_s, (i + 1) as f32 * chorus.step_s);
            for slot in (from / STRETCH_S) as usize..=(to / STRETCH_S) as usize {
                let (start, end) = covers(slot);
                let shared = (to.min(end) - from.max(start)).max(0.0) / STRETCH_S;
                if let Some(sum) = out.get_mut(slot) {
                    *sum += (tones + breath) * shared;
                }
            }
        }
    }
    for strike in strikes {
        let tone = harmonics(waves, strike.colour[0]);
        let struck = strike.gain.powi(2) * weights.tone(&tone, strike.hz, strike.pan);
        let left = |t: f32| (-FALL * (t - strike.start_s).max(0.0) / strike.ring_s).exp();
        for slot in (strike.start_s / STRETCH_S) as usize
            ..((strike.start_s + strike.ring_s) / STRETCH_S).ceil() as usize
        {
            let (from, to) = (slot as f32 * STRETCH_S, (slot + 1) as f32 * STRETCH_S);
            if let Some(sum) = out.get_mut(slot) {
                *sum += struck * (left(from) - left(to)) * strike.ring_s / FALL / STRETCH_S;
            }
        }
    }
    out
}
