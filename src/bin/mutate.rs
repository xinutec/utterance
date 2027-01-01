//! Would the tests notice? Break the code on purpose and find out.
//!
//!     nix develop --command cargo run --bin mutate
//!     nix develop --command cargo run --bin mutate -- separation   # one subject
//!
//! Coverage says which lines a test executed, not whether it would notice them
//! being wrong. Each mutant here is a line of shipped logic changed the way a
//! careless edit might, run against the tests, and put back. Not in the gate
//! and not thresholded: it takes tens of minutes, and the output is a name to
//! look at, not a number.
//!
//! **Each mutant is judged by its own crate's tests**, which is faster and the
//! sharper claim: a pure core's own suite should notice when it is wrong. A
//! survivor is worth re-running with `--workspace` before concluding nothing
//! sees it.
//!
//! **Three traps.**
//!
//! 1. *A pattern that does not apply looks like evidence.* So a pattern must
//!    match exactly once, or the entry is reported broken and nothing runs.
//! 2. *`cargo fmt` rewraps a line and a pattern stops matching* — caught by 1.
//! 3. *A mutant that does not compile looks like a killed one.* The compiler's
//!    verdict is read out and reported separately.
//!
//! Equivalent mutants are declared as [`Expect::Survives`] with the argument
//! why; a declared survivor that gets killed is as much a finding.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use clap::Parser;

/// What the suite is supposed to do with a mutant.
enum Expect {
    /// Something must fail. The normal case.
    Killed,
    /// Nothing can fail, because the change cannot alter behaviour. The string
    /// argues why from the code — "no test covers it" is a finding instead.
    Survives(&'static str),
}

struct Mutant {
    /// Repository-relative.
    file: &'static str,
    /// Must occur exactly once in `file`.
    from: &'static str,
    to: &'static str,
    /// The claim that stops being true. Also the filter key.
    claim: &'static str,
    expect: Expect,
}

/// Each entry names a claim some test should be making, spread across the pure
/// crates, whose suites are written differently.
const MUTANTS: &[Mutant] = &[
    // ---- utterance-mapping ----
    Mutant {
        file: "utterance-mapping/src/voicing.rs",
        from: "floor = cents + MIN_SEPARATION_CENTS;",
        to: "floor = cents;",
        claim: "separation: two voices never land within a quarter-tone",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/voicing.rs",
        from: "cost += (cents - aim).abs() + DOUBLING_CENTS * f32::from(sung[note]);",
        to: "cost += (cents - aim).abs();",
        claim: "doubling: a voice goes to a note no other has before it doubles one",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/voicing.rs",
        from: "if away <= 0.5 + 0.5 * hold.clamp(0.0, 1.0) {",
        to: "if away <= 0.5 {",
        claim: "patience: a mouth that hovers between two notes keeps the one it has",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/field.rs",
        from: "let mine = below.map_or(mine, |b| mine.max(b + 1));",
        to: "",
        claim: "unison: no two voices of the flow sound one note",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/lattice.rs",
        from: "if c >= 1200.0 { 0.0 } else { c }",
        to: "if c > 1200.0 { 0.0 } else { c }",
        claim: "wrap: a pitch class of exactly an octave is zero, not an octave",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/lattice.rs",
        from: "axes.min(third(&p, &q)),",
        to: "axes,",
        claim: "triangle: the third side of a chord is a clear interval too",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/tuning.rs",
        from: "wrapped.min(1200.0 - wrapped)",
        to: "wrapped.max(1200.0 - wrapped)",
        claim: "inversion: an interval is measured the short way round",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/notes.rs",
        from: "((1.0 - heard.open[vowel]) * octaves)",
        to: "(heard.open[vowel] * octaves)",
        claim: "register: an open vowel rings low",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/params.rs",
        from: "value.round().max(0.0) as usize",
        to: "value.max(0.0) as usize",
        claim: "knobs: a count knob rounds rather than truncating",
        expect: Expect::Killed,
    },
    // ---- utterance-realisation ----
    Mutant {
        file: "utterance-realisation/src/perform.rs",
        from: "std::mem::replace(channel, rest)",
        to: "std::mem::replace(channel, vec![0.0; rest.len()])",
        claim: "stretches: what outlasts one goes on in the next",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-realisation/src/perform.rs",
        from: "(seconds.max(0.0) * RATE).ceil() as usize",
        to: "(seconds.max(0.0) * RATE) as usize",
        claim: "length: the piece is long enough for its last partial sample",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-realisation/src/perform.rs",
        from: "*phase += turns(low + (high - low) * along);\n            *phase -= phase.floor();",
        to: "*phase += turns(low + (high - low) * along);",
        claim: "pitch: a voice goes round its wave again and again",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-realisation/src/perform.rs",
        from: ".position(|h| *h as f32 * hz < HIGHEST_HZ)",
        to: ".position(|h| *h as f32 * hz < f32::MAX)",
        claim: "aliasing: a harmonic too high to render is dropped",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-realisation/src/perform.rs",
        from: "for pass in 0..2 {",
        to: "for pass in 0..1 {",
        claim: "band: noise goes through its band twice, or a rumble is left under every s",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-realisation/src/arrange.rs",
        from: ".filter(|e| toned && e.hz > 0.0 && e.duration_s > 0.0)",
        to: ".filter(|e| toned && e.duration_s > 0.0)",
        claim: "silence: a note at zero Hz makes no sound",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-realisation/src/arrange.rs",
        from: "at(gain, i).max(0.0) * (1.0 - share[i] * share[i]).sqrt()",
        to: "at(gain, i).max(0.0)",
        claim: "breath: what becomes breath is taken from the tone",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-realisation/src/loudness.rs",
        from: "ear(i as f32 * room::BIN_HZ) * (back * wet + dry).norm_sqr()",
        to: "ear(i as f32 * room::BIN_HZ) * (dry * dry + wet * wet * 0.0 * back.re)",
        claim: "loudness: what the room gives back counts too",
        expect: Expect::Killed,
    },
    // ---- utterance-mapping: parts ----
    Mutant {
        file: "utterance-mapping/src/over.rs",
        from: "if (wanted - here).abs() > 0.5 + HOLD {",
        to: "if (wanted - here).abs() > 0.5 {",
        claim: "parts: a voice between two notes does not tremble",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/over.rs",
        from: "let chord = ground.at(from_s + i as f32 * field.hop_s);",
        to: "let chord = ground.at(i as f32 * field.hop_s);",
        claim: "parts: a part hears the chord that sounds where it joins in",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/course.rs",
        from: "STRIDE as f32 * hop_s / params.pace;",
        to: "STRIDE as f32 * hop_s / params.pace.powf(0.0);",
        claim: "path: a moment comes sooner where it is quick",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/mapping.rs",
        from: ".map(|i| course.frame(i as f32 * step_s, hop_s))",
        to: ".map(|i| i as f32)",
        claim: "path: the texture goes by as the clock does",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/field.rs",
        from: "*one = Held::at(others.position(ladder.note(one.here())));",
        to: "*one = Held::at(one.here() as f32);",
        claim: "path: a voice stays where it is when there are other notes",
        expect: Expect::Killed,
    },
    Mutant {
        file: "src/piece.rs",
        from: "(round as f32 + through) / count as f32",
        to: "through + (round * count * 0) as f32",
        claim: "path: it is for the whole piece and not for every round",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/course.rs",
        from: "strides.iter_mut().zip(smooth(&values, SLID))",
        to: "strides.iter_mut().zip(smooth(&values, 1))",
        claim: "path: a setting that jumps is heard to slide",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/course.rs",
        from: "let near = SLID / 2 + EARLY;",
        to: "let near = SLID / 2;",
        claim: "path: a voice is on its note when it is first heard",
        expect: Expect::Killed,
    },
    Mutant {
        file: "src/piece.rs",
        from: "let share = self.path.gone(when) / self.path.length().max(f64::MIN_POSITIVE);",
        to: "let share = when * 0.0;",
        claim: "path: it is as loud, and in the same room, as where it is",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-realisation/src/perform.rs",
        from: "part.gain * at_share(curve, share(i))",
        to: "part.gain * at_share(curve, share(i) * 0.0)",
        claim: "levels: they change on the way",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/beat.rs",
        from: "- ACCENT * weight * Self::strong(place)",
        to: "- 0.0 * ACCENT * weight * Self::strong(place)",
        claim: "beat: what is loud comes where it is strong",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/beat.rs",
        from: "return Some((place, here, None));",
        to: "return Some((place, here + bending(at_s, seconds), None));",
        claim: "beat: what is silent before the first syllable may be as long as it likes",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/beat.rs",
        from: "bar_s * count.max((last_s / bar_s).floor() + 1.0)",
        to: "lasts_s.max(last_s + self.place_s)",
        claim: "beat: a round is whole bars",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/mapping.rs",
        from: "at_s + strict * (beat.nearest_to(at_s).clamp(0.0, latest) - at_s)",
        to: "at_s + 0.0 * strict * latest",
        claim: "beat: a bell rings exactly on it",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/mapping.rs",
        from: "*gain *= 1.0 + strict * (pulse - 1.0);",
        to: "*gain *= 1.0 + 0.0 * strict * pulse;",
        claim: "beat: a held note pulses with it",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/tonnetz.rs",
        from: "if i > 0 && count(i) != count(i - 1) {",
        to: "if i > 0 {",
        claim: "beat: chords wait for it",
        expect: Expect::Killed,
    },
    Mutant {
        file: "src/piece.rs",
        from: "self.beat.map(|beat| beat.from(since_s))",
        to: "self.beat.map(|beat| beat.from(0.0 * since_s))",
        claim: "beat: every part keeps the same",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/rounds.rs",
        from: ">= voice_s - late_s;",
        to: ">= voice_s;",
        claim: "rounds: a hand that stops a little late has not sung two rounds",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/rounds.rs",
        from: ">= voice_s - late_s;",
        to: ">= own_s.max(voice_s) - late_s;",
        claim: "rounds: nobody waits for what comes after a voice",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-analysis/src/voiceprint.rs",
        from: "ends.zip(loud.iter().rposition(pitched))",
        to: "ends.zip(loud.iter().position(pitched))",
        claim: "trim: a voice goes on to its last pitch",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-analysis/src/voiceprint.rs",
        from: "const SOFT_DB: f32 = 20.0;",
        to: "const SOFT_DB: f32 = 200.0;",
        claim: "trim: the music out of a loudspeaker is not the voice",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-analysis/src/voiceprint.rs",
        from: "const PAUSE_S: f32 = 0.5;",
        to: "const PAUSE_S: f32 = 0.0;",
        claim: "trim: what runs into a voice is a part of it",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-analysis/src/voiceprint.rs",
        from: ".map(|onset| Frame(onset.0 - from))",
        to: ".map(|onset| Frame(onset.0))",
        claim: "trim: what begins in a stretch begins where it did",
        expect: Expect::Killed,
    },
    Mutant {
        file: "src/piece.rs",
        from: "(start + (end - start) * share) / long_s",
        to: "share + 0.0 * (start + end) / long_s",
        claim: "trim: the voice under the music is of that stretch",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-realisation/src/piece.rs",
        from: ".map(|level| level / all.max(f32::MIN_POSITIVE))",
        to: ".map(|level| level / 1.0f32.max(0.0 * all))",
        claim: "balance: several parts are no louder than one",
        expect: Expect::Killed,
    },
    // ---- utterance-mapping: the map ----
    Mutant {
        file: "utterance-mapping/src/map.rs",
        from: "let near = away.powi(-NEARNESS);",
        to: "let near = away.powi(NEARNESS);",
        claim: "map: a mood sounds like itself at its own place",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/map.rs",
        from: ".zip(self.carry(blend, at))",
        to: ".zip(blend)",
        claim: "map: a place between moods has the sound that lies there",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/map.rs",
        from: "for _ in 0..ROUNDS {",
        to: "for _ in 0..1 {",
        claim: "map: a knob at its end leaves the rest to the others",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-mapping/src/map.rs",
        from: "is_bells(&landmark.mappings) == chart.bells",
        to: "!is_bells(&landmark.mappings) || chart.bells",
        claim: "map: a texture has no say in how bells sound",
        expect: Expect::Killed,
    },
    // ---- utterance-hearing ----
    Mutant {
        file: "utterance-hearing/src/harmony.rs",
        from: "root(partials)? + PER_CLASH * clash(partials)",
        to: "root(partials)? + 0.0 * PER_CLASH * clash(partials)",
        claim: "harmony: notes close together disturb each other",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-hearing/src/harmony.rs",
        from: "turned.iter().zip(&sounding).map(|(t, s)| t * s).sum()",
        to: "turned.iter().zip(&sounding).map(|(_, s)| s).sum()",
        claim: "harmony: notes that share a root go together",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-hearing/src/beating.rs",
        from: "((alike - NOISE_KEEPS) / (BEATS_KEEP - NOISE_KEEPS)).clamp(0.0, 1.0)",
        to: "((alike - NOISE_KEEPS) / (BEATS_KEEP - NOISE_KEEPS)).clamp(1.0, 1.0)",
        claim: "roughness: noise does not beat",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-hearing/src/tone.rs",
        from: "[(4, 400.0), (2, 1000.0), (1, 5000.0)]",
        to: "[(1, 400.0), (1, 1000.0), (1, 5000.0)]",
        claim: "windows: low notes a semitone apart are two notes",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-hearing/src/tone.rs",
        from: "HARMONICS.contains(&number) && cents(number * of, hz).abs() <= IN_TUNE_CENTS",
        to: "HARMONICS.contains(&number) && cents(number * of, hz).abs() < 0.0",
        claim: "colour: a harmonic of a note that stayed is not another note",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-hearing/src/detect.rs",
        from: "let needed = step_db(la.max(lb)).hypot(SCATTER * scatter[n] / looks.sqrt());",
        to: "let needed = step_db(la.max(lb)).hypot(0.0 * scatter[n] / looks.sqrt());",
        claim: "flicker: two takes of one hiss sound the same",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-hearing/src/detect.rs",
        from: "d.min(x.min(*y) * std::f32::consts::SQRT_2)",
        to: "d.max(x.min(*y) * std::f32::consts::SQRT_2)",
        claim: "steadiness: a flicker only one of two sounds has is a difference",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-hearing/src/detect.rs",
        from: "const SPANS: [usize; 3] = [1, 13, 65];",
        to: "const SPANS: [usize; 3] = [1, 1, 1];",
        claim: "span: a small difference that lasts is heard",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-hearing/src/compare.rs",
        from: "if way < 0.0 { less } else { more }",
        to: "if way < 0.0 { more } else { less }",
        claim: "words: less of a quality is called less of it",
        expect: Expect::Killed,
    },
    // ---- utterance-analysis ----
    Mutant {
        file: "utterance-analysis/src/texture.rs",
        from: "let lowest = ((NOISE_BAND_LOW_HZ / bin_hz).ceil() as usize).min(bins - 1);",
        to: "let lowest = ((NOISE_BAND_LOW_HZ / bin_hz).floor() as usize).min(bins - 1);",
        claim: "bands: the noise band starts at or above its stated low edge",
        expect: Expect::Killed,
    },
    Mutant {
        file: "utterance-analysis/src/texture.rs",
        from: "let octave_mean = octaves.iter().sum::<f32>() / octaves.len().max(1) as f32;",
        to: "let octave_mean = octaves.iter().sum::<f32>() / octaves.len() as f32;",
        claim: "empty: an empty octave list divides by one rather than by zero",
        expect: Expect::Survives(
            "Equivalent, and provably so rather than for want of a test. `octaves` \
             is `(lowest..=highest)`, and both ends are fixed at compile time: \
             ANALYSIS_RATE 16000 over SPECTRAL_WINDOW 512 gives 31.25 Hz bins, so \
             lowest is ceil(300/31.25) = 10 and highest is min(floor(5000/31.25), \
             256) = 160, for every input there is. The list has 151 entries \
             always, and no signal can empty it. The `.max(1)` guards a future \
             edit to NOISE_BAND_LOW_HZ or TILT_HIGH_HZ that inverts the range, \
             which is a source change and not something a test can reach — so it \
             stays, and no test is owed here.",
        ),
    },
    Mutant {
        file: "utterance-analysis/src/speaker.rs",
        from: "if low_hz <= 0.0 || high_hz <= low_hz {",
        to: "if low_hz <= 0.0 {",
        claim: "ordering: an inverted frequency band is refused",
        expect: Expect::Killed,
    },
];

/// Would the tests notice? Break the code on purpose and find out.
#[derive(Parser)]
struct Cli {
    /// Only the mutants whose claim or file contains this.
    filter: Option<String>,
}

fn main() -> std::process::ExitCode {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let filter = Cli::parse().filter;

    // Start clean, so a mutant left by a kill -9 is whatever `git status` shows.
    if !git_is_clean(&root) {
        eprintln!(
            "mutate: the working tree is dirty.\n\
             This edits files in place and puts them back; starting clean is what makes an \
             interrupted run recoverable with `git checkout --`. Commit or stash first."
        );
        return std::process::ExitCode::FAILURE;
    }

    let chosen: Vec<&Mutant> = MUTANTS
        .iter()
        .filter(|m| {
            filter
                .as_ref()
                .is_none_or(|f| m.claim.contains(f.as_str()) || m.file.contains(f.as_str()))
        })
        .collect();
    if chosen.is_empty() {
        eprintln!("mutate: no mutant matches {filter:?}");
        return std::process::ExitCode::FAILURE;
    }

    println!(
        "{} mutants, each judged by its own crate's tests\n",
        chosen.len()
    );
    let mut report = String::new();
    let mut unexpected = 0usize;

    for m in chosen {
        let path = root.join(m.file);
        let original = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));

        // Trap 1, and the way trap 2 announces itself.
        let hits = original.matches(m.from).count();
        if hits != 1 {
            unexpected += 1;
            let _ = writeln!(
                report,
                "  BROKEN   {}\n           the pattern matches {hits} times in {} — a rewrap or a \
                 rewrite moved it, and no test was run",
                m.claim, m.file
            );
            println!("  BROKEN   {}", m.claim);
            continue;
        }

        std::fs::write(&path, original.replacen(m.from, m.to, 1))
            .unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
        let outcome = run_suite(&root, package_of(m.file));
        std::fs::write(&path, &original)
            .unwrap_or_else(|e| panic!("restore {}: {e}", path.display()));

        let (label, unexpected_here) = match (&outcome, &m.expect) {
            (Outcome::Uncompilable, _) => ("BROKEN ", true),
            (Outcome::Failed, Expect::Killed) => ("killed ", false),
            (Outcome::Passed, Expect::Survives(_)) => ("equiv  ", false),
            (Outcome::Passed, Expect::Killed) => ("SURVIVED", true),
            (Outcome::Failed, Expect::Survives(_)) => ("KILLED ", true),
        };
        if unexpected_here {
            unexpected += 1;
            let _ = writeln!(
                report,
                "  {label} {}\n           {}",
                m.claim,
                explain(&outcome, &m.expect)
            );
        }
        println!("  {label} {}", m.claim);
    }

    println!();
    if unexpected == 0 {
        println!("every mutant did what it was supposed to.");
    } else {
        println!("{unexpected} mutant(s) did not:\n{report}");
    }

    // If a restore was skipped, the tree says so and the run must not look clean.
    if !git_is_clean(&root) {
        eprintln!(
            "mutate: the tree is dirty at exit — a mutation was NOT put back. \
             `git status` to see it, `git checkout -- <file>` to undo."
        );
        return std::process::ExitCode::FAILURE;
    }
    if unexpected == 0 {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}

enum Outcome {
    /// Something in the suite failed — the mutant was noticed.
    Failed,
    /// Everything passed — nothing noticed.
    Passed,
    /// It never ran (trap 3): a non-zero exit that looks like a kill and means
    /// nothing was tested.
    Uncompilable,
}

/// The crate that owns a source file: its first path component.
fn package_of(file: &str) -> &str {
    match file.split_once('/') {
        Some((pkg, _)) if pkg != "src" => pkg,
        // `src/...` is the root crate, which is named for the repository.
        _ => "utterance",
    }
}

fn run_suite(root: &Path, package: &str) -> Outcome {
    let out = Command::new("cargo")
        .args(["test", "-p", package, "--quiet"])
        .current_dir(root)
        .output()
        .expect("run cargo test");
    if out.status.success() {
        return Outcome::Passed;
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    if stderr.contains("error[E") || stderr.contains("could not compile") {
        Outcome::Uncompilable
    } else {
        Outcome::Failed
    }
}

fn explain(outcome: &Outcome, expect: &Expect) -> String {
    match (outcome, expect) {
        (Outcome::Uncompilable, _) => {
            "the mutant does not compile, so nothing was tested — rewrite it as a change that \
             builds"
                .to_string()
        }
        (Outcome::Passed, Expect::Killed) => {
            "the crate's own suite passed with this broken. Re-run it with `cargo test \
             --workspace` before concluding: if something further out catches it, the gap is \
             that the pure crate is relying on an integration test three layers away. If \
             nothing does, either a test is missing or the mutant is equivalent — decide \
             which, and if it is equivalent say so in `expect` with the argument."
                .to_string()
        }
        (Outcome::Failed, Expect::Survives(why)) => {
            format!("declared equivalent, and something failed. The argument was: {why}")
        }
        _ => String::new(),
    }
}

fn git_is_clean(root: &Path) -> bool {
    // ⚠ `-C` sets the directory but not `GIT_INDEX_FILE`, which a pre-commit
    // hook exports and which wins — so it is scrubbed, or `git status` answers
    // about the wrong repository before this rewrites files. Chained so the
    // lint sees the scrub; `GIT_EXEC_PATH` survives, since nix's git needs it.
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["status", "--porcelain"])
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_CEILING_DIRECTORIES")
        .env_remove("GIT_PREFIX")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .output()
        .is_ok_and(|o| o.status.success() && o.stdout.is_empty())
}
