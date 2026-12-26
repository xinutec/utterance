//! How far each knob carries the sound across the map, as the ear model has it: where
//! the numbers of `Knob::carries` come from. And how far the map as it is goes along with
//! the ear.
//!
//! ```text
//! cargo run --release --bin map        # every take in data/, some minutes
//! ```
//!
//! Chance settings are played on every take, each take is reckoned from its own middle,
//! and a line is drawn through what was heard. One take by itself says little: two
//! passages of it differ as much about a setting as two takes do.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use utterance::piece::Making;
use utterance::settings::Settings;
use utterance::store::{Role, Store};
use utterance::voice;
use utterance_hearing::audio::Audio;
use utterance_hearing::compare::{Moment, listen};
use utterance_hearing::quality::Quality;
use utterance_mapping::map::{Landmark, place, sound};
use utterance_mapping::mapping::Mapping::{self, Field, Notes, Tonnetz};
use utterance_mapping::moods::MOODS;
use utterance_mapping::params::{KNOBS, Knob, Params, Scale};
use utterance_mapping::voice::Voice;
use utterance_realisation::perform::{RENDER_RATE, perform};

/// Seconds of each piece that are listened to, and how far in.
const EXCERPT_S: f32 = 8.0;
const FROM: f32 = 0.3;

/// Chance settings played for each of the two maps: fewer than this, and two knobs that
/// happened to move together get the credit for each other.
const SETTINGS: usize = 160;

/// What makes a sound bright and what makes it lively, which is most of what one setting
/// differs in from another, by the names the ear model has for it.
const BRIGHT: [(Quality, f32); 2] = [(Quality::Brightness, 0.8), (Quality::Fullness, 0.6)];
const LIVELY: [(Quality, f32); 2] = [(Quality::Wobble, 0.96), (Quality::Motion, 0.27)];

/// Something to listen to, and what it was heard to be: bright and lively, in steps.
struct Heard {
    settings: String,
    was: [f32; 2],
}

/// Steps from none of a quality to this much of it.
fn steps(quality: Quality, amount: f32) -> f32 {
    let parts = 200;
    let each = amount / parts as f32;
    (0..parts)
        .map(|i| each / quality.step((i as f32 + 0.5) * each))
        .sum()
}

/// Play every setting on every take and say how it compares with the others there.
fn hear(store: &Store, voice: &Voice, all: Vec<String>) -> anyhow::Result<Vec<Heard>> {
    let takes: Vec<String> = store
        .list()?
        .into_iter()
        .filter(|take| take.role == Role::Material)
        .map(|take| take.id)
        .collect();
    let once = |id: &str, settings: &str| -> anyhow::Result<[f32; 2]> {
        let settings = Settings::read(settings)?;
        let piece = Making::of(id, &settings, voice, store)?.whole()?;
        let piece = piece.excerpt(FROM * piece.duration_s, EXCERPT_S);
        let sound = perform(&piece, piece.duration_s);
        let heard = listen(&Audio {
            rate: RENDER_RATE,
            channels: vec![sound.left, sound.right],
        });
        let there: Vec<&Moment> = heard.moments.iter().filter(|m| m.loudness > 20.0).collect();
        let mean = |quality: Quality| {
            let had: Vec<f32> = there.iter().filter_map(|m| m.of(quality)).collect();
            had.iter().sum::<f32>() / had.len().max(1) as f32
        };
        Ok([BRIGHT, LIVELY].map(|made_of| {
            let made_of = made_of.into_iter();
            made_of
                .map(|(quality, share)| share * steps(quality, mean(quality)))
                .sum()
        }))
    };

    let (next, heard) = (AtomicUsize::new(0), Mutex::new(BTreeMap::new()));
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get() / 2) {
            scope.spawn(|| {
                loop {
                    let job = next.fetch_add(1, Ordering::Relaxed);
                    let (take, i) = (job / all.len(), job % all.len());
                    let Some(id) = takes.get(take) else { break };
                    match once(id, &all[i]) {
                        Ok(was) => {
                            let mut heard = heard
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            heard.insert((i, take), was);
                        }
                        Err(why) => eprintln!("{id} with {}: {why}", all[i]),
                    }
                }
            });
        }
    });
    let heard = heard
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mean = |values: Vec<[f32; 2]>| -> [f32; 2] {
        [0, 1].map(|k| values.iter().map(|v| v[k]).sum::<f32>() / values.len().max(1) as f32)
    };
    // Each take from its own middle, so that what is left is the setting's.
    let middle: Vec<[f32; 2]> = (0..takes.len())
        .map(|t| {
            mean(
                heard
                    .iter()
                    .filter(|((_, take), _)| *take == t)
                    .map(|(_, v)| *v)
                    .collect(),
            )
        })
        .collect();
    Ok(all
        .into_iter()
        .enumerate()
        .map(|(i, settings)| {
            let there = (0..takes.len()).filter_map(|t| {
                let was = heard.get(&(i, t))?;
                Some([0, 1].map(|k| was[k] - middle[t][k]))
            });
            Heard {
                settings,
                was: mean(there.collect()),
            }
        })
        .collect())
}

fn named(mappings: &[Mapping]) -> String {
    let names: Vec<&str> = mappings.iter().map(|m| m.name()).collect();
    format!("mapping={}", names.join(","))
}

/// The knobs of the map that do anything to these mappings.
fn knobs(mappings: &[Mapping]) -> impl Iterator<Item = &'static Knob> {
    let reached = |knob: &&Knob| mappings.iter().any(|m| knob.reaches(*m));
    KNOBS
        .iter()
        .filter(|knob| knob.carries.is_some())
        .filter(reached)
}

/// How far up its range a value is, and back, as the map reckons it.
fn up(knob: &Knob, value: f32) -> f32 {
    match knob.scale {
        Scale::Even => (value - knob.min) / (knob.max - knob.min),
        Scale::Ratio => (value / knob.min).ln() / (knob.max / knob.min).ln(),
        Scale::Root => ((value - knob.min) / (knob.max - knob.min)).sqrt(),
    }
}

fn down(knob: &Knob, up: f32) -> f32 {
    match knob.scale {
        Scale::Even => knob.min + (knob.max - knob.min) * up,
        Scale::Ratio => knob.min * (knob.max / knob.min).powf(up),
        Scale::Root => knob.min + (knob.max - knob.min) * up * up,
    }
}

/// The line through `rows` that comes nearest to `wanted`: a weight a column, and how
/// high it starts. Pulled a little toward nothing, or two knobs that happened to move
/// together would each be given the other's doing.
fn line(rows: &[Vec<f32>], wanted: &[f32]) -> Vec<f32> {
    let width = rows.first().map_or(0, Vec::len) + 1;
    let at = |row: &[f32], i: usize| row.get(i).copied().unwrap_or(1.0);
    let mut m: Vec<Vec<f32>> = (0..width)
        .map(|a| {
            let sum = |of: &dyn Fn(&[f32], f32) -> f32| -> f32 {
                rows.iter().zip(wanted).map(|(row, y)| of(row, *y)).sum()
            };
            let mut line: Vec<f32> = (0..width)
                .map(|b| sum(&|row, _| at(row, a) * at(row, b)))
                .collect();
            if a + 1 < width {
                line[a] += 0.3;
            }
            line.push(sum(&|row, y| at(row, a) * y));
            line
        })
        .collect();
    for i in 0..width {
        let pivot = (i..width).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()));
        m.swap(i, pivot.unwrap_or(i));
        let top = m[i].clone();
        for (_, row) in m.iter_mut().enumerate().filter(|(r, _)| *r != i) {
            let by = row[i] / top[i];
            for (x, t) in row.iter_mut().zip(&top) {
                *x -= by * t;
            }
        }
    }
    (0..width).map(|i| m[i][width] / m[i][i]).collect()
}

/// Parts the settings are cut into, each left out once to see how much hangs on it.
const LEFT_OUT: usize = 10;

/// The same line, and how far each weight of it may be off: by how much it moves when a
/// tenth of the settings is left out.
fn line_and_doubt(rows: &[Vec<f32>], wanted: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let without = |part: usize| {
        let kept = rows.iter().zip(wanted).enumerate();
        let kept = kept.filter(|(i, _)| i % LEFT_OUT != part);
        let (rows, wanted): (Vec<Vec<f32>>, Vec<f32>) =
            kept.map(|(_, (row, y))| (row.clone(), *y)).unzip();
        line(&rows, &wanted)
    };
    let others: Vec<Vec<f32>> = (0..LEFT_OUT).map(without).collect();
    let doubt = |i: usize| {
        let mean = others.iter().map(|o| o[i]).sum::<f32>() / LEFT_OUT as f32;
        let spread = others.iter().map(|o| (o[i] - mean).powi(2)).sum::<f32>();
        (spread * (1.0 - 1.0 / LEFT_OUT as f32)).sqrt()
    };
    let whole = line(rows, wanted);
    let doubts = (0..whole.len()).map(doubt).collect();
    (whole, doubts)
}

fn agree(a: &[f32], b: &[f32]) -> f32 {
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let (ma, mb) = (mean(a), mean(b));
    let sum = |of: &dyn Fn(f32, f32) -> f32| -> f32 {
        a.iter().zip(b).map(|(x, y)| of(x - ma, y - mb)).sum()
    };
    sum(&|x, y| x * y) / (sum(&|x, _| x * x) * sum(&|_, y| y * y)).sqrt()
}

/// What every knob was heard to do, beside what the table says it does.
fn carries(
    store: &Store,
    voice: &Voice,
    name: &str,
    mappings: &[&[Mapping]],
) -> anyhow::Result<()> {
    let mut state = 88_172_645_463_325_252u64;
    let mut roll = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 40) as f32 / (1u64 << 24) as f32
    };
    let columns: Vec<&Knob> = knobs(mappings[0]).collect();
    // What is played, how far up its range each knob stands, and where the map has that.
    let (mut all, mut rows, mut lie) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..SETTINGS {
        let mappings = mappings[i % mappings.len()];
        let (mut settings, mut params) = (named(mappings), Params::default());
        let mut row = Vec::new();
        for knob in &columns {
            let steps = (down(knob, roll()) - knob.min) / knob.step;
            let value = (knob.min + steps.round() * knob.step).min(knob.max);
            let _ = write!(settings, "&{}={value}", knob.name);
            params = params.with(knob.name, value);
            row.push(up(knob, value));
        }
        all.push(settings);
        rows.push(row);
        lie.push(place(mappings, &params));
    }
    let heard = hear(store, voice, all)?;
    println!("\n{name}, from the lowest setting to the highest, in steps (and in the table):");
    println!("  {:<13} {:>19} {:>19}", "", "bright", "lively");
    let fits = [0, 1].map(|k| {
        let was: Vec<f32> = heard.iter().map(|h| h.was[k]).collect();
        line_and_doubt(&rows, &was)
    });
    for (i, knob) in columns.iter().enumerate() {
        let table = knob.carries.map(|c| {
            if mappings[0] == [Notes] {
                c.bells
            } else {
                c.texture
            }
        });
        let [x, y] = [0, 1].map(|k| {
            let (fit, doubt) = &fits[k];
            let table = table.unwrap_or_default()[k];
            format!("{:+.1} ±{:.1} ({table:+.1})", fit[i], doubt[i])
        });
        println!("  {:<13} {x:>19} {y:>19}", knob.name.name());
    }
    let [x, y] = [0, 1].map(|k| {
        let at = lie.iter().map(|at| at[k] as f32).collect::<Vec<_>>();
        let was = heard.iter().map(|h| h.was[k]).collect::<Vec<_>>();
        (agree(&at, &was), at.iter().sum::<f32>() / at.len() as f32)
    });
    println!(
        "  where the map has them goes along with these at {:.2} and {:.2}, around {:.2}, {:.2}",
        x.0, y.0, x.1, y.1
    );
    Ok(())
}

/// How far what is heard at a place goes along with where it is.
fn places(store: &Store, voice: &Voice, mappings: &[Mapping]) -> anyhow::Result<()> {
    let landmarks: Vec<Landmark> = MOODS
        .iter()
        .map(|mood| Landmark {
            mappings: mood.mappings.to_vec(),
            params: mood.params(),
        })
        .collect();
    let along = [0.08, 0.36, 0.64, 0.92];
    let at: Vec<[f64; 2]> = along.iter().flat_map(|x| along.map(|y| [*x, y])).collect();
    let all = at.iter().map(|at| {
        let knobs = sound(*at, mappings, &landmarks).into_iter();
        let knobs: Vec<String> = knobs
            .map(|(knob, value)| format!("&{knob}={value}"))
            .collect();
        named(mappings) + &knobs.concat()
    });
    let heard = hear(store, voice, all.collect())?;
    let [x, y] = [0, 1].map(|k| {
        let was: Vec<f32> = heard.iter().map(|h| h.was[k]).collect();
        agree(&at.iter().map(|at| at[k] as f32).collect::<Vec<_>>(), &was)
    });
    println!(
        "  {:<22} right is brighter {x:.2}, up is livelier {y:.2}",
        heard[0].settings.split('&').next().unwrap_or_default()
    );
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let store = Store::open(std::env::var("DATA_DIR").unwrap_or_else(|_| "data".into()))?;
    let voice = voice::calibrate(&store, None)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .voice;
    println!("The map as it is, sixteen places each:");
    for mappings in [&[Field][..], &[Tonnetz], &[Notes], &[Tonnetz, Notes]] {
        places(&store, &voice, mappings)?;
    }
    carries(&store, &voice, "A texture", &[&[Field], &[Tonnetz]])?;
    carries(&store, &voice, "Bells", &[&[Notes]])?;
    Ok(())
}
