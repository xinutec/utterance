//! What a listener would hear between two sounds — for whoever is changing the
//! mapping or the synthesiser with nobody at hand to listen.
//!
//! ```text
//! cargo run --release --bin hear -- a.wav b.wav
//! cargo run --release --bin hear -- --take speech 'mapping=field' 'mapping=field&air=1'
//! cargo run --release --bin hear -- --knobs              # what every knob does, by ear
//! cargo run --release --bin hear -- --listeners ODAQ/ODAQ_listening_test
//! cargo run --release --bin hear -- --chords inconData/data-raw/bowl18/data
//! ```
//!
//! The last two check the tool itself against people, and are to be run after any
//! change to `utterance-hearing` (`docs/hearing.md`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, bail};
use clap::Parser;
use utterance::store::Store;
use utterance::voice;
use utterance_analysis::voiceprint::Voiceprint;
use utterance_hearing::audio::Audio;
use utterance_hearing::compare::{Difference, Heard, Verdict, compare, listen};
use utterance_hearing::harmony;
use utterance_mapping::mapping::Mapping;
use utterance_mapping::params::{KNOBS, KnobName, KnobQuery, Params};
use utterance_mapping::voice::Voice;
use utterance_realisation::perform::RENDER_RATE;
use utterance_realisation::render;

/// The take used when none is named: sung, and long enough to say something.
const TAKE: &str = "0356e27885ef254c";

#[derive(Parser)]
struct Cli {
    /// Two WAV files; or, with --take, two settings as they appear in a render URL.
    #[arg(num_args = 0..=2)]
    sounds: Vec<String>,
    /// A take's label or id, to render both settings from.
    #[arg(long)]
    take: Option<String>,
    /// Turn every knob from end to end and say what changes.
    #[arg(long)]
    knobs: bool,
    /// Score the tool against the listeners of ODAQ, given its listening test.
    #[arg(long)]
    listeners: Option<PathBuf>,
    /// Score its sense of harmony against people who rated chords, given the tables of
    /// Bowling, Purves and Gill (2018).
    #[arg(long)]
    chords: Option<PathBuf>,
}

fn read(path: &Path) -> anyhow::Result<Audio> {
    let bytes = std::fs::read(path).with_context(|| path.display().to_string())?;
    let wav = utterance_analysis::wav::decode(&bytes)?;
    let count = usize::from(wav.channels);
    Ok(Audio {
        rate: wav.sample_rate,
        channels: (0..count)
            .map(|c| wav.samples.iter().skip(c).step_by(count).copied().collect())
            .collect(),
    })
}

/// A take, and the voice it is played in.
struct Player {
    voice: Voice,
    voiceprint: Voiceprint,
}

impl Player {
    fn open(take: &str) -> anyhow::Result<Self> {
        let store = Store::open(std::env::var("DATA_DIR").unwrap_or_else(|_| "data".into()))?;
        let meta = store
            .list()?
            .into_iter()
            .find(|m| m.id == take || m.label == take)
            .with_context(|| format!("no take called {take}"))?;
        let voiceprint = store.voiceprint(&meta.id)?;
        println!("{} ({:.0} s)\n", meta.label, meta.duration_s);
        let voice = voice::calibrate(&store, None)
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .voice;
        Ok(Self { voice, voiceprint })
    }

    fn play(&self, mapping: Mapping, params: Params) -> anyhow::Result<Heard> {
        if let Some(why) = mapping.refusal(&self.voice) {
            bail!(why);
        }
        let sound = render(&mapping.score(&self.voiceprint, &self.voice, params));
        Ok(listen(&Audio {
            rate: RENDER_RATE,
            channels: vec![sound.left, sound.right],
        }))
    }

    fn setting(&self, query: &str) -> anyhow::Result<Heard> {
        let uri: axum::http::Uri = format!("/?{query}").parse()?;
        let knobs: axum::extract::Query<KnobQuery> = axum::extract::Query::try_from_uri(&uri)?;
        let named = query
            .split('&')
            .find_map(|p| p.strip_prefix("mapping="))
            .unwrap_or("field");
        let mapping =
            Mapping::from_name(named).with_context(|| format!("no mapping called {named}"))?;
        self.play(mapping, knobs.params())
    }
}

fn report(d: &Difference) {
    println!("{}", d.sentence());
    println!(
        "{:.0}% of listeners would notice; audible {:.0}% of the time.\n",
        d.noticed * 100.0,
        d.audible * 100.0
    );
    println!("{:<12} {:>8} {:>18} {:>8}  at", "", "steps", "", "most");
    for c in &d.changes {
        println!(
            "{:<12} {:>+8.1} {:>+9.2} {:<16} {:>+6.1}  {}:{:02}{}",
            format!("{:?}", c.quality).to_lowercase(),
            c.steps,
            c.amount,
            c.quality.unit(),
            c.most,
            c.at_s as u32 / 60,
            c.at_s as u32 % 60,
            if c.heard() { "" } else { "   not heard" }
        );
    }
}

/// Every knob, from its default to each end, on each mapping it reaches.
fn knobs(player: &Player) -> anyhow::Result<()> {
    for mapping in Mapping::ALL {
        println!("{}", mapping.label());
        let usual = player.play(mapping, Params::default())?;
        for knob in KNOBS.iter().filter(|k| k.reaches(mapping)) {
            // Two paces are never at one moment of the piece together.
            if knob.name == KnobName::PACE {
                continue;
            }
            for end in [knob.min, knob.max] {
                if (end - knob.default).abs() < f32::EPSILON {
                    continue;
                }
                let there = player.play(mapping, Params::default().with(knob.name, end))?;
                let d = compare(&usual, &there);
                let sizes: Vec<String> = d
                    .changes
                    .iter()
                    .filter(|c| c.heard())
                    .map(|c| {
                        let size = if c.steps.abs() >= 1.0 {
                            c.steps
                        } else {
                            c.most
                        };
                        format!("{:?} {size:+.0}", c.quality).to_lowercase()
                    })
                    .collect();
                let verdict = match d.verdict {
                    Verdict::Same => "same  ",
                    Verdict::Slight => "slight",
                    Verdict::Clear => "clear ",
                };
                println!(
                    "  {:<13} {:>6} -> {:<6} {verdict} {:>3.0}%  {}",
                    knob.name.name(),
                    knob.default,
                    end,
                    d.audible * 100.0,
                    sizes.join(", ")
                );
            }
        }
        println!();
    }
    Ok(())
}

/// One recording as ODAQ's listeners judged it and as this tool does.
struct Judged {
    /// Mean score, 0..100, where the untouched recording gets close to 100.
    score: f32,
    /// Share of listeners who scored it below the untouched one hidden among the
    /// rest: they heard something.
    told: f32,
    noticed: f32,
    verdict: Verdict,
}

/// How far this tool agrees with 26 people who listened to 240 pairs.
fn listeners(root: &Path) -> anyhow::Result<()> {
    // score,method,condition,process,item,subject
    let table = std::fs::read_to_string(root.join("ODAQ_results.csv"))?;
    let mut scores: BTreeMap<(&str, &str), BTreeMap<&str, f32>> = BTreeMap::new();
    for line in table.lines().skip(1) {
        let mut fields = line.splitn(6, ',');
        let (Some(score), _, _, Some(process), Some(item), Some(who)) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            bail!("not a row of ODAQ: {line}");
        };
        scores
            .entry((item, process))
            .or_default()
            .insert(who, score.parse()?);
    }

    let pairs: Vec<_> = scores.keys().copied().collect();
    let (next, judged) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get() / 2) {
            scope.spawn(|| {
                while let Some(&(item, process)) = pairs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let heard = |name: &str| {
                        read(&root.join(item).join(format!("{name}.wav"))).map(|a| listen(&a))
                    };
                    let (Ok(before), Ok(after)) = (heard("reference"), heard(process)) else {
                        eprintln!("{item}/{process} cannot be read");
                        continue;
                    };
                    let d = compare(&before, &after);
                    let (theirs, untouched) =
                        (&scores[&(item, process)], &scores[&(item, "reference")]);
                    let count = theirs.len() as f32;
                    let row = Judged {
                        score: theirs.values().sum::<f32>() / count,
                        told: theirs
                            .iter()
                            .filter(|(who, s)| *s < &untouched[*who])
                            .count() as f32
                            / count,
                        noticed: d.noticed,
                        verdict: d.verdict,
                    };
                    judged
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push(row);
                }
            });
        }
    });
    let judged = judged
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    let off = judged
        .iter()
        .map(|j| (j.noticed - j.told).abs())
        .sum::<f32>()
        / judged.len() as f32;
    println!(
        "{} pairs. Share who would notice, against who did: off by {:.1} points on average.\n",
        judged.len(),
        off * 100.0
    );
    println!(
        "{:<8} {:>6} {:>18} {:>12}",
        "verdict", "pairs", "listeners heard it", "their score"
    );
    for verdict in [Verdict::Same, Verdict::Slight, Verdict::Clear] {
        let these: Vec<&Judged> = judged.iter().filter(|j| j.verdict == verdict).collect();
        let mean = |f: fn(&Judged) -> f32| {
            these.iter().map(|j| f(j)).sum::<f32>() / these.len().max(1) as f32
        };
        println!(
            "{:<8} {:>6} {:>17.0}% {:>12.0}",
            format!("{verdict:?}").to_lowercase(),
            these.len(),
            mean(|j| j.told) * 100.0,
            mean(|j| j.score)
        );
    }
    Ok(())
}

/// A chord as people rated it and as this tool hears it.
struct Chord {
    notes: usize,
    rating: f32,
    root: f32,
    clash: f32,
    harmony: f32,
    roughness: f32,
}

impl Chord {
    /// Played as something like the piano they heard.
    fn play(rating: f32, notes: &[f32]) -> Self {
        let harmonics = |hz: &f32| (1..=10).map(|k| (k as f32 * hz, 0.05 / k as f32)).collect();
        let partials: Vec<(f32, f32)> = notes.iter().flat_map::<Vec<_>, _>(harmonics).collect();
        let at = |t: f32| -> f32 {
            let waves = partials.iter();
            waves
                .map(|(hz, a)| a * (std::f32::consts::TAU * (hz * t).fract()).sin())
                .sum()
        };
        let rate = 44_100;
        let heard = listen(&Audio {
            rate,
            channels: vec![(0..rate).map(|i| at(i as f32 / rate as f32)).collect()],
        });
        let middle = &heard.notes[heard.notes.len() / 2];
        Self {
            notes: notes.len(),
            rating,
            root: harmony::root(middle).unwrap_or_default(),
            clash: harmony::clash(middle),
            harmony: heard.moments[0].harmony.unwrap_or_default(),
            roughness: heard.moments[0].roughness,
        }
    }
}

/// The ratings, each with the frequencies its chord was played at.
fn rated(root: &Path) -> anyhow::Result<Vec<(f32, Vec<f32>)>> {
    let mut rows = Vec::new();
    for table in ["dyads.csv", "triads.csv", "tetrads.csv"] {
        let text = std::fs::read_to_string(root.join(table)).context(table)?;
        let mut lines = text.trim_start_matches('\u{feff}').lines();
        let names: Vec<&str> = lines.next().context(table)?.split(',').collect();
        for line in lines {
            let row: Vec<&str> = line.split(',').collect();
            let of = |wanted: fn(&str) -> bool| -> Result<Vec<f32>, _> {
                let cells = names.iter().zip(&row).filter(|(name, _)| wanted(name));
                cells.map(|(_, value)| value.trim().parse()).collect()
            };
            let rating = *of(|name| name == "rating_mean")?.first().context(table)?;
            rows.push((rating, of(|name| name.starts_with("f_"))?));
        }
    }
    Ok(rows)
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// How far its sense of harmony goes along with 30 people who rated every chord of two,
/// three and four notes within an octave.
fn chords(root: &Path) -> anyhow::Result<()> {
    let rows = rated(root)?;
    let share = rows
        .len()
        .div_ceil(std::thread::available_parallelism()?.get());
    let play = |rows: &[(f32, Vec<f32>)]| -> Vec<Chord> {
        rows.iter()
            .map(|(rating, notes)| Chord::play(*rating, notes))
            .collect()
    };
    let chords: Vec<Chord> = std::thread::scope(|scope| {
        let parts: Vec<_> = rows
            .chunks(share)
            .map(|part| scope.spawn(move || play(part)))
            .collect();
        parts
            .into_iter()
            .filter_map(|part| part.join().ok())
            .flatten()
            .collect()
    });

    // Against the mean of the chords with as many notes: those were rated in a session
    // of their own.
    let apart = |value: fn(&Chord) -> f32| -> Vec<f32> {
        let mean = |notes: usize| {
            let alike: Vec<f32> = chords
                .iter()
                .filter(|c| c.notes == notes)
                .map(value)
                .collect();
            alike.iter().sum::<f32>() / alike.len() as f32
        };
        let means = [2, 3, 4].map(mean);
        chords
            .iter()
            .map(|c| value(c) - means[c.notes - 2])
            .collect()
    };
    println!(
        "{} chords, rated 1 to 4. How far each goes along with the ratings:",
        chords.len()
    );
    let rating = apart(|c| c.rating);
    for (name, value) in [
        ("one root", apart(|c| c.root)),
        ("clash", apart(|c| c.clash)),
        ("harmony", apart(|c| c.harmony)),
        ("roughness", apart(|c| c.roughness)),
    ] {
        let both = (dot(&value, &value) * dot(&rating, &rating)).sqrt();
        println!("  {name:<10} {:+.2}", dot(&value, &rating) / both);
    }

    let count = chords.len() as f32;
    let off = chords
        .iter()
        .map(|c| (c.harmony - c.rating).powi(2))
        .sum::<f32>()
        / count;
    println!("Harmony is {:.2} points off for one chord.", off.sqrt());

    // The best line through the first two, for `harmony.rs`.
    let mean = |value: fn(&Chord) -> f32| chords.iter().map(value).sum::<f32>() / count;
    let around = |value: fn(&Chord) -> f32| -> Vec<f32> {
        chords.iter().map(|c| value(c) - mean(value)).collect()
    };
    let [r, c, y] = [
        around(|c| c.root),
        around(|c| c.clash),
        around(|c| c.rating),
    ];
    let det = dot(&r, &r) * dot(&c, &c) - dot(&r, &c).powi(2);
    let per_bit = (dot(&r, &y) * dot(&c, &c) - dot(&c, &y) * dot(&r, &c)) / det;
    let per_clash = (dot(&c, &y) * dot(&r, &r) - dot(&r, &y) * dot(&r, &c)) / det;
    let points = mean(|c| c.rating) - per_bit * mean(|c| c.root) - per_clash * mean(|c| c.clash);
    println!("Best line: {points:.2} {per_bit:+.2} a bit {per_clash:+.2} a clash.");
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    if let Some(root) = &cli.listeners {
        return listeners(root);
    }
    if let Some(root) = &cli.chords {
        return chords(root);
    }
    if cli.knobs {
        return knobs(&Player::open(cli.take.as_deref().unwrap_or(TAKE))?);
    }
    let [a, b] = cli.sounds.as_slice() else {
        bail!("two sounds to compare, please");
    };
    let (a, b) = match &cli.take {
        Some(take) => {
            let player = Player::open(take)?;
            (player.setting(a)?, player.setting(b)?)
        }
        None => (listen(&read(Path::new(a))?), listen(&read(Path::new(b))?)),
    };
    report(&compare(&a, &b));
    Ok(())
}
