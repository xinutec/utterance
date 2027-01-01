//! A piece played into samples: oscillators, a filter and a room, with nothing left to
//! decide.
//!
//! A stretch of a few seconds at a time, and handed over before the next is begun: a
//! song slowed down five times is half an hour long, and whole it would take more
//! memory than the server has.

use crate::arrange::{
    Arrangement, Breath, Burst, Chorus, HARMONICS, Line, Strike, at_share, blend,
};
use crate::piece::Piece;
use crate::room::{self, Room};

/// Rate everything is rendered at: what every browser and player expects.
pub const RENDER_RATE: u32 = 44_100;
const RATE: f32 = RENDER_RATE as f32;

/// Samples in one turn of a stored wave; one more closes the loop.
const TABLE: usize = 4096;

/// Harmonics kept in each stored copy of a wave. A high voice uses one with few
/// enough that none passes [`HIGHEST_HZ`], where it would fold back as a wrong
/// note.
const RICHNESS: [usize; 8] = [HARMONICS, 18, 13, 9, 6, 4, 2, 1];
const HIGHEST_HZ: f32 = 20_000.0;

/// How long a struck tone takes to speak, in seconds: never zero, since a tone
/// switched on mid-cycle clicks.
const ATTACK_S: f32 = 0.006;

/// Fade at both ends of a consonant, in seconds.
const BURST_FADE_S: f32 = 0.008;

/// Level from which peaks are rounded off instead of cut.
const KNEE: f32 = 0.8;

/// Two channels of sound.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stereo {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

/// Play `seconds` of a piece. The same one gives the same samples.
pub fn perform(piece: &Piece, seconds: f32) -> Stereo {
    let mut whole = Stereo::default();
    for stretch in stretches(piece, seconds) {
        whole.left.extend(stretch.left);
        whole.right.extend(stretch.right);
    }
    whole
}

/// Samples in so many seconds, in each ear.
pub fn length(seconds: f32) -> usize {
    (seconds.max(0.0) * RATE).ceil() as usize
}

/// Play a piece a stretch at a time: together, what [`perform`] gives.
pub fn stretches(piece: &Piece, seconds: f32) -> impl Iterator<Item = Stereo> + '_ {
    let mut rooms = room::echoes().each_ref().map(|echo| Room::new(echo));
    let end = length(seconds);
    // The last to begin first, to be taken off the end.
    let mut waiting: Vec<_> = piece.rounds().collect();
    waiting.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut playing: Vec<Playing> = Vec::new();
    let mut at = 0;

    std::iter::from_fn(move || {
        let from = at;
        let to = (from + rooms[0].stretch()).min(end);
        if from == to {
            return None;
        }
        at = to;
        while let Some((start_s, plays, gain)) = waiting.pop_if(|next| sample_at(next.0) < to) {
            playing.push(Playing::new(plays, sample_at(start_s), end, gain));
        }
        // What is heard of the notes themselves, and what goes out into the room.
        let silence = || [vec![0.0f32; to - from], vec![0.0f32; to - from]];
        let (mut near, mut far) = (silence(), silence());
        for part in &mut playing {
            let begins = part.start.max(from) - from;
            let notes = part.until(to);
            let gain = |curve: &[f32]| -> Vec<f32> {
                let gone = from + begins - part.start;
                let share = |i: usize| (gone + i) as f32 / RATE / part.piece.duration_s;
                (0..notes.left.len())
                    .map(|i| part.gain * at_share(curve, share(i)))
                    .collect()
            };
            let (dry, wet) = (gain(&part.piece.dry), gain(&part.piece.wet));
            for (ear, notes) in [&notes.left, &notes.right].into_iter().enumerate() {
                let into = near[ear][begins..].iter_mut().zip(&mut far[ear][begins..]);
                let gains = dry.iter().zip(&wet);
                for (((near, far), x), (dry, wet)) in into.zip(notes).zip(gains) {
                    *near += dry * x;
                    *far += wet * x;
                }
            }
        }
        playing.retain(|part| part.ahead.at < part.ahead.end);

        let [left, right] = &mut rooms;
        let heard = |near: &[f32], far: &[f32], room: &mut Room| -> Vec<f32> {
            let answer = room.answer(far);
            near.iter()
                .zip(&answer)
                .map(|(x, y)| rounded(x + y))
                .collect()
        };
        Some(Stereo {
            left: heard(&near[0], &far[0], left),
            right: heard(&near[1], &far[1], right),
        })
    })
}

/// One time through an arrangement, as far as it has got.
struct Playing<'a> {
    piece: &'a Arrangement,
    gain: f32,
    /// The sample of the whole at which it begins; everything else here counts from it.
    start: usize,
    tables: Vec<Vec<Vec<f32>>>,
    voices: Vec<Voice>,
    air: Air,
    ahead: Ahead,
}

impl<'a> Playing<'a> {
    fn new(piece: &'a Arrangement, start: usize, end: usize, gain: f32) -> Self {
        let lines = piece.chorus.iter().flat_map(|chorus| &chorus.lines);
        Self {
            piece,
            gain,
            start,
            tables: tables(&piece.waves, &piece.phases),
            voices: lines.map(|_| Voice::default()).collect(),
            air: Air::default(),
            // Bells ring on after the last note, for as long as anything does.
            ahead: Ahead::of(length(piece.sounds_s()).min(end - start)),
        }
    }

    /// The notes from where it had got to until sample `until` of the whole.
    fn until(&mut self, until: usize) -> Stereo {
        let Self { piece, ahead, .. } = self;
        let from = ahead.at;
        let to = (until - self.start).min(ahead.end);
        if let Some(chorus) = &piece.chorus {
            for (line, voice) in chorus.lines.iter().zip(&mut self.voices) {
                sing(ahead, line, chorus, &self.tables, voice, to);
            }
            if let Some(breath) = &chorus.breath {
                breathe(ahead, breath, chorus.step_s, &mut self.air, to);
            }
        }
        // What begins in this stretch, all of it: the end waits its turn.
        let begins = |start_s: f32| (from..to).contains(&sample_at(start_s));
        for strike in piece.strikes.iter().filter(|s| begins(s.start_s)) {
            ring(ahead, strike, &self.tables);
        }
        for (i, burst) in piece.bursts.iter().enumerate() {
            if begins(burst.start_s) {
                hiss(ahead, burst, i);
            }
        }
        ahead.take(to)
    }
}

/// Which sample a moment is.
fn sample_at(seconds: f32) -> usize {
    (seconds.max(0.0) * RATE) as usize
}

/// Samples being worked out: those from `at` on, which nobody has had yet.
struct Ahead {
    at: usize,
    /// Where there is nothing more to come.
    end: usize,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl Ahead {
    fn of(end: usize) -> Self {
        Self {
            at: 0,
            end,
            left: Vec::new(),
            right: Vec::new(),
        }
    }

    /// Both ears between two samples, as far as there are any. Nothing before
    /// `at`, which is gone.
    fn both(&mut self, from: usize, to: usize) -> impl Iterator<Item = (&mut f32, &mut f32)> {
        let to = to.clamp(self.at, self.end) - self.at;
        let from = from.max(self.at) - self.at;
        if self.left.len() < to {
            self.left.resize(to, 0.0);
            self.right.resize(to, 0.0);
        }
        let from = from.min(to);
        self.left[from..to]
            .iter_mut()
            .zip(&mut self.right[from..to])
    }

    /// Hand over everything before sample `to`.
    fn take(&mut self, to: usize) -> Stereo {
        let count = to - self.at;
        self.at = to;
        let first = |channel: &mut Vec<f32>| {
            channel.resize(channel.len().max(count), 0.0);
            let rest = channel.split_off(count);
            std::mem::replace(channel, rest)
        };
        Stereo {
            left: first(&mut self.left),
            right: first(&mut self.right),
        }
    }
}

/// Straight through below the knee, then ever more reluctantly toward full scale.
fn rounded(x: f32) -> f32 {
    let size = x.abs();
    if size <= KNEE {
        x
    } else {
        x.signum() * (KNEE + (1.0 - KNEE) * ((size - KNEE) / (1.0 - KNEE)).tanh())
    }
}

/// Every wave at every richness.
fn tables(waves: &[Vec<f32>], phases: &[f32]) -> Vec<Vec<Vec<f32>>> {
    waves
        .iter()
        .map(|wave| {
            RICHNESS
                .iter()
                .map(|&harmonics| {
                    let mut table = vec![0.0f32; TABLE + 1];
                    for (k, (amplitude, phase)) in
                        wave.iter().zip(phases).take(harmonics).enumerate()
                    {
                        for (i, slot) in table.iter_mut().enumerate() {
                            // Turned round first, so the last harmonic is as exact
                            // as the first.
                            let turn = ((k + 1) * i % TABLE) as f32 / TABLE as f32;
                            *slot += amplitude * (std::f32::consts::TAU * (turn + phase)).sin();
                        }
                    }
                    table
                })
                .collect()
        })
        .collect()
}

fn read(table: &[f32], phase: f32) -> f32 {
    let position = phase * TABLE as f32;
    let i = (position as usize).min(TABLE - 1);
    table[i] + (table[i + 1] - table[i]) * (position - i as f32)
}

/// Equal power across the width: as loud in the middle as at the side.
pub fn sides(pan: f32) -> (f32, f32) {
    let angle = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    (angle.cos(), angle.sin())
}

/// Turns a phase moves by in one sample.
fn turns(hz: f32) -> f64 {
    f64::from(hz) / f64::from(RATE)
}

/// The richest copy of each wave whose harmonics can all be rendered at `hz`.
fn richness(hz: f32) -> usize {
    RICHNESS
        .iter()
        .position(|h| *h as f32 * hz < HIGHEST_HZ)
        .unwrap_or(RICHNESS.len() - 1)
}

/// The waves sounding while the colour moves from one place to another, each with
/// its share at both ends.
fn sounding(tables: &[Vec<Vec<f32>>], rich: usize, colour: [f32; 2]) -> Vec<(&[f32], f32, f32)> {
    let [was, is] = colour.map(|c| blend(c, tables.len()));
    tables
        .iter()
        .enumerate()
        .map(|(w, table)| (table[rich].as_slice(), was(w), is(w)))
        .filter(|(_, a, b)| a + b > 0.0)
        .collect()
}

/// One sample of the waves sounding, `along` the way between the two colours.
fn mixed(sounding: &[(&[f32], f32, f32)], phase: f64, along: f32) -> f32 {
    sounding
        .iter()
        .map(|(table, a, b)| (a + (b - a) * along) * read(table, phase as f32))
        .sum()
}

/// How far one voice of the chorus has got.
#[derive(Default)]
struct Voice {
    /// The last point of its curves it has reached.
    point: usize,
    /// In turns, and in f64 kept below one: a phase that only grows loses the digits
    /// its pitch is in.
    phase: f64,
}

/// One voice of the chorus, from where it had got to until at least sample `until`.
fn sing(
    out: &mut Ahead,
    line: &Line,
    chorus: &Chorus,
    tables: &[Vec<Vec<f32>>],
    voice: &mut Voice,
    until: usize,
) {
    let (left, right) = sides(line.pan);
    let sample_at = |i: usize| (i as f32 * chorus.step_s * RATE).round() as usize;
    let last = line.hz.len().min(line.gain.len()).min(chorus.colour.len());
    let Voice { point, phase } = voice;
    for i in *point + 1..last {
        let (from, to) = (sample_at(i - 1), sample_at(i));
        if from >= until {
            break;
        }
        *point = i;
        let [low, high] = [line.hz[i - 1], line.hz[i]];
        let [before, after] = [line.gain[i - 1], line.gain[i]];
        let span = (to - from).max(1) as f32;
        if before <= 0.0 && after <= 0.0 {
            *phase = (*phase + turns(f32::midpoint(low, high)) * f64::from(span)).fract();
            continue;
        }
        let colour = [chorus.colour[i - 1], chorus.colour[i]];
        let waves = sounding(tables, richness(low.max(high)), colour);
        for (s, (l, r)) in out.both(from, to).enumerate() {
            let along = s as f32 / span;
            let x = mixed(&waves, *phase, along) * (before + (after - before) * along);
            *l += x * left;
            *r += x * right;
            *phase += turns(low + (high - low) * along);
            *phase -= phase.floor();
        }
    }
}

/// Samples between looks at which waves a struck tone is made of.
const COLOUR_STEP: usize = 512;

/// One struck tone, from its attack until it is gone.
fn ring(out: &mut Ahead, strike: &Strike, tables: &[Vec<Vec<f32>>]) {
    let (left, right) = sides(strike.pan);
    let start = sample_at(strike.start_s);
    let whole = (strike.ring_s * RATE).max(1.0);
    let step = turns(strike.hz);
    // What is left of the tone after each sample: 60 dB down at the end.
    let decay = 0.001f64.powf(1.0 / f64::from(whole));
    let colour_at = |i: usize| {
        let [struck, gone] = strike.colour;
        struck + (gone - struck) * i as f32 / whole
    };
    let (mut phase, mut loud) = (0.0f64, f64::from(strike.gain));
    for from in (0..whole as usize).step_by(COLOUR_STEP) {
        let colour = [colour_at(from), colour_at(from + COLOUR_STEP)];
        let waves = sounding(tables, richness(strike.hz), colour);
        let to = (from + COLOUR_STEP).min(whole as usize);
        for (i, (l, r)) in (from..).zip(out.both(start + from, start + to)) {
            let along = (i - from) as f32 / COLOUR_STEP as f32;
            let spoken = (i as f32 / (ATTACK_S * RATE)).min(1.0);
            let x = mixed(&waves, phase, along) * loud as f32 * spoken;
            *l += x * left;
            *r += x * right;
            phase += step;
            phase -= phase.floor();
            loud *= decay;
        }
    }
}

/// Noise through a band: the RBJ cookbook's band-pass, which browsers have too,
/// twice over — once leaves a hiss above the notes and a rumble under every *s*.
#[derive(Default)]
struct Band {
    b0: f32,
    a1: f32,
    a2: f32,
    /// What went into each pass and came out of the last, two samples back.
    past: [[f32; 2]; 3],
}

impl Band {
    fn tune(&mut self, hz: f32, q: f32) {
        let turn = std::f32::consts::TAU * hz.clamp(20.0, 0.45 * RATE) / RATE;
        let alpha = turn.sin() / (2.0 * q);
        self.b0 = alpha / (1.0 + alpha);
        self.a1 = -2.0 * turn.cos() / (1.0 + alpha);
        self.a2 = (1.0 - alpha) / (1.0 + alpha);
    }

    fn step(&mut self, x: f32) -> f32 {
        let mut x = x;
        for pass in 0..2 {
            let ([before, after], [y1, y2]) = (self.past[pass], self.past[pass + 1]);
            let y = self.b0 * (x - after) - self.a1 * y1 - self.a2 * y2;
            self.past[pass] = [x, before];
            x = y;
        }
        self.past[2] = [x, self.past[2][0]];
        x
    }
}

/// Samples between adjustments of a moving band.
const RETUNE: usize = 128;

/// The breath in the chorus, as far as it has got.
struct Air {
    noise: Noise,
    band: Band,
}

impl Default for Air {
    fn default() -> Self {
        Self {
            noise: Noise::seeded(0x5EED),
            band: Band::default(),
        }
    }
}

/// The breath in the chorus, from where it had got to until sample `until`.
fn breathe(out: &mut Ahead, breath: &Breath, step_s: f32, air: &mut Air, until: usize) {
    let (left, right) = sides(0.0);
    let last = breath.hz.len().saturating_sub(1);
    let from = out.at;
    for (s, (l, r)) in (from..).zip(out.both(from, until)) {
        let position = s as f32 / RATE / step_s;
        let i = (position as usize).min(last);
        let along = (position - i as f32).min(1.0);
        let between = |curve: &[f32]| curve[i] + (curve[(i + 1).min(last)] - curve[i]) * along;
        if s % RETUNE == 0 {
            air.band.tune(between(&breath.hz), breath.q);
        }
        let x = air.band.step(air.noise.next()) * between(&breath.gain);
        *l += x * left;
        *r += x * right;
    }
}

fn hiss(out: &mut Ahead, burst: &Burst, index: usize) {
    let (left, right) = sides(burst.pan);
    let mut noise = Noise::seeded(index as u32 + 1);
    let mut band = Band::default();
    band.tune(burst.hz, burst.q);
    let start = sample_at(burst.start_s);
    let length = (burst.duration_s * RATE) as usize;
    let fade = (BURST_FADE_S * RATE).min(length as f32 / 2.0);
    for (i, (l, r)) in out.both(start, start + length).enumerate() {
        let edge = (i as f32 / fade).min((length - i) as f32 / fade).min(1.0);
        let x = band.step(noise.next()) * burst.gain * edge;
        *l += x * left;
        *r += x * right;
    }
}

/// A deterministic noise source: an xorshift seeded from an index, so renders are
/// reproducible.
pub(crate) struct Noise(u32);

impl Noise {
    pub(crate) fn seeded(index: u32) -> Self {
        // Any non-zero state will do; xorshift is stuck at zero.
        Noise(index.wrapping_mul(2_654_435_761).max(1))
    }

    /// The next sample, in -1..1.
    pub(crate) fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}
