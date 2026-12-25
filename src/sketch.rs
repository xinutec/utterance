//! A take at a glance: its loudness and its melody in a few dozen points, so a list
//! of takes can show each one's shape.

use serde::{Deserialize, Serialize};
use utterance_analysis::stats::quantile;
use utterance_analysis::voiceprint::Voiceprint;

/// Points across a take: about one for every few pixels of a row in a list.
const POINTS: usize = 72;

/// Decibels below the loudest moment that are drawn as silence. Few, or a sung take,
/// which stays within a dozen of them, is a solid block.
const RANGE_DB: f32 = 30.0;

/// Both series hold percentages, which is all a row in a list can show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Sketch {
    pub level: Vec<u8>,
    /// Between the take's own lowest and highest pitch; nothing where it has none.
    pub pitch: Vec<Option<u8>>,
}

impl Sketch {
    pub fn of(voiceprint: &Voiceprint) -> Self {
        let frames = voiceprint.rms_db.len();
        let points = POINTS.min(frames);
        let span = |i: usize| i * frames / points..(i + 1) * frames / points;
        let percent = |share: f32| (share.clamp(0.0, 1.0) * 100.0).round() as u8;

        let loudest = quantile(&voiceprint.rms_db, 0.99).unwrap_or(0.0);
        let sung: Vec<f32> = voiceprint
            .pitch
            .hz
            .iter()
            .flatten()
            .map(|hz| hz.log2())
            .collect();
        let low = quantile(&sung, 0.02).unwrap_or(0.0);
        let high = quantile(&sung, 0.98).unwrap_or(0.0);
        // A take held on one note is a level line and not a jagged one.
        let reach = (high - low).max(0.25);

        Self {
            level: (0..points)
                .map(|i| {
                    let usual = quantile(&voiceprint.rms_db[span(i)], 0.5);
                    percent(1.0 + (usual.unwrap_or(loudest) - loudest) / RANGE_DB)
                })
                .collect(),
            pitch: (0..points)
                .map(|i| {
                    let here: Vec<f32> = voiceprint.pitch.hz[span(i)]
                        .iter()
                        .flatten()
                        .map(|hz| hz.log2())
                        .collect();
                    quantile(&here, 0.5)
                        .map(|p| percent(0.5 + (p - f32::midpoint(low, high)) / reach))
                })
                .collect(),
        }
    }
}
