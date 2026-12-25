//! Shared application state.

use std::sync::{Arc, Mutex, PoisonError};

use crate::config::Config;
use crate::error::AppError;
use crate::store::{RecordingMeta, Store};
use crate::voice::{self, Calibrated};

#[derive(Clone, Debug)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub store: Arc<Store>,
    /// The voice last asked for, and the takes it was made from. A slider asks for
    /// the same one many times a second, and making it reads every one of them.
    voice: Arc<Mutex<Option<Made>>>,
}

/// A voice, and everything that decided it.
#[derive(Debug)]
struct Made {
    from: Vec<RecordingMeta>,
    choice: Option<String>,
    voice: Arc<Calibrated>,
}

impl AppState {
    pub fn new(cfg: Config, store: Store) -> Self {
        Self {
            cfg: Arc::new(cfg),
            store: Arc::new(store),
            voice: Arc::default(),
        }
    }

    /// The speaker's voice, from `choice` or from the take that suits best.
    pub fn voice(&self, choice: Option<&str>) -> Result<Arc<Calibrated>, AppError> {
        let from = voice::calibration_set(self.store.list()?);
        // Held while it is made, so that a burst of requests makes it once.
        let mut held = self.voice.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(made) = held.as_ref()
            && made.from == from
            && made.choice.as_deref() == choice
        {
            return Ok(made.voice.clone());
        }
        let voice = Arc::new(voice::calibrate(&self.store, choice)?);
        *held = Some(Made {
            from,
            choice: choice.map(str::to_string),
            voice: voice.clone(),
        });
        Ok(voice)
    }
}
