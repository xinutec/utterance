# Hearing

`utterance-hearing` answers two questions about a pair of sounds: **would a
listener notice**, and **what would they notice**. Every open question in this
project ends in "listen to it", and nobody is at hand to listen each time a
constant moves. So the listening is modelled, and the models are held to
published figures and to people.

```sh
cargo run --release --bin hear -- before.wav after.wav
cargo run --release --bin hear -- --take speech 'mapping=field' 'mapping=field&air=1'
cargo run --release --bin hear -- --knobs      # what each knob does, by ear
cargo run --release --bin hear -- --chords inconData/data-raw/bowl18/data
cargo run --release --bin map                  # how far the map goes along with the ear
```

## What it says

- **A verdict**: *same*, *slight* or *clear*.
- **The share of listeners who would notice**, and how much of the time there is
  something to notice.
- **What changed, by name** — louder, brighter, more bass or treble, fuller,
  rougher, more wavering, breathier, busier, more harmonious or discordant, higher,
  tuned differently, different notes — each in **steps**: 1 is the smallest change a
  listener notices.

It is given audio and nothing else. It does not know what the render was meant to
be, so it can also find the synthesiser wrong.

## Where it is used

- The studio says what changed, in these words, whenever something has
  (`/api/recordings/{id}/difference`).
- The map of how the settings sound is drawn by it, and `tests/map.rs` holds that right
  is brighter and up is livelier.
- `tests/sound.rs` holds the claims about sound that would otherwise need somebody to
  listen: both ends of every knob can be heard, a knob does what its label says, and
  the voice's own tuning can be told from a piano's.

## How it hears

| Part | Model |
| --- | --- |
| Would anyone notice | The ear and detection model of ITU-R BS.1387 (PEAQ), as Kabal's report sets it out. Two additions, in `detect.rs`: noise is not compared instant by instant, and small differences add up over time. |
| Loudness, brightness | ISO 532-1 (Zwicker) and DIN 45692. |
| Roughness | Daniel and Weber 1997, changed for music: beating counts when it keeps its speed, not when it pulses together across the ear, which made a chord rougher for being in tune. |
| Wobble | Fluctuation strength, strongest at four swells a second (Zwicker and Fastl). |
| Breath, notes, pitch, tuning | Partials picked out by their shape in the spectrum and compared, a harmonic of a note that stayed counting as its colour; noise read off the gaps between them. |
| Harmony | The points people give a chord, 1 to 4, from its partials: how plainly they point to one root (Harrison and Pearce 2018), and how much those close together disturb each other (Hutchinson and Knopoff 1978). |

The size of a step is published for loudness, brightness, roughness, breath and a faint
wobble. For harmony it is what the model misses by; for bass, treble, fullness, motion,
notes and a strong wobble it is an estimate, and `quality.rs` says so.

## What it was checked against

**People.** [ODAQ](https://doi.org/10.5281/zenodo.10405774) is 240 pairs of
recordings, one original and one altered or secretly identical, each scored by 26
expert listeners. `hear --listeners` repeats the comparison:

| The tool says | Listeners who heard a difference | Their score, of 100 |
| --- | --- | --- |
| same | 7 % | 98 |
| slight | 82 % | 71 |
| clear | 98 % | 39 |

The share it says would notice is off by about 5 points from the share who did.
Scored the way the dataset's authors score such tools, it comes out at 0.87, with
the best published ones between 0.87 and 0.89.

**People rating chords.** Bowling, Purves and Gill (2018) had 30 people rate all 298
chords of two, three and four notes within an octave. `hear --chords` plays them to the
model, given [the ratings](https://github.com/pmcharrison/inconData). Correlation with
the ratings, among chords of as many notes:

| | From the sound, here | From the notes, published |
| --- | --- | --- |
| One root | 0.70 | 0.72 |
| Close partials | −0.77 | −0.77 |
| Both: harmony | 0.79 | |

Roughness says nothing about chords (−0.10): it is about beating fast enough to buzz,
wherever it comes from.

It is what decided how one take plays over another (`architecture.md`). Points of
harmony, over four pairs of real takes, as chords and as Flow:

| | Chords over chords | Chords over Flow |
| --- | --- | --- |
| The first alone | 3.08 | 3.44 |
| Another over it, in the same scale | 2.59 | 2.91 |
| The same, half a semitone off | 2.56 | 3.24 |
| Another, taking its notes from the first | 3.05 | 3.44 |
| The same, five seconds late | 2.69 | 3.33 |

**Definitions.** One sone, one acum, one asper and one vacil are each defined by a
sound, and `tests/anchors.rs` plays them. Loudness and brightness agree with an
independent implementation (MoSQITo) within 3 % on seventeen sounds.

**Things nobody can hear.** Turning a sound upside down, delaying it by a sample
or shifting every partial's phase changes every sample and must change nothing
here (`tests/detect.rs`).

## The map of sounds

Its two sides were found by playing chance settings on real takes and comparing what was
heard, in steps and leaving loudness out. How lively it is, which is wobble and motion,
makes up more than half of all the difference between two settings. How bright it is,
which is brightness and fullness, makes up another tenth to a fifth. Together they hold
three quarters of it or more, for Flow, Chords and Bells alike.

One take says little about a setting, and that is not because it is that take. What was
heard in eight seconds of it agrees with another passage of the same take no better than
with another take, but for brightness:

| Correlation over settings | Another passage | Another take |
| --- | --- | --- |
| Brightness | 0.79 | 0.57 |
| Fullness | 0.79 | 0.73 |
| Wobble | 0.49 | 0.60 |
| Motion | 0.59 | 0.67 |

So how far each knob carries a sound is measured over eight takes together, with 418
settings of the textures and 262 of the bells, and stands in the table of knobs to the
nearest half step. `map` measures it again and says how far each number may be off. It
also says how far the map goes along with the ear, at sixteen places spread over it:

| Correlation | Right is brighter | Up is livelier |
| --- | --- | --- |
| Flow | 0.99 | 0.98 |
| Chords | 0.99 | 0.97 |
| Bells | 0.98 | 0.96 |
| Chords and bells | 0.99 | 0.97 |

That is for the takes together. By itself a take can differ: the one that went along
least with the others in how much it wobbles did so at 0.26.

## Where not to believe it

- **It does not say what is better.** It says what is different. Even harmony is how
  pleasant people find a chord by itself, not whether a piece is better for it.
- **It does not know what is familiar.** People like a major chord more than its sound
  explains.
- **A chord that beats by itself hides small changes.** Its beating gets the allowance
  meant for noise, so a note right beside another can pass as *same*.
- **A dozen voices read as breathy.** They leave no gaps between their partials to
  read the noise from.
- **Both sounds must share a timeline.** It compares each moment with the same
  moment.
- **It hears one playback level**, loud. A difference that only shows in the quiet
  parts of a quiet room is still reported.
