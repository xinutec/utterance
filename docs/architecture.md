# Architecture

## The thesis

The voice is the **law-giver**, not the sound source. The recording is never
played back, pitch-shifted or resynthesised into the output. It is analysed into
a set of constraints, and the music is what those constraints generate.

The consequence to hold onto when making decisions: a listener hearing the output
should not hear a voice. They should hear a piece whose *rules* came from a
specific person. The studio can fade over to the recording, so that somebody can
check what the music follows; it plays beside the piece, and is in no piece and no
download.

**The singer controls the law, not the notes.** Sing higher and the tuning system
stretches; it is not that a higher note plays. This is the same commitment stated
from the performer's side, and it carries a design constraint with it.

A voice emits on the order of ten independent continuous streams at once — f0,
loudness, F1, F2, F3, spectral tilt, breathiness, jitter, plus voicing as a
discrete gate. A note has three: pitch, loudness, duration. So an output built
out of notes has nowhere to put six or seven of those streams, and discards them.
That is the whole reason voice-driven synthesisers feel like a gimmick — the
controller is richer than the thing it controls — and avoiding it is a constraint
on the mapping and realisation layers, not a matter of taste. **Whatever the
music is made of has to need as many hands to play as a voice has.**

The property being spent here is one voices have and instruments mostly do not:
pitch and timbre are independent. On an acoustic instrument the spectrum follows
the pitch and the dynamics whether you want it to or not, while a voice can hold
f0 dead still and sweep the vowel across its whole space. Two orthogonal
controllers in one organ, which is what makes formants a separate measurement
rather than another view of pitch.

## The three-way split

The single structural commitment of this repo. These layers live in separate
crates so that a discarded aesthetic idea never drags analysis code with it.

The dependency runs one way only — realisation reads a score,
mapping reads a voiceprint, and neither lower layer may learn that a higher one
exists. `src` is the composition root and the only crate that depends on all
three.

The **score** is the second stable interface, alongside the voiceprint, and it
carries absolute frequencies in hertz: no degrees, no scale, no key. That is the
mirror of the rule keeping analysis from knowing what a scale is. By the time a
score exists every musical decision is already made, which is what lets a
synthesiser be rewritten without touching a mapping.

**What a score carries is the ceiling on how the music can sound.** No
synthesiser craft gets past it — a spectrum the score cannot change produces a
tone that does not move. So it carries a palette of spectra to travel between,
a colour per note, breath, the speaker's own detune, how large a room it sounds in,
a stream of noise events for the consonants, and a `Field`: per-frame parameter
streams for music that is not made of events at all.

Widening this interface is how the output gets richer. Tinkering downstream of it
is not.

```
audio ──▶ [ analysis ] ──▶ voiceprint ──▶ [ mapping ] ──▶ score ──▶ [ realisation ] ──▶ audio
          objective                       aesthetic                  mechanical
          deterministic                   swappable, many            one score, many renderings
          unit-testable                   of them coexisting
```

**analysis** (`utterance-analysis`) answers questions with right answers. Is this
frame voiced? What is f0 here? Where are the syllable onsets? It is testable
against fixtures because it can be wrong in a way you can demonstrate. It holds
no musical opinions whatsoever — it does not know what a scale is.

**mapping** (`utterance-mapping`) answers questions with no right answers. Should
this vowel be a minor chord? It is where the art lives, and where we expect to
write many competing implementations over one stable voiceprint and keep the ones
that sound good. Because the voiceprint is a stable serialised document, a
mapping can be rewritten without re-analysing anything.

What is testable in mapping is narrower than in analysis, and worth stating so
nobody mistakes a passing suite for a musical judgement: the arithmetic can be
checked against results the literature already establishes, and the derivation
can be checked to be reading its input rather than restating its own assumptions
— a stretched spectrum must *not* make the octave consonant. Whether the output
sounds good is not a thing any test here decides.

**Mappings coexist rather than replace each other.** `field` reads every frame
and emits a continuously sounding texture; `tonnetz` does the same with its
harmony quantised to a lattice built from the speaker's own consonances; `notes`
strikes a note at every onset, and wherever the vowel slides to another. They are
alternatives over one voiceprint, to be heard alone or a texture and notes together,
because the only way to judge any of them is against the others.

**One take can play over another.** Then it keeps its own movement and takes its notes
from the other: every note goes to the nearest one of the chord sounding there at that
moment (`over.rs`). Sharing a voice's scale is not enough. Two takes go through it each
their own way, and chords over chords were heard to go together no better than chords
half a semitone apart; with the notes taken from the first, they go together as well as
the first does alone (`tests/sound.rs`). It happens to a finished score, so no mapping
knows of it and every one of them can be played over any other.

Anything a mapping chooses that could reasonably be chosen differently belongs in
`params::Params` and is reachable from the render URL — a constant can only be changed
by editing and rebuilding, and these are meant to be swept by whoever is listening.
`params::KNOBS` describes each one well enough to be offered as a control: its range,
what each end sounds like, which side of the music it changes, and a line saying what it
does. `moods.rs` names places to start among them, and `map.rs` says where every setting
lies among all the others by how it sounds. The server publishes all of it at `GET
/api/controls`, so the page is generated from the crate that obeys it rather than
maintained alongside it.

**The map is flat, and has a sound at every place.** There are more knobs than anybody
can see at once, and most of what they change for a listener is how lively it sounds and
how bright (`hearing.md`). Those are its two sides. Each knob carries the sound so far
along either, which was measured once and is in the table beside its range. So a setting
has a place without anybody listening to it, a mood is on the map by being written down,
and a slider moves the dot. The other way round a place has many settings, and the ones
taken are nearest to the moods round about, so that halfway between two of them sounds
like something in between.

**realisation** (`utterance-realisation`) turns a score into sound. Mechanical, and
additive rather than sampled — forced rather than chosen, because a derived
tuning puts notes wherever the speaker's spectrum says they belong and no sampled
instrument can play 582 cents.

It renders the score's own timbre rather than one of its choosing. A scale
derived from a spectrum is only consonant for tones that *have* that spectrum;
synthesise anything else and the roughness minima stop lining up with the notes,
so the scale keeps its numbers and loses its justification.

It works in two steps. `arrange` turns a score into an **arrangement**: the pitch
and gain of every voice, a band of moving noise, bursts for the consonants, how
much room, how loud. Performing one decides nothing. Everything that shapes the
sound is therefore settled once, in one place, and any player that can follow a
line, filter noise and ring a room plays the same piece. Every piece comes out
equally loud as a listener has it, room included (`loudness.rs`): pieces are compared
by switching between them, and the louder of two always seems the better.

A **piece** is one or several parts that come round (`piece.rs`), and is measured by
the first of them: it lasts so many of its rounds. A part over it returns with it, every
round or every second or third, or in its own time, and then meets it somewhere else
each time (`rounds.rs`). It would then be on other chords, so what it plays is arranged
anew for every round. When each round starts and what it plays is settled here too: a
player only starts them.

There are two players: `perform.rs` plays a piece into a file, and the page plays it live
(`frontend/src/app/audio/performance.ts`). They are held to each other by a few small
pieces, which Rust plays and writes down how loud and how bright each moment came out,
and which the browser then has to match
(`utterance-realisation/tests/performed.rs`, `frontend/e2e/performance.spec.ts`).

Beside the chain, not in it, **hearing** (`utterance-hearing`) says whether two
sounds would sound different and in what way. It depends on none of the other
layers and none depend on it: the judge of a render must not know what the render
was meant to be. See `hearing.md`.

Violating this split — letting a mapping reach back into the audio, or letting
analysis emit notes — is the failure mode that ends the project, because it makes
every aesthetic experiment cost a DSP rewrite.

## The studio

The page of a take is an instrument and not a form. The piece plays while it is
shaped, and a slider is heard as it moves.

- **The browser performs.** Rendering a file and fetching it would put seconds
  between a hand and what it did. The arrangement is a small fraction of the size of
  its audio, and a change crossfades to the new piece at the same moment of the
  music.
- **One finger, or every slider.** Pulling the dot of a part over the map turns whatever
  knobs take the sound there, while it plays; the sliders show which, and are there for
  what the map leaves out. The page works the map out by itself (`sound-map.ts`), sixty
  times a second being too often to ask, and is held to the crate's by places and sounds
  that the crate writes down (`tests/map.json`).
- **A finger can be written down.** Its way over the map, and when it was where, is a
  path, and the part goes that way by itself from then on: that is how a piece gets a
  beginning, a middle and an end. The path is a handful of stops in the settings, and the
  backend makes the piece from it frame by frame (`course.rs`), so the file is the same as
  what was heard. Somebody who goes on drawing makes the piece longer.
- **It can keep a beat.** One slider takes it from the speaker's own time to a steady beat,
  and every part keeps the same one (`beat.rs`).
- **The recording is told along with the music, on the same clock** (`telling.ts`). It is
  played as it is, a stretch at a time, and where time is bent it goes on from the place
  that sounds most like going on. So a voice keeps its pitch, and comes on the beat within
  a fortieth of a second, in every browser. An audio element would be less to write, and
  was a quarter of a second off at times.
- **What is saved is what was heard**, the recording in it as loud as it was. Or it comes in
  parts, for somebody to go on with in a program made for that: what each part plays and the
  recording it is made from, a file each, as long as each other and with the tempo in the
  name. This is a place for finding things, and not for editing them.
- **A take can be trimmed, and stays whole.** Which stretch of it a part plays is a setting
  like any other: it is in the link, can be taken back, and is another for every part. What
  was measured is cut to that stretch before anything is made of it (`Voiceprint::between`),
  so it sounds as if no more had been recorded, and `tests/trim.rs` holds it to that by ear.
  A take that nobody has opened yet begins with its voice: a second of an empty room is a
  second in which *Play* does nothing, and a hole in the loop each time it comes round.
- **Before is one tap from now.** What has been changed is compared with where it was
  picked up, at the same moment and the same loudness, and `utterance-hearing` says
  in a few words what a listener would notice.
- **The address is the settings.** A reload, a bookmark and a link are the same
  piece, with as much of the recording heard under it. A copied link also carries what
  the piece was compared with: there are two listeners in two places, and passed on as
  instructions they would hear two slightly different things.
- **What is drawn is what sounds.** The stage draws the arrangement: a ribbon for
  every voice, a light for every bell, the consonants above, and the melody the
  speaker spoke running through them.
- **It is a loop to sing over.** The take of a page is the first part. Another one joins
  in by a tap, or is sung while the music plays and comes back in the round where it was
  sung. Only its voice counts: a microphone is opened early and stopped late, and with that
  in it a phrase as long as a round would be heard in every second one. And it is put where
  the singer heard the music, which is later than the page plays it and earlier than the
  page hears them. Each part is shaped by itself, with a dot of its own on the same map, and is its
  own request: turning something in one leaves the others sounding, and only the first
  changes them all, since they take their notes from it. All of them together are as
  loud as one alone, so adding a part cannot win by being louder.

## The voiceprint

The interface between analysis and everything downstream, and the only artefact
that needs to stay stable. Serialised as JSON so it can be diffed, checked into
fixtures, and inspected in the browser without running the analyser.

Current fields are documented by the types in `utterance-analysis/src/voiceprint.rs`.
The intent for each:

- **f0 track** — prosodic contour. Gestural melody: rises, falls, declination.
  Not a tune, and should not be mapped to one naively.
- **energy envelope** — phrasing and breath groups.
- **voicing** — which frames carry a glottal source at all. Gates everything
  pitch-derived; unvoiced frames are consonant texture, not silence.
- **onsets** — event times. The raw material for a metrical grammar, not yet the
  grammar itself. Read them as *the spectrum changed here*, which is what was
  measured, not as *a syllable began here*, which is what we want and cannot yet
  distinguish — a continuously glided vowel produces the former without the
  latter. Separating them needs the stress hierarchy, below.
- **formants** — F1, F2 and F3, the vocal-tract resonances. F1 against F2 is a
  two-dimensional space in which every vowel of a language occupies a region, so
  a vowel sequence is a path through it — the geometry the harmony mappings are
  built on. Nearly independent of pitch, which is what makes it a separate
  measurement rather than a view of the same thing. `null` where the fit found
  nothing in that formant's anatomical range: assignment is per-frame with no
  continuity tracking, so a formant that drops out is reported as absent rather
  than filled in from the one above it.

- **partials** — the take's measured harmonic series, where it held a pitch long
  enough to have one. Not a per-frame series: it describes the recording as a
  whole. The amplitudes are the payload rather than the frequencies, because a
  voice is very nearly harmonic and what differs between people is which
  partials their tract emphasises. This is what a tuning is derived from.
- **texture** — spectral centroid, flatness and tilt per frame, measured above
  300 Hz.
  Defined everywhere, interesting mostly where the voice is *unvoiced*: nearly
  three quarters of ordinary speech carries no fundamental, and every other field
  here gates that away. It characterises noise rather than classifying phones —
  knowing a frame is an /s/ is a linguistic label, knowing its energy sits at
  7 kHz across a wide band is what a synthesiser can act on.

Planned, in rough order of how much they unlock (see `docs/roadmap.md`): stress
hierarchy (→ meter), phone-class segmentation (→ symbol stream).

## The speaker profile

A second analysis artefact, and a deliberately different object from a
voiceprint: `utterance-analysis/src/speaker.rs` measures the **person**, where a
voiceprint measures one **utterance**.

The speaker is the world; the utterance is the piece. Pitch range and the corners
of a vowel space are anatomy and habit — they barely move between takes — and
they are what a tuning system and a harmonic lattice have to be built from. What
was said decides only what happens inside that. Keeping the two in separate
documents is what stops a mapping deriving a speaker's range from one short take
that never reached it.

It is measurement rather than aesthetics, which is why it lives in the analysis
layer: *how high does this person's F2 go* has an answer that can be shown wrong.
It is built from the takes marked as calibration only, so other people's singing
uploaded as material never shapes it. Three properties are worth knowing from
outside the module:

- **Bounds are percentiles, not extremes.** Formant assignment is per-frame with
  no continuity tracking, so a few frames per take land somewhere the speaker
  never was, and a true minimum and maximum would be defined entirely by those
  frames.
- **A range is withheld rather than guessed** when there is too little material
  to measure it, with the frame counts still reported so a caller can tell "too
  little" from "none".
- **Everything a mapping normalises against belongs here.** Vowel-space corners,
  the third formant's range, pitch, and the brightness the speaker's voiced tone
  moves through. The rule is not about tidiness: normalised against a fixed
  range, a measurement stops meaning *bright for them*; normalised against the
  take, the difference between two things one person said is normalised away.

Because a profile is a pure function of the voiceprints it is built from, it is a
cache in the same sense they are, and carries its own version for the same
reason.

## Fixtures and ground truth

A measurement is only worth as much as the material it was judged on, and the two
kinds of recording we have answer different questions.

**Sustained material** — a held or glided vowel — bounds how badly something
over-fires. It cannot say what the right answer is, because a continuous sound
has no discrete events while still changing spectrally throughout. And it has to
be real: a synthetic sustained tone has none of the jitter a voice does, so an
onset detector that reports 22 events in seven seconds of one real held vowel
passes it cleanly.

**Speech** is where accuracy has to be judged, and judging it needs ground truth
the recording does not carry. There is none yet, so the onset tests assert bounds
rather than counts, and say so.

The rule this leaves behind: **when a test cannot fail, say so in the test.** A
bound honestly labelled as a bound is useful. The same assertion dressed up as
ground truth is worse than nothing, because it stops anyone looking again.

## Determinism

Analysis must be a pure function of the audio bytes. Same input, same voiceprint,
byte for byte. This is what makes fixtures meaningful and what lets us tell "I
changed the mapping" apart from "the analyser drifted".

No clock, no randomness, no parallel reduction with nondeterministic ordering,
and iterative solvers start from fixed points rather than anywhere that varies
between runs.

**Scope of the guarantee: one toolchain on one platform.** The analysis path is
full of `sin`, `ln`, `log10` and complex `arg`, and libm implementations differ
between platforms in the last bits — so byte-identical output *across* machines
is neither claimed nor tested. The determinism tests compare two runs in the same
process, which is exactly as far as the claim goes. A golden voiceprint asserted
against across machines would have to allow a tolerance rather than compare
bytes.

## Why no ML

Not ideology — leverage. The structures we want (harmonic ratios, formant
geometry, metrical trees) are *already* explicit in classical DSP and phonology,
and a model that infers them would give us a number without the derivation. We
need the derivation, because the derivation is what the mapping layer reasons
over.
