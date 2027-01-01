//! One part played over another.
//!
//! Two takes of one voice share its scale and still clash, because each goes through it
//! its own way: heard by `utterance-hearing`, their chords go together no better than
//! chords half a semitone apart. So a part keeps its own movement, and every note of it
//! goes to the nearest one of the chord that the part below it is sounding then.

use crate::params::Params;
use crate::score::Score;
use crate::voicing::glide;

/// Notes that sound together, as places in the octave, 0..1 ascending; never none.
type Chord = Vec<f32>;

/// Nearer than this two notes of a chord are one, in octaves: a third of a semitone.
const SAME_NOTE: f32 = 1.0 / 36.0;

/// Notes of a melody that make a chord: the last ones struck.
const REMEMBERED: usize = 3;

/// How far past halfway to the next note a voice goes before it takes that one, in
/// notes: or one that slides would tremble between two.
const HOLD: f32 = 0.15;

/// How much farther a voice goes to sound a note no other has, in octaves, rather than
/// double one.
const DOUBLING: f32 = 0.5;

/// What a part sounds from moment to moment, for others to take their notes from.
#[derive(Clone, Debug)]
pub struct Ground {
    /// When each chord begins, ascending.
    from_s: Vec<f32>,
    chords: Vec<Chord>,
    /// How long the part is, since it comes round again.
    round_s: f32,
}

impl Ground {
    /// The notes of some scores, each from a moment on, that come round after so many
    /// seconds; or `None` where there are none.
    pub fn of(rounds: &[(f32, &Score)], whole_s: f32) -> Option<Self> {
        let each = rounds
            .iter()
            .map(|(start_s, score)| Self::chords(score, *start_s));
        let (from_s, chords): (Vec<Vec<f32>>, Vec<Vec<Chord>>) = each.unzip();
        let (from_s, chords) = (from_s.concat(), chords.concat());
        (!chords.is_empty()).then_some(Self {
            from_s,
            chords,
            round_s: whole_s.max(f32::MIN_POSITIVE),
        })
    }

    /// When each chord of a score begins that itself begins at `start_s`.
    fn chords(score: &Score, start_s: f32) -> (Vec<f32>, Vec<Chord>) {
        match &score.field {
            Some(field) if field.voice_count() > 0 => (0..field.frames())
                .map(|i| {
                    // Those too soft to be heard as well: they are the same chord.
                    let chord = chord(field.voices.iter().map(|line| line[i]));
                    (start_s + i as f32 * field.hop_s, chord)
                })
                .unzip(),
            _ => (0..score.events.len())
                .map(|i| (start_s + score.events[i].start_s, struck(score, i)))
                .unzip(),
        }
    }

    /// The chord `seconds` in, round and round.
    fn at(&self, seconds: f32) -> &Chord {
        let within = seconds.rem_euclid(self.round_s);
        let begun = self.from_s.partition_point(|from| *from <= within);
        // Before the first of a melody the last one still rings.
        &self.chords[begun.checked_sub(1).unwrap_or(self.chords.len() - 1)]
    }
}

/// Some frequencies as a chord.
fn chord(hz: impl Iterator<Item = f32>) -> Chord {
    let mut chord: Chord = hz.map(|hz| hz.log2().rem_euclid(1.0)).collect();
    chord.sort_by(f32::total_cmp);
    chord.dedup_by(|a, b| *a - *b < SAME_NOTE);
    // The octave is round: its last note may be its first.
    if chord.len() > 1 && chord[0] + 1.0 - chord[chord.len() - 1] < SAME_NOTE {
        chord.pop();
    }
    chord
}

/// The last few different notes of a melody at its `i`th, from its end if need be.
fn struck(score: &Score, i: usize) -> Chord {
    let count = score.events.len();
    let hz = |back: usize| score.events[(i + count - back) % count].hz;
    let last = |notes: usize| chord((0..notes).map(hz));
    (1..=count)
        .map(last)
        .find(|chord| chord.len() == REMEMBERED)
        .unwrap_or_else(|| last(count))
}

/// The pitch of the `n`th note of a chord carried on through every octave, in octaves.
fn note(chord: &Chord, n: i32) -> f32 {
    let count = chord.len() as i32;
    n.div_euclid(count) as f32 + chord[n.rem_euclid(count) as usize]
}

/// Where a pitch lies among those notes: whole numbers are the notes themselves.
fn place(chord: &Chord, pitch: f32) -> f32 {
    let octave = pitch.floor();
    let within = chord.partition_point(|c| *c <= pitch - octave) as i32;
    let below = octave as i32 * chord.len() as i32 + within - 1;
    let (from, to) = (note(chord, below), note(chord, below + 1));
    below as f32 + (pitch - from) / (to - from)
}

/// A score with its notes taken from `ground`, from `from_s` into its round.
pub fn over(mut score: Score, ground: &Ground, from_s: f32, params: &Params) -> Score {
    for event in &mut score.events {
        let chord = ground.at(from_s + event.start_s);
        event.hz = 2f32.powf(note(chord, place(chord, event.hz.log2()).round() as i32));
    }
    if let Some(field) = &mut score.field {
        let mut held: Vec<Option<f32>> = vec![None; field.voice_count()];
        let mut lines = vec![Vec::with_capacity(field.frames()); field.voice_count()];
        for i in 0..field.frames() {
            let chord = ground.at(from_s + i as f32 * field.hop_s);
            let mut below: Option<i32> = None;
            for (v, line) in lines.iter_mut().enumerate() {
                let own = field.voices[v][i].log2();
                let wanted = place(chord, own);
                // The chord may have moved under it, so where it was is a pitch.
                let here = held[v].map_or(wanted, |pitch| place(chord, pitch)).round();
                let mine = if (wanted - here).abs() > 0.5 + HOLD {
                    wanted.round()
                } else {
                    here
                } as i32;
                held[v] = Some(note(chord, mine));
                let taken = match below {
                    Some(below) if mine <= below => {
                        let free = note(chord, below + 1) - own;
                        below + i32::from(free < DOUBLING)
                    }
                    _ => mine,
                };
                below = Some(taken);
                line.push(1200.0 * note(chord, taken));
            }
        }
        let hop_s = field.hop_s;
        for (line, cents) in field.voices.iter_mut().zip(&lines) {
            let slid = glide(cents, hop_s, params);
            *line = slid.iter().map(|c| 2f32.powf(c / 1200.0)).collect();
        }
    }
    score
}
