# Roadmap

What is built, what is next, and the decisions already taken so they are not
re-litigated. Read `architecture.md` first — this assumes the three-way split and
the voiceprint as the interface between its layers.

## Where the analysis layer stands

| Measurement | State | Notes |
| --- | --- | --- |
| f0 contour | done | YIN. Guards the classic octave error (`tests/f0.rs`). |
| energy envelope | done | |
| voicing | done | Gates everything pitch-derived and the formants. |
| events (spectral flux) | done, with a known limit | See "onsets" below. |
| formants F1/F2/F3 | done | LPC + Durand-Kerner. Range-constrained assignment. |
| speaker profile | done | Vowel-space corners, F3 range, f0 range, brightness range. |
| measured partial ratios | done | Per take, over frames steady enough to use. |
| noise shape (texture) | done | Centroid, flatness and tilt above 300 Hz. The consonants. |
| stress hierarchy | **not started** | Needed for meter; the continuous mappings sidestep it. |
| phone-class segmentation | **not started** | Needed for the symbol stream. |

All three layers exist and the chain runs end to end from a browser: guided vowels
give a scale, a palette of timbres and a detune; an utterance in that world gives a
score; the score is arranged, and played live by the page or into a file at
`/api/recordings/{id}/render`. Every mapping choice is a query parameter and a
published slider.

## The mappings

In rough order of how much each unlocks.

1. **Tuning from measured partials.** *Built* — `utterance-mapping/src/tuning.rs`.
   A Plomp–Levelt roughness curve over the speaker's own measured spectrum,
   swept from unison to the octave, with its minima read as notes: all of them, each
   with how deep it is, and how many a piece plays is the `notes` knob. On real
   calibration takes:

   - **Reproducible across takes** of the same vowel, to the cent, even where
     individual partials differ by several dB. The curve integrates over every
     pair, so per-partial wobble barely moves it.
   - **Not reproducible across vowels.** For one speaker an open *ah* gave a dozen
     notes, and *ee* and *oo* the fourth and the fifth alone. See the open question
     below.
   - **Audibly not 12-TET.** Several degrees sit well over ten cents off equal
     temperament, and 7:5 at 582 cents has no tempered equivalent.

2. **Harmony from vowel space.** *Built, twice* — `field.rs` and `tonnetz.rs`, which
   a listener meets as Flow and Chords.

   In the field every voice follows an aim of its own up the speaker's scale. The
   vowel slides the root, opening the mouth spreads the voices, and nothing ever
   stops.

   The Tonnetz maps the two dimensions of vowel space onto a harmonic lattice
   spanned by two of the speaker's own consonances, and quantises position on it
   to a triangle:

   - **Chords hold.** While the mouth stays in one triangle the pitches do not
     move, so a sustained vowel is a sustained chord and the derived tuning has
     something to be audible *in*. Every other stream keeps moving underneath.
   - **Voice leading falls out of the geometry.** Neighbouring triangles share
     two of three pitches, and every voice takes the note nearest an aim that does
     not move (`voicing.rs`), so a chord change keeps most voices where they are.
     Nobody wrote that rule.
   - `hold` (hysteresis in space) and `settle` (a minimum dwell in time) decide
     how readily the harmony follows the mouth — together, whether a chord rings.

   Heard against each other by both listeners, neither won, and both stay (see
   *Freedom is a feature*). The renders they heard could not hold a pitch, which is
   the one thing the Tonnetz is about, so that is no verdict on holding. What both
   lack is not in doubt: neither operates above the phrase, and there is no meter.

3. **Meter from stress hierarchy.** Nested strong/weak grouping from syllable
   prominence. Blocked on stress measurement, but off the critical path: the
   continuous mappings need no rhythm at all. The way in is loudness and not pitch or
   spectrum: the rise and fall of the envelope at the rates of stresses, syllables and
   sounds, nested in one another (Leong and Goswami 2015), found stresses and syllables
   in read speech with no transcript. Whether it does in singing is untested.

   **Of a beat there is no sign.** The steadiest pulse in each take, by how well its rises
   in loudness line up with themselves 0.3 to 1.5 seconds later, is no steadier than in the
   same sounds put in another order. Those sounds laid on a beat by hand, as loosely as a
   person keeps one, were found in about half of the takes; in the others a beat could
   hide. So nested stresses may be found yet, but a beat has to be given to the singer and
   not taken from them.

   **Which is what the `beat` knob does** (`beat.rs`): a steady beat from outside, and on it
   what the voice does have, its syllables and which of them are loud. That is meter by
   stress after all, from the other end: loud syllables go to strong places because they are
   put there, for as little bending of time as it takes.

4. **Development from the symbol stream.** Phone classes as an alphabet for a
   deterministic rewrite system. The furthest out and least specified: structure
   at every timescale at once.

## Known gaps, with their cost

- **Onsets mean "the spectrum changed", not "a syllable began."** Spectral flux
  cannot separate the two; a continuously glided vowel demonstrates it. Tuning
  the threshold needs ground truth on speech, so the onset tests assert bounds
  rather than counts. The real fix is the stress hierarchy, which carries a cue
  flux does not. The `notes` mapping inherits this: it also strikes where the vowel
  slides to another note without an onset, so a held phrase is not one long note, but
  its rhythm is only loosely the speaker's.

- **Ground truth for syllables should come from the text, not the audio.**
  Marking syllable onsets by ear was built (`/label`, recoverable at `5ff52dd`)
  and removed: placing an onset precisely is slow, skilled work, far more than
  the ask it was presented as. The measurement wanted is a *count*, and a known
  passage has a known number of syllables — the detector either reports it or
  does not, and counting syllables in writing is a desk task. Isolated letters
  only establish a floor; one read sentence with a hand-counted total measures
  connected speech. Asking anyone to record it is parked.

- **No formant continuity tracking.** Assignment is per-frame, constrained by
  anatomical range; a formant that drops out is nulled rather than filled from
  the one above — correct, but lossy.

  A Viterbi pass scoring whole assignments across frames was written, measured
  and reverted. On the real fixture it filled *fewer* slots and moved F2 up into
  what the per-frame rule calls F3; raising the empty-slot cost plateaued. It
  passed on synthetic vowels only because a synthesised vowel does not move, so
  continuity always wins — **the property was checked against signals that could
  not falsify it.** The blocker is ground truth: the only available score is
  *how many slots got filled*, and optimising that proxy would undo the reason
  the per-frame rule exists.

- **Speech does not hold a chord.** `src/bin/dwell.rs` measures how long each
  Tonnetz chord rings. Sustained and sung takes spend most of their time in
  rings of a second or more — long enough for a tuning to be perceptible — while
  speech rings in fractions of a second at any `hold`: it does not hold a vowel
  long enough for spatial hysteresis to help. `settle` removes the flickers
  `hold` cannot (a chord held for seconds that flicks to a neighbour for two
  frames and back) without freezing anything; past a point on speech it lags
  enough to chase the mouth and makes new short rings, which is why it is a
  published range. What does help is `pace`: at a third of the speed a syllable is
  long enough to be a chord, which is where moods like *Cathedral* start.

- **The Tonnetz says nothing about register.** Each voice takes the note and the
  octave nearest its aim, which keeps common tones at common frequencies. It does
  nothing a voice-leading rule would recognise — no contrary motion, no avoidance of
  parallels, no bass line. Whether any of that is wanted is a taste question.

- **A voice whose only intervals are the fourth and the fifth has no chords**: they
  point one way, and a plane needs two. `Lattice::from_tuning` then fails with a
  reason, the piece answers 422 `unplayable` with it, and the voice summary lists the
  mapping among its `refusals`. It is a fact about the vowels that were recorded, and
  no slider brings it about or undoes it.

- **Not every stream is read.** `src/bin/streams.rs` correlates every stream a
  mapping reads, over the sounding frames of every take. Tilt earns admission —
  it moves where brightness does not — but no mapping reads it yet; what it
  should *drive* is a question for the ear. Flatness tracks aperiodicity closely
  enough to add nothing and stays unread.

  **Periodicity in the high band earned admission, and is read** — the
  voiceprint's `highBandAperiodicity` (`utterance-analysis/src/bands.rs`), `air`
  in the streams table. A breathy voice is periodic low and noisy high, which
  YIN's one full-band figure barely registers: the two correlated at only 0.35
  when admitted, and nothing a mapping read exceeded 0.4. Independence alone
  would also describe measurement noise, so two checks: the band's halves, 2–4
  and 4–6 kHz, measured separately, agreed at 0.76, and still at 0.73 with the
  high band's own level partialled out — one signal shared across the band, not
  a noise floor read as breath. What that does *not* establish is that the
  signal is breath rather than roughness: irregular closure scatters the
  envelope's pulses the same way. The difference high minus low restated the
  high band (0.95) and was dropped.

  On voiced frames YIN's aperiodicity is near zero, so the field's breath came
  almost entirely from consonants and pauses. The `air` knob adds the high band's
  breath through the vowels, taking whichever of the two is more breathy per
  frame. It starts at none, and several moods raise it.

- **Within one take nothing operates above the phrase.** The field moves at three
  timescales — level, articulation, prosodic drift — and the longest is two seconds. A
  piece has a shape across its whole length, and what gives it one here is several takes:
  parts of different lengths that come round and line up differently each time. That is a
  form of its own and none of the speaker's. The other is a path over the map, which is
  the shape somebody gives it with a finger, and none of the speaker's either.

  **Recurrence was the unblocked route to a harmonic plan, and the probe refused
  it** (`src/bin/form.rs`). Every other route ends behind syllables somebody
  marks by ear; resemblance needs none. Measured over the store — a
  self-similarity matrix over the eight mapped streams, Foote novelty from 1 to
  16 seconds, and the rate at which distant frames resemble each other — real
  takes do not beat a phase-randomised surrogate of themselves at any scale.

  The control is what makes that a result. A block shuffle manufactures a
  boundary at every block edge, so its bias runs along the very axis measured;
  a raw peak novelty is a contest the noisier curve wins. The surrogate that
  survives keeps each stream's Fourier magnitudes and replaces the phases, one
  phase sequence across all eight, so it has the take's smoothness, drift and
  correlations and nothing of its arrangement.

  **The limit:** a phase surrogate keeps every periodicity, so a genuinely
  periodic form is structure it shares. This measures that the structure is not
  strong enough to build a mapping on blind — not that there is none — and says
  nothing about material performed with sections in mind, which the store does
  not hold.

## Decisions taken

Recorded so they are not reopened without reason. **This is not the full
ledger** — most decisions are documented at the code they govern. Listed here
are the ones with no obvious home in the source, plus the ones that most shape
daily work.

- **A stored voiceprint is a cache, not a record.** The audio is the source of
  truth and analysis is a pure function of it, so `SCHEMA_VERSION` identifies the
  analyser and the store re-derives anything stale. Bump it for
  *any* change to the output, algorithm as much as shape: a shape change fails
  loudly on deserialise, an algorithm change is silent.

- **Capture stays in the browser.** Server-side capture — the host recording
  from its own microphone with a phone as remote — was rejected: it doubles the
  capture paths to maintain. Browsers allow the microphone only in a secure
  context, so recording works on `localhost` and on the deployed HTTPS site, not
  on a plain-HTTP LAN address.

- **No ML.** See `architecture.md`. The mapping layer needs the derivation, not
  an inferred number.

- **Aesthetic parameters live in the mapping layer.** A knob in analysis would
  invalidate every stored voiceprint each time it moved; a knob in mapping is
  swept against a fixed voiceprint and heard immediately.

- **A take says what it is for, and only calibration takes define the
  speaker.** `Role::Calibration` or `Role::Material`, declared at upload or
  later through `PATCH /api/recordings/{id}`, defaulting to material. The
  store holds other people's singing to render; pooled into the profile it would
  describe an anatomy belonging to nobody. This is role, not ownership — there
  is one user.

  - **One take per calibration step, most recent wins.** A step is re-recorded
    because the earlier take was bad; averaging would keep it counting.
  - **The role survives re-analysis.** It is not in the audio, so the store
    carries it across; defaulting it would dissolve the speaker on the next schema
    bump.
  - **A store with no calibration take refuses to render** and says to record
    the guided vowels.
  - **A vowel's identity comes from the prompt, not the audio.** A take carries
    its calibration step's id as its label, so the take recorded against *ee* is
    this speaker's *ee* by construction and nobody marks anything by ear. The ids
    are one enum in Rust (`CalibrationStep`), exported to TypeScript. `steady-ah`
    does not place the open corner: it is recorded for its spectrum, and its
    length would let a more casual *ah* win the corner by weight of evidence.

- **Taxonomies are enums, and the browser reads the same union.** `Mapping`,
  `Material`, `KnobName`, `ErrorCode`, `CalibrationStep` and `Role` are Rust
  enums exported by ts-rs, so a name the backend does not serve cannot be written
  in the frontend and a rename is a build error on both sides. Dispatch goes
  through `mapping::score`, whose exhaustive match means a new mapping does not
  compile until it has a score. Where a `&'static str` must restate a serde
  spelling, a test round-trips it.

- **A knob is declared once.** `knobs!` in `utterance-mapping/src/params.rs`
  generates the `Knob` table, the `Params` field, `Default`, `sane`, `with`,
  `KnobName` and the `KnobQuery` the route deserialises. `params::Knob` is also
  the wire type: the API forwards it unchanged, so a copy would only restate it.

- **A vowel space is normalised against the speaker's own extremes**, not
  population norms. It makes the *utterance* the variable rather than the
  anatomy, so a body of work by one person is one sound world with a different
  piece in each take. The cost is a calibration per speaker.

- **Anything a mapping normalises against is measured per speaker.** Pitch
  range, vowel space, F3 range and brightness all live in `SpeakerProfile`.
  Against a constant, a measurement stops meaning *bright for them*; against the
  take, the difference between two things one person said is normalised away —
  which is why the field's pitch drift is relative to the profile's tonic, not
  the take's median.

- **The voice is not performed live; the knobs are.** Real-time analysis would have
  to be causal and give up non-causal pitch tracking and whole-take statistics,
  before anyone knows whether the mapping is worth performing. Deterministic mapping
  plus fast iteration gets most of the control: record, hear it, adjust, sing it
  again. Determinism is also the strongest argument for no ML — a singer can only
  build a mental model of a system that answers the same way twice.

  Everything after the voiceprint is live: a knob is heard as it turns. So a piece
  has to be worked out in a tenth of a second, which rules out nothing yet.

  **Constraint kept while this holds:** mappings stay frame-local where they
  can, so real-time remains reachable. The speaker profile is measured once per
  person, not per take, so it is not a violation.

- **Freedom is a feature** (the user, on hearing the Lattice against the field and
  liking both). Keeping alternatives is worth something in itself: a mapping is
  not on probation waiting to be beaten. The same instinct runs through the code
  — anything arguable is a parameter, a published range is a promise. The person
  listening goes where they want, and the software says what happened rather than
  preventing it.

  **What it rules out:** converging on one blessed mapping, removing a knob
  because the default beats its ends, and narrowing a range to the part that
  currently sounds good.

- **A part over another has no harmony of its own.** Only the first does, and the rest
  take their notes from it (`over.rs`). Letting each go its own way through the common
  scale was tried first and heard to clash (`hearing.md`). What stays the part's own is
  when it moves, how high, how loud, and what it is made of.

- **The server settles every round, the page only plays them.** Parts that return in
  their own time could be worked out as they come, by asking for each round when it is
  due. Then what is heard, what is drawn ahead and what is downloaded would each depend
  on somebody asking in time. So a piece has a length, in rounds of its first part, and
  everything in it is known before it starts.

- **A role is a mood for a part over another**, and roles are beside the moods in
  `moods.rs`: a place to start from, and nothing the sliders cannot undo.

- **Mappings are alternatives, not a pipeline.** `notes` emits events and no
  field; `field` and `tonnetz` emit a field and no notes; all carry the
  consonants. A score carries one field and one list of events, so two mappings
  making the same material are refused together rather than one silently
  winning. What each makes is published, so the browser turns a rival off rather
  than assembling a combination the route rejects.

- **Anything arguable is a parameter, not a constant.** If a value could
  reasonably be chosen differently it belongs in `params::Params` and is
  reachable from the render URL. Its default is what a piece starts from, so it is a
  setting that sounds well, and it may move. What somebody kept does not move with
  it: a kept version is stored with every knob written out.

- **A knob says which mappings it reaches, and whether it is primary.** A slider
  shown while a mapping that ignores it plays moves and changes nothing. So the knob
  declares its mappings, and `tests/sound.rs` listens to both its ends in each: bytes
  that differ are no evidence, since a knob can change every sample and still not be
  heard. `Knob::primary` splits the controls that decide what kind of piece this is
  from those that adjust a piece you have: an instrument panel of equal-weight
  sliders is a set of things to get wrong, and a panel nobody dares touch costs
  evidence. Primary is not a ranking by how much is heard — `bind` is primary because
  it is the axis the project argues about. `reach` was moved out by ear: a claim about
  what matters, made by the person listening, beats a claim about what *ought* to
  matter.

- **A published range is a promise about every position on it.** Every value a
  slider can reach makes a sound (`every_position_of_every_slider_makes_a_sound`).
  Nothing refuses because of where a slider stands, and nothing clamps quietly to the
  part that sounds good today.

- **The mapping publishes its own controls.** `GET /api/controls` serves the knob
  table, the mappings and the moods, and the page holds no name, range or word of its
  own about any of them. A knob added in Rust appears with no frontend change.

- **A mood is settings with a name, and so is a kept version.** Neither can do
  anything the sliders cannot, so whatever somebody likes they can also take apart.
  Moods live beside the knobs because they are nothing but where to put them
  (`moods.rs`); a kept version belongs to its take and is stored with it. The moods are
  also the landmarks of the map, so there have to be some on every side of it.

- **One map for every take, and it is the settings that lie on it.** Drawing one for
  each take, by listening to it, was the first idea: where a setting lies on the map of
  one take seemed to say little about another. That was the shortness of what was
  listened to: two passages of one take disagree about a setting about as much as two
  takes do (`hearing.md`), and what they all have in common is what the knobs do. So the
  numbers are in the table and not worked out for each take, the same place means the
  same everywhere, and a finger learns its way about.

- **Its sides are what a listener hears, not two of the knobs.** Pace against brightness
  would be simpler, and would leave ten sliders to find by hand. Nor are they whatever
  two directions fit best: nobody could say what those are. Dark to bright and still to
  lively are close to the best two and have names.

- **What changes on the way changes at every frame, pace included.** Making a few pieces
  and fading from one to the next would be simpler, and would have two harmonies sound at
  once at every change. So each frame is read with settings of its own, the way a slider
  under a finger sounds, and when a moment comes is the sum of the paces before it. What
  does not go along is the tuning and the height, which the map leaves alone.

- **The beat is for time what `bind` is for pitch**: from the speaker's own to what
  everybody knows, and off to begin with. Nothing is cut up for it. Time is bent, evenly
  from one syllable to the next, and everything goes along, the recording under the music
  too; only what begins at a moment, a bell or a consonant, is put on the beat exactly.

- **A piece has one beat, and a foot can tap to it.** It is the one between 70 and 120 a
  minute that the first part is nearest to, and it stays when a path changes the pace: what
  changes is how many syllables there are to a beat. Every other part that keeps one keeps
  that, a part that joins in does so by itself, and a round is whole bars, so that it comes
  round on the beat.

- **Held notes pulse with it.** A singer may hold one note for ten seconds, in which no
  syllable says where the beat is. So the chords are struck again at every beat, softly,
  and they wait for one to change. On the whole they are as loud as before.

- **A path is as loud everywhere as its places are.** Settings differ by more than ten
  decibels in how loud they are by nature, so every piece is brought to one loudness. A
  path brought to it as a whole would fade away from a cathedral to embers, and one brought
  to it round by round would step where they meet. So it is levelled at places along the
  way, each as if somebody stayed there, and goes evenly from one to the next, and so does
  the room. `tests/path.rs` holds it to that by ear.

- **When a path is where is counted in rounds of the first part, and not in seconds.** Its
  pace may change on the way, so that seconds would depend on the path itself; and a piece
  made longer takes its path along.

- **A path is instead of a hand.** The sliders it moves show where they are and cannot be
  turned, since the next moment would undo it. Touching the map ends it, one step from
  coming back.

- **A trim is a setting, and not another take.** A copy cannot be taken back, loses what was
  kept for the take, and fills the list with takes nobody made. And a phrase sung over the
  music needs the same, so there is one way to play a stretch of a take and not two.

- **Where a voice begins is told by its pitch, and only then by how loud it is.** In the
  takes there are, the room is 22 to 43 dB below the loudest moment. A threshold that is
  safe for a soft phrase lies below that and finds nothing to leave out; one above the room
  cut more than a second of voice out of two takes, and was held off by every knock. But
  music has a pitch too, and somebody who sings over a loudspeaker has it in their
  recording. So the voice is what has a pitch and is within 20 dB of the loudest that has,
  and whatever is as loud and runs into it without a pause: three of the takes begin with a
  breath or a consonant that a pitch alone would have cut off.
  No take recorded here loses anything by that. With the music mixed in, chords and flow
  are told from the singer at 20 dB below them, and bells, which are all peaks, at 30.

  The recorder cannot know a pitch, and what it cuts is gone. So it leaves out next to
  nothing, and what is played of a take is settled once it has been measured.

- **A comparison is a link.** A comparison is this project's unit of evidence and
  there are two listeners in two places: passed on as instructions, they hear two
  slightly different things and disagree about a result neither heard. So what is
  playing is always in the address, and a copied link carries what it was compared
  with as `before`, a whole settings query inside the outer one. How much of the
  recording is mixed in is there too, as `blend`: beside the settings and not one of
  them, because it changes what is heard and not the piece. A URL is input from
  outside, so an unpublished knob is dropped and an out-of-range value clamped.

- **One stream drives one parameter.** What a listener hears as variety is how
  many things can move *independently*; a mapping that quietly reads one stream
  into two parameters sounds simpler than the voice it came from.
  `src/bin/streams.rs` checks it.

- **A lattice is judged by its worst interval.** The roughness curve measures
  each degree against the tonic only, and a chord has a third interval in it nobody
  chose: the difference of the two axes. So a pair of axes is as good as the
  shallowest of those three dips (`lattice::generators`). On the voice measured so far
  this gives a fifth and a third, whose difference is the other third: the classical
  Tonnetz, derived rather than assumed. Where no pair leaves a dip between its ends,
  the firmest independent pair will do.

- **`bind` binds the note, not the lattice.** A lattice point's pitch is
  `x·a + y·b`, so binding the axes would move far-out chords by more than a
  quarter tone and eventually into different notes — two settings of a
  comparison would be two different pieces. The lattice is laid out on the
  speaker's own scale unconditionally and `bind` is applied to each sounding
  pitch.

- **The bundle budget describes this app, not a public one.** It is set well above
  `ng new`'s: this is served to two people, not to strangers on a mobile connection.
  Nine tenths of it is Angular, Material and the CDK, for components the app uses. The
  fleet's route rule forbids lazy loading, so every screen ships in the first load.
  The error ceiling is untouched.

## Open questions

- **How should the derived tuning be heard?** *Whether* it can be is settled: it
  can, on every take, sung or spoken, and in chords for nearly all of it (`hear --take
  … bind=1 bind=0`). It long seemed inaudible because the synthesiser could not hold a
  pitch: a phase that lost its digits let a still voice drift by a semitone and
  more within a minute, against the dozen cents a tuning is about. Every verdict by
  ear from before that was fixed was given on such a render.

  What is open is what it should be *like*. A listener would say that these are different
  notes, and no more than that: by every quality of the sound the ear model has a name
  for, the speaker's scale and the piano's are within half a step of each other, neither
  of them rougher, steadier or more harmonious.

- **Where in all this is there something worth hearing?** The map says what sounds alike
  and not what sounds well, and between the moods nobody has been yet. About a quarter
  of the difference between two settings lies in neither of its directions: roughness,
  harmony and breath, among others. Where somebody stays, and what they keep, would say
  more about it than any model.

- **What does each knob do to an ear?** `hear --knobs` turns every one from end to
  end and names what changes, in steps of what a listener just notices. It counts
  several qualities and does not add them up: which of them matters is taste.

- **Should a listener be able to perceive the connection back to the voice?**
  The largest single constraint on the mapping layer: a perceptible link keeps
  mappings legible, a private seed frees them to be arbitrarily abstract. The
  lean is perceptible, because it is what makes the project legible to anyone but
  its authors. This is *not* the same axis as the next, and the two may run
  opposite: binding hard to the speaker yields the most derived and least
  speech-like music, while a pitch contour quantised to an ordinary scale is
  obviously melodised speech that transforms almost nothing.

- **How far should the voice be allowed to bind?** The axis is convention ↔
  speaker in every dimension: interpolate between the derived and the tempered
  degree, between a measured tempo ratio and a small-integer one, between the
  vowels' lattice path and the nearest diatonic waypoint. One scalar per
  dimension, not one global scalar — binding tuning hard while leaving rhythm
  conventional is a different, probably more listenable, result. `bind` is that
  control for tuning; the others wait on meter.

- **Which vowel does a speaker's tuning come from?** A harmonic series belongs to
  a tract shape, so "the speaker's scale" is undefined until the vowel is pinned
  down. Candidates: a single nominated calibration vowel, the union of several,
  or a scale that changes with the vowel being sung — the most interesting and
  the most likely to be unusable. Every dip counts as a note, the firmest played
  first, so the spread between vowels is the voice's own and not a threshold's.

  Until it is settled, `src/voice.rs` picks the calibration take with the most firm
  notes and `?calibration=<id>` overrides it. The obvious criterion —
  most steady frames — picks a long *ee* with two notes to rest on over a
  shorter *ah* with several: measurement quality and musical usefulness
  point in opposite directions, which is itself an argument that this has to be
  answered deliberately.
