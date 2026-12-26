//! A piece put together from the takes its settings name. Wiring only: what is musical
//! about it is decided in `utterance-mapping`.

use utterance_mapping::mapping;
use utterance_mapping::over::{Ground, over};
use utterance_mapping::rounds::{Returns, rounds};
use utterance_mapping::score::Score;
use utterance_mapping::voice::Voice;
use utterance_realisation::arrange::arrange;
use utterance_realisation::piece::{Loop, Piece, Round, balance};

use crate::error::AppError;
use crate::settings::{Joined, Part, Settings};
use crate::store::Store;

/// Longest a piece gets by coming round, in seconds.
const LONGEST_S: f32 = 1800.0;

/// A piece being made: its first part, which everything else is measured by.
pub struct Making<'a> {
    store: &'a Store,
    voice: &'a Voice,
    settings: &'a Settings,
    first: Score,
}

impl<'a> Making<'a> {
    /// Begin with the take `id`.
    pub fn of(
        id: &str,
        settings: &'a Settings,
        voice: &'a Voice,
        store: &'a Store,
    ) -> Result<Self, AppError> {
        Ok(Self {
            first: compose(id, &settings.first, voice, store)?,
            settings,
            voice,
            store,
        })
    }

    /// Seconds until the piece begins again.
    pub fn duration_s(&self) -> f32 {
        self.first.duration_s * self.rounds() as f32
    }

    fn rounds(&self) -> u32 {
        let most = LONGEST_S / self.first.duration_s.max(f32::MIN_POSITIVE);
        self.settings.rounds.min(most as u32).max(1)
    }

    /// What the first part plays.
    pub fn first(&self) -> Loop {
        self.played(&self.first, 0.0, Returns::Together, |_| self.first.clone())
    }

    /// What another part plays, over the first.
    pub fn joined(&self, joined: &Joined) -> Result<Loop, AppError> {
        let own = compose(&joined.take, &joined.part, self.voice, self.store)?;
        // Over silence there is nothing to follow.
        let ground = Ground::of(&self.first);
        let meeting = |from_s: f32| match &ground {
            Some(ground) => over(own.clone(), ground, from_s, &joined.part.knobs),
            None => own.clone(),
        };
        Ok(self.played(&own, joined.at, joined.returns, meeting))
    }

    /// A part as it comes round, given what it plays from any moment of the first one's
    /// round on. Rounds that meet the first at the same moment are the same.
    fn played(
        &self,
        own: &Score,
        at: f32,
        returns: Returns,
        meeting: impl Fn(f32) -> Score,
    ) -> Loop {
        let first_s = self.first.duration_s;
        let hundredths = |seconds: f32| (seconds * 100.0).round() as i64;
        let mut met: Vec<[i64; 2]> = Vec::new();
        let mut arrangements = Vec::new();
        let rounds = rounds(own.duration_s, first_s, self.rounds(), at, returns)
            .into_iter()
            .map(|round| {
                let from_s = round.start_s.rem_euclid(first_s);
                let here = [from_s, round.lasts_s].map(hundredths);
                let plays = met.iter().position(|m| *m == here).unwrap_or_else(|| {
                    arrangements.push(arrange(&meeting(from_s)).up_to(round.lasts_s));
                    met.push(here);
                    met.len() - 1
                });
                Round {
                    start_s: round.start_s,
                    plays,
                }
            })
            .collect();
        Loop {
            arrangements,
            rounds,
        }
    }

    /// All of it together.
    pub fn whole(&self) -> Result<Piece, AppError> {
        let Settings { first, over, .. } = self.settings;
        let parts: Vec<&Part> = std::iter::once(first)
            .chain(over.iter().map(|joined| &joined.part))
            .collect();
        // Muted ones count, so that the others stay as loud as they were.
        let gains = balance(&parts.iter().map(|part| part.level).collect::<Vec<_>>());
        let sounds = |i: usize| (!parts[i].muted).then_some(gains[i]);
        let mut playing = Vec::new();
        if let Some(gain) = sounds(0) {
            playing.push((self.first(), gain));
        }
        for (i, joined) in over.iter().enumerate() {
            if let Some(gain) = sounds(i + 1) {
                playing.push((self.joined(joined)?, gain));
            }
        }
        Ok(Piece {
            duration_s: self.duration_s(),
            parts: playing,
        })
    }
}

/// The score a part makes of its take by itself.
fn compose(id: &str, part: &Part, voice: &Voice, store: &Store) -> Result<Score, AppError> {
    // Refused before anything is made: a mapping that cannot apply still produces a
    // score, with no field, which sounds like consonants over silence.
    if let Some(why) = part.mappings.iter().find_map(|m| m.refusal(voice)) {
        return Err(AppError::Unplayable(why));
    }
    let take = store.voiceprint(id)?;
    Ok(mapping::score(&part.mappings, &take, voice, part.knobs))
}
