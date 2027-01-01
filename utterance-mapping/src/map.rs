//! A map of how the settings sound, to move about on with one finger.
//!
//! Most of the difference a listener hears between any two settings lies in two
//! directions, whatever the music is made of: from still to lively, and from dark to
//! bright. Those are the sides of the map. Every setting has a place on it, by
//! where its knobs stand and how far each of them was heard to carry the sound
//! ([`Knob::carries`]). And every place has a sound: the moods round about, the nearer the
//! more, blended and carried there by the knobs that do it best.
//!
//! The page works out the same while a finger moves
//! (`frontend/src/app/features/studio/sound-map.ts`), and is held to this by
//! `tests/map.json`. `docs/hearing.md` has how far the map goes along with the ear.

use serde::Serialize;

use crate::mapping::{Mapping, Material};
use crate::params::{KNOBS, Knob, KnobName, Params, Scale};

/// A place on the map, 0..1: right toward bright, and up toward lively.
pub type Place = [f64; 2];

/// The part of all there is that the map shows, in the steps that knobs carry a sound.
#[derive(Clone, Copy, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Sheet {
    pub middle: Place,
    /// From the middle to the edges.
    pub half: Place,
}

/// The two maps there are. Bells alone have another set of knobs than anything with a
/// texture in it, and so a way of their own of getting brighter.
#[derive(Clone, Copy, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Sheets {
    pub texture: Sheet,
    pub bells: Sheet,
}

/// Each with every mood on it, and room to go further.
pub const SHEETS: Sheets = Sheets {
    texture: Sheet {
        middle: [8.5, 4.5],
        half: [5.5, 12.0],
    },
    bells: Sheet {
        middle: [10.5, -11.0],
        half: [7.0, 11.0],
    },
};

/// How much sooner a near landmark counts than a far one: high enough that a mood is felt
/// all round its place, and low enough that nothing jumps halfway to the next.
const NEARNESS: i32 = 3;

/// Rounds of sharing out what is left once a knob has come to its end.
const ROUNDS: usize = 5;

/// A way of playing with a place of its own: a mood, or what somebody has made.
#[derive(Clone, Debug)]
pub struct Landmark {
    pub mappings: Vec<Mapping>,
    pub params: Params,
}

/// Whether it is bells and nothing else, which have a map of their own.
fn is_bells(mappings: &[Mapping]) -> bool {
    mappings.iter().all(|m| m.makes() == Material::Events)
}

/// One of the two maps: what it shows, and which way each knob goes on it.
struct Chart {
    sheet: Sheet,
    bells: bool,
}

/// How far up its range each knob of the map is, 0..1, in the order of [`KNOBS`].
type Standing = Vec<f64>;

impl Chart {
    fn of(mappings: &[Mapping]) -> Self {
        let bells = is_bells(mappings);
        Self {
            bells,
            sheet: if bells { SHEETS.bells } else { SHEETS.texture },
        }
    }

    fn carries(&self, knob: &Knob) -> [f64; 2] {
        let carries = knob
            .carries
            .map(|c| if self.bells { c.bells } else { c.texture });
        carries.unwrap_or_default().map(exactly)
    }

    fn place(&self, standing: &Standing) -> Place {
        let mut sum = [0.0; 2];
        for (knob, up) in mapped().zip(standing) {
            let carries = self.carries(knob);
            for (sum, carries) in sum.iter_mut().zip(carries) {
                *sum += carries * up;
            }
        }
        let Sheet { middle, half } = self.sheet;
        [0, 1].map(|i| 0.5 + (sum[i] - middle[i]) / (2.0 * half[i]))
    }

    /// Move knobs until the sound is at `to`, each by as much as it carries the sound that
    /// way: the least there is to turn. One at its end leaves the rest to the others.
    fn carry(&self, mut standing: Standing, to: Place) -> Standing {
        let here = self.place(&standing);
        let mut left = [0, 1].map(|i| (to[i] - here[i]) * 2.0 * self.sheet.half[i]);
        let mut free: Vec<(usize, [f64; 2])> = mapped()
            .map(|knob| self.carries(knob))
            .enumerate()
            .filter(|(_, carries)| *carries != [0.0; 2])
            .collect();
        for _ in 0..ROUNDS {
            let sum = |of: fn(&[f64; 2]) -> f64| free.iter().map(|(_, c)| of(c)).sum::<f64>();
            let (xx, yy, xy) = (
                sum(|c| c[0] * c[0]),
                sum(|c| c[1] * c[1]),
                sum(|c| c[0] * c[1]),
            );
            let det = xx * yy - xy * xy;
            if det < 1e-6 {
                break;
            }
            let by = [
                (yy * left[0] - xy * left[1]) / det,
                (xx * left[1] - xy * left[0]) / det,
            ];
            free.retain(|(i, carries)| {
                let wanted = standing[*i] + carries[0] * by[0] + carries[1] * by[1];
                let got = wanted.clamp(0.0, 1.0);
                for (left, carries) in left.iter_mut().zip(carries) {
                    *left -= carries * (got - standing[*i]);
                }
                standing[*i] = got;
                got == wanted
            });
        }
        standing
    }
}

/// The knobs that the map moves.
fn mapped() -> impl Iterator<Item = &'static Knob> {
    KNOBS.iter().filter(|knob| knob.carries.is_some())
}

/// A number of the table as it is written there: 0.05 and not the nearest `f32` to it.
fn exactly(value: f32) -> f64 {
    (f64::from(value) * 1e6).round() / 1e6
}

/// How far up its range a value of a knob is, as it is heard.
fn standing(knob: &Knob, value: f64) -> f64 {
    let (min, max) = (exactly(knob.min), exactly(knob.max));
    match knob.scale {
        Scale::Even => (value - min) / (max - min),
        Scale::Ratio => (value / min).ln() / (max / min).ln(),
        Scale::Root => ((value - min) / (max - min)).sqrt(),
    }
}

/// The value of a knob so far up its range.
fn value(knob: &Knob, up: f64) -> f64 {
    let (min, max) = (exactly(knob.min), exactly(knob.max));
    match knob.scale {
        Scale::Even => min + (max - min) * up,
        Scale::Ratio => min * (max / min).powf(up),
        Scale::Root => min + (max - min) * up * up,
    }
}

/// The nearest to a value on the grid of the knob's slider.
fn stepped(knob: &Knob, value: f64) -> f64 {
    let (min, max, step) = (exactly(knob.min), exactly(knob.max), exactly(knob.step));
    let stepped = min + ((value - min) / step).round() * step;
    // 0.15000000000000002 is a longer link and no other sound.
    (stepped.min(max) * 1e4).round() / 1e4
}

fn standings(params: &Params) -> Standing {
    mapped()
        .map(|knob| standing(knob, exactly(params.get(knob.name))))
        .collect()
}

/// Where a way of playing lies, which may be off the map.
pub fn place(mappings: &[Mapping], params: &Params) -> Place {
    Chart::of(mappings).place(&standings(params))
}

/// The knobs that make these mappings sound as they do at a place, given the landmarks
/// there are. Knobs that the map leaves alone are not among them, nor are those that do
/// nothing here.
pub fn sound(at: Place, mappings: &[Mapping], landmarks: &[Landmark]) -> Vec<(KnobName, f64)> {
    Chart::of(mappings)
        .sound(at, mappings, &marked(mappings, landmarks))
        .map(|(knob, value)| (knob.name, stepped(knob, value)))
        .collect()
}

/// The same for asking many times over, and between the steps of the sliders: what moves is
/// not to be heard going from one to the next.
pub fn sounds<'a>(
    mappings: &'a [Mapping],
    landmarks: &[Landmark],
) -> impl Fn(Place) -> Vec<(KnobName, f64)> + use<'a> {
    let (chart, marks) = (Chart::of(mappings), marked(mappings, landmarks));
    move |at| {
        let sound = chart.sound(at, mappings, &marks);
        sound.map(|(knob, value)| (knob.name, value)).collect()
    }
}

/// The landmarks on the map that these mappings are on, each with its place.
fn marked(mappings: &[Mapping], landmarks: &[Landmark]) -> Vec<(Standing, Place)> {
    let chart = Chart::of(mappings);
    landmarks
        .iter()
        .filter(|landmark| is_bells(&landmark.mappings) == chart.bells)
        .map(|landmark| {
            let there = standings(&landmark.params);
            let place = chart.place(&there);
            (there, place)
        })
        .collect()
}

impl Chart {
    fn sound(
        &self,
        at: Place,
        mappings: &[Mapping],
        marks: &[(Standing, Place)],
    ) -> impl Iterator<Item = (&'static Knob, f64)> {
        let mut blend = vec![0.0; mapped().count()];
        let mut all = 0.0;
        for (there, place) in marks {
            let away = (place[0] - at[0]).hypot(place[1] - at[1]).max(1e-4);
            let near = away.powi(-NEARNESS);
            all += near;
            for (sum, up) in blend.iter_mut().zip(there) {
                *sum += near * up;
            }
        }
        for sum in &mut blend {
            *sum /= f64::max(all, f64::MIN_POSITIVE);
        }
        mapped()
            .zip(self.carry(blend, at))
            .filter(|(knob, _)| mappings.iter().any(|m| knob.reaches(*m)))
            .map(|(knob, up)| (knob, value(knob, up)))
    }
}
