//! The real router over a throwaway store, driven in-process through
//! `tower::ServiceExt::oneshot`: no socket, and the whole stack still runs. And
//! voices with known answers to put in it.

// Each test binary compiles this module in full but uses only the parts it needs,
// so anything another binary uses reads as dead code here.
#![expect(dead_code, reason = "each test binary uses only the parts it needs")]

use std::f32::consts::TAU;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;
use utterance::config::Config;
use utterance::routes;
use utterance::state::AppState;
use utterance::store::Store;
use utterance_analysis::voiceprint::Voiceprint;
use utterance_analysis::{analyse_wav, speaker};
use utterance_mapping::voice::Voice;

/// Samples a second of every recording here.
const RATE: u32 = 16_000;

/// Pitch of every voice here.
const F0: f32 = 125.0;

/// A router over a fresh store in a directory that cleans itself up.
pub struct TestApp {
    router: Router,
    dir: std::path::PathBuf,
}

/// Everything a response said.
pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Reply {
    /// The body as JSON. Every endpoint that answers JSON does so for errors too,
    /// so bytes that are not JSON fail the test.
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}", String::from_utf8_lossy(&self.body)))
    }

    pub fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    }

    /// The body as JSON of a request that worked.
    pub fn worked(self) -> Value {
        assert_eq!(
            self.status,
            StatusCode::OK,
            "{}",
            String::from_utf8_lossy(&self.body)
        );
        self.json()
    }

    /// The code of a request that was refused with this status.
    pub fn refused(self, status: StatusCode) -> String {
        let body = self.json();
        assert_eq!(self.status, status, "{body}");
        body["code"].as_str().expect("a code").to_string()
    }
}

impl TestApp {
    pub fn new() -> Self {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "utterance-api-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let cfg = Config {
            bind_addr: "127.0.0.1:0".into(),
            data_dir: dir.clone(),
            // API-only: a static dir's fallback would turn a routing mistake
            // into a 200 with an HTML body.
            static_dir: None,
        };
        Self {
            router: routes::router(
                AppState::new(cfg, Store::open(&dir).expect("open store")),
                None,
            ),
            dir,
        }
    }

    pub async fn send(&self, request: Request<Body>) -> Reply {
        let response = self
            .router
            .clone()
            .oneshot(request)
            .await
            .expect("router call");
        Reply {
            status: response.status(),
            headers: response.headers().clone(),
            body: response
                .into_body()
                .collect()
                .await
                .expect("collect body")
                .to_bytes()
                .to_vec(),
        }
    }

    pub async fn get(&self, path: &str) -> Reply {
        self.get_with(path, &[]).await
    }

    pub async fn get_with(&self, path: &str, headers: &[(&str, &str)]) -> Reply {
        let mut request = Request::get(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        self.send(request.body(Body::empty()).expect("a request"))
            .await
    }

    /// Send JSON with any method.
    pub async fn say(&self, method: &str, path: &str, body: Value) -> Reply {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .expect("a request");
        self.send(request).await
    }

    pub async fn upload(&self, label: &str, role: &str, wav: Vec<u8>) -> Reply {
        let request = Request::post(format!("/api/recordings?label={label}&role={role}"))
            .body(Body::from(wav))
            .expect("a request");
        self.send(request).await
    }

    /// Store a take and give back its id.
    pub async fn take(&self, label: &str, role: &str, wav: Vec<u8>) -> String {
        let meta = self.upload(label, role, wav).await.worked();
        meta["id"].as_str().expect("an id").to_string()
    }

    /// What it stores, for a test that asks it nothing.
    pub fn store(&self) -> Store {
        Store::open(&self.dir).expect("open store")
    }

    /// An app whose one take is both the voice and the thing to play.
    pub async fn singing() -> (Self, String) {
        let app = Self::new();
        let id = app.take("vowel-ah", "calibration", talking(9.0)).await;
        (app, id)
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
        // Best-effort: a failed test should report its own reason.
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// How strongly a resonance passes a frequency.
fn formant(hz: f32, centre: f32, width: f32) -> f32 {
    1.0 / (1.0 + ((hz - centre) / width).powi(2))
}

/// A vowel by its three formants, `phase` cycles in, at a pitch.
///
/// The source falls off as the square root: a steeper one gives a scale of a
/// fourth and a fifth, which spans no lattice. The slope stands in for what puts
/// energy in a real voice's upper partials.
fn vowel(formants: [f32; 3], f0: f32, phase: f32) -> f32 {
    (1..(RATE as f32 / 2.0 / f0) as u32)
        .map(|k| {
            let hz = k as f32 * f0;
            let shape = formant(hz, formants[0], 90.0)
                + 0.8 * formant(hz, formants[1], 110.0)
                + 0.6 * formant(hz, formants[2], 150.0);
            (k as f32).powf(-0.5) * shape * (TAU * (k as f32 * phase).fract()).sin()
        })
        .sum()
}

/// *Ah*, *uh* and *ee*.
const VOWELS: [[f32; 3]; 3] = [
    [730.0, 1090.0, 2440.0],
    [550.0, 1600.0, 2600.0],
    [300.0, 2300.0, 3000.0],
];

/// Something like speech: three vowels in turn, two a second, over a voice that
/// rises and falls, each closing on a hiss and a pause, so every part of a
/// voiceprint has something to find.
pub fn talking(seconds: f32) -> Vec<u8> {
    // The same hiss every run.
    let mut state: u32 = 0x9E37_79B9;
    let mut white = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state as f32 / u32::MAX as f32) * 2.0 - 1.0
    };
    let mut past = (0.0f32, 0.0f32);
    let mut before = 0.0f32;
    let mut phase = 0.0f32;
    wav(&samples(seconds, |t| {
        // Less than a semitone each way, or no part of it is steady enough to
        // measure a spectrum from.
        let f0 = F0 * 2f32.powf(0.07 * (TAU * t / 5.0).sin());
        phase = (phase + f0 / RATE as f32).fract();
        let within = (t / 0.5).fract();
        if within >= 0.6 {
            return 0.0;
        }
        let noise = white();
        if within >= 0.52 {
            let y = noise + 1.2 * past.0 - 0.72 * past.1;
            past = (y, past.0);
            return y * 0.12;
        }
        // A breathy voice: noise above the harmonics, the pitch clear beneath it.
        let breath = 0.05 * (noise - before);
        before = noise;
        0.4 * vowel(VOWELS[(t / 0.5) as usize % 3], f0, phase) + breath
    }))
}

/// One vowel, held.
pub fn held(seconds: f32, f1: f32, f2: f32) -> Vec<u8> {
    wav(&samples(seconds, |t| {
        0.3 * vowel([f1, f2, 2800.0], F0, F0 * t)
    }))
}

pub fn samples(seconds: f32, mut at: impl FnMut(f32) -> f32) -> Vec<f32> {
    (0..(RATE as f32 * seconds) as usize)
        .map(|i| at(i as f32 / RATE as f32))
        .collect()
}

pub fn wav(samples: &[f32]) -> Vec<u8> {
    wav_as(samples, RATE, 1)
}

/// Samples as a 16-bit WAV that says it has this rate and this many channels, each
/// of them the same.
pub fn wav_as(samples: &[f32], rate: u32, channels: u16) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut buffer = std::io::Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(&mut buffer, spec).expect("a writer");
    for s in samples {
        for _ in 0..channels {
            writer
                .write_sample((s.clamp(-1.0, 1.0) * 32_767.0) as i16)
                .expect("a sample");
        }
    }
    writer.finalize().expect("a file");
    buffer.into_inner()
}

/// A take of something like speech and the voice it gives.
pub fn speaking() -> (Voiceprint, Voice) {
    let vp = analyse_wav(&talking(8.0)).expect("a take");
    let profile = speaker::profile(&[&vp]);
    let voice = Voice::from_calibration(
        &vp.partials,
        &[&vp.partials],
        2.0,
        profile.vowel_space.expect("a vowel space"),
        profile.brightness,
        profile.f0.expect("a pitch").median_hz,
    )
    .expect("a voice");
    (vp, voice)
}
