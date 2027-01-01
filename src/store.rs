//! Filesystem-backed recording store: one directory per recording, holding the
//! audio, its voiceprint, a little metadata and the settings kept for it —
//! documents to read, diff and copy into fixtures, which a database would hide.
//! Deleting `data/` starts over.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use utterance_analysis::voiceprint::{SCHEMA_VERSION, Voiceprint};

use crate::sketch::Sketch;
use crate::stretch::Stretch;

/// What a recording is *for* — not who owns it; there is one user. The store
/// holds other people's singing to render beside the speaker's own vowels, and
/// pooled together they would describe an anatomy belonging to nobody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// This take defines the speaker: their scale, timbre, range and vowel space.
    Calibration,
    /// Something to render; it says nothing about who the speaker is. The
    /// default, so a take shapes the sound world only on purpose.
    #[default]
    Material,
}

/// Seconds left about a voice, for what it begins and ends with that has no pitch.
const AROUND_S: f32 = 0.25;

/// What we know about a recording without opening its voiceprint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RecordingMeta {
    /// Content-addressed: the first 16 hex digits of the audio's SHA-256, so the
    /// same audio uploaded twice is one recording.
    pub id: String,
    /// Human label, as given at upload.
    pub label: String,
    /// Unix milliseconds when the recording was first stored. A TS `number`,
    /// not `bigint`: `JSON.parse` delivers a number, and these stay safe
    /// integers for millennia.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at_ms: u64,
    pub duration_s: f32,
    pub sample_rate_hz: u32,
    /// Fraction of frames carrying a fundamental — the quickest signal of
    /// whether a take is usable.
    pub voiced_fraction: f32,
    pub onset_count: usize,
    /// Highest absolute sample in the source, 0..1.
    pub peak: f32,
    /// Whether the take was driven into the rails — on the summary, so the take
    /// list can flag it.
    pub clipped: bool,
    pub role: Role,
    /// Which analyser wrote the voiceprint beside this. Kept here so that asking
    /// costs a small file and not a megabyte: a list of takes asks for each.
    pub schema_version: u32,
    /// The take at a glance, to draw in a list.
    pub sketch: Sketch,
    /// Where the voice is in it, and a little about it. Before and after it a hand is on its
    /// way to a button.
    pub voice: Stretch,
}

impl RecordingMeta {
    /// What a voiceprint says about a take, with what no voiceprint knows.
    fn of(voiceprint: &Voiceprint, told: Told) -> Self {
        let voice = voiceprint.voice_s();
        Self {
            voice: Stretch {
                from_s: (voice.start - AROUND_S).max(0.0),
                to_s: (voice.end + AROUND_S).min(voiceprint.source.duration_s),
            },
            id: told.id,
            label: told.label,
            created_at_ms: told.created_at_ms,
            role: told.role,
            duration_s: voiceprint.source.duration_s,
            sample_rate_hz: voiceprint.source.sample_rate_hz,
            voiced_fraction: voiceprint.pitch.voiced_fraction(),
            onset_count: voiceprint.events.onset_frames.len(),
            peak: voiceprint.source.peak,
            clipped: voiceprint.source.is_clipped(),
            schema_version: voiceprint.schema_version,
            sketch: Sketch::of(voiceprint),
        }
    }
}

/// What is known about a take that its audio does not say, and so what a
/// re-analysis has to carry across.
struct Told {
    id: String,
    label: String,
    created_at_ms: u64,
    role: Role,
}

/// Settings somebody liked for a take, by a name they gave them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub name: String,
    /// A render's query string: which mappings, and where every knob stood.
    pub settings: String,
    /// When, in Unix milliseconds. No two of one take share it, so it also says
    /// which.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub kept_at_ms: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("recording not found: {0}")]
    NotFound(String),
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("corrupt record {id}: {detail}")]
    Corrupt { id: String, detail: String },
}

/// Reads and writes recordings under a root directory.
#[derive(Debug)]
pub struct Store {
    root: PathBuf,
    /// One lock per take, held while it is written. Reading needs none: a file is
    /// replaced in one step.
    turns: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl Store {
    /// Open (creating if absent) a store rooted at `root`.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let root = root.into();
        fs::create_dir_all(&root).map_err(|source| StoreError::Io {
            path: root.clone(),
            source,
        })?;
        Ok(Self {
            root,
            turns: Mutex::default(),
        })
    }

    /// Run `work` while nothing else writes to this take.
    fn in_turn<T>(&self, id: &str, work: impl FnOnce() -> T) -> T {
        let turn = self
            .turns
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(id.to_string())
            .or_default()
            .clone();
        let _held = turn.lock().unwrap_or_else(PoisonError::into_inner);
        work()
    }

    /// Store audio and its voiceprint, returning the metadata.
    ///
    /// The id comes from the audio, so the same audio again is the recording that
    /// is there already. It stays as it was, except that offered as calibration it
    /// becomes that: a file picked twice used to lose its name and, silently, the
    /// speaker one of their vowels.
    pub fn put(
        &self,
        audio: &[u8],
        label: &str,
        voiceprint: &Voiceprint,
        role: Role,
    ) -> Result<RecordingMeta, StoreError> {
        let id = content_id(audio);
        let dir = self.dir(&id);
        self.in_turn(&id, || {
            fs::create_dir_all(&dir).map_err(|source| StoreError::Io {
                path: dir.clone(),
                source,
            })?;
            let held = self.told(&id);
            if role == Role::Material
                && held.is_some()
                && let Ok(meta) = self.current_meta(&id)
            {
                return Ok(meta);
            }
            let label = label.trim();
            let meta = RecordingMeta::of(
                voiceprint,
                Told {
                    label: if label.is_empty() { &id } else { label }.to_string(),
                    created_at_ms: held.map_or_else(now_ms, |h| h.created_at_ms),
                    id: id.clone(),
                    role,
                },
            );
            write(&dir.join(AUDIO), audio)?;
            write_json(&dir.join(VOICEPRINT), voiceprint)?;
            write_json(&dir.join(META), &meta)?;
            Ok(meta)
        })
    }

    /// The metadata, if the current analyser wrote it.
    fn current_meta(&self, id: &str) -> Result<RecordingMeta, StoreError> {
        let meta: RecordingMeta = self.read_json(id, META)?;
        if meta.schema_version == SCHEMA_VERSION {
            Ok(meta)
        } else {
            Err(StoreError::Corrupt {
                id: id.to_string(),
                detail: format!("written by analyser v{}", meta.schema_version),
            })
        }
    }

    /// The metadata, re-analysing first where an older analyser wrote it.
    ///
    /// The audio is the source of truth, so a voiceprint is a cache that can
    /// always be rebuilt — which is what makes bumping [`SCHEMA_VERSION`] cheap.
    /// Defaulting missing fields instead would answer questions about old takes
    /// wrongly.
    pub fn meta(&self, id: &str) -> Result<RecordingMeta, StoreError> {
        self.checked_dir(id)?;
        self.current_meta(id)
            .or_else(|_| self.in_turn(id, || self.rebuild(id)))
    }

    /// Write the metadata again, unless whoever had the turn before just did: from the
    /// voiceprint if the current analyser wrote that, and else from the audio.
    fn rebuild(&self, id: &str) -> Result<RecordingMeta, StoreError> {
        if let Ok(meta) = self.current_meta(id) {
            return Ok(meta);
        }
        let held = self.read_json(id, VOICEPRINT).ok();
        let held = held.filter(|held: &Voiceprint| held.schema_version == SCHEMA_VERSION);
        let voiceprint = held.map_or_else(|| self.analyse(id), Ok)?;
        let told = self.told(id).unwrap_or_else(|| Told {
            id: id.to_string(),
            label: id.to_string(),
            created_at_ms: now_ms(),
            role: Role::default(),
        });
        let meta = RecordingMeta::of(&voiceprint, told);
        let dir = self.dir(id);
        write_json(&dir.join(VOICEPRINT), &voiceprint)?;
        write_json(&dir.join(META), &meta)?;
        Ok(meta)
    }

    fn analyse(&self, id: &str) -> Result<Voiceprint, StoreError> {
        tracing::info!("re-analysing {id} for schema v{SCHEMA_VERSION}");
        utterance_analysis::analyse_wav(&self.audio(id)?).map_err(|e| StoreError::Corrupt {
            id: id.to_string(),
            detail: e.to_string(),
        })
    }

    /// What was known about a take, read loosely: the stored metadata may be from
    /// another version, and defaulting the role would demote every calibration take
    /// on the next schema bump.
    fn told(&self, id: &str) -> Option<Told> {
        let bytes = fs::read(self.dir(id).join(META)).ok()?;
        let held: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        Some(Told {
            id: id.to_string(),
            label: held["label"].as_str().unwrap_or(id).to_string(),
            created_at_ms: held["createdAtMs"].as_u64().unwrap_or_else(now_ms),
            role: Role::deserialize(&held["role"]).unwrap_or_else(|e| {
                tracing::warn!("{id} was for something unknown, and is material now: {e}");
                Role::default()
            }),
        })
    }

    /// Rename a take, or say what it is for: a take that came in as a file has no
    /// other way to become a calibration one. Only metadata changes, so no
    /// measurement can be invalidated.
    pub fn amend(
        &self,
        id: &str,
        label: Option<&str>,
        role: Option<Role>,
    ) -> Result<RecordingMeta, StoreError> {
        self.meta(id)?;
        self.in_turn(id, || {
            let mut meta = self.current_meta(id)?;
            if let Some(label) = label.map(str::trim).filter(|l| !l.is_empty()) {
                meta.label = label.to_string();
            }
            meta.role = role.unwrap_or(meta.role);
            write_json(&self.dir(id).join(META), &meta)?;
            Ok(meta)
        })
    }

    /// The settings kept for a take, newest first.
    pub fn kept(&self, id: &str) -> Result<Vec<Kept>, StoreError> {
        let path = self.checked_dir(id)?.join(KEPT);
        if path.exists() {
            self.read_json(id, KEPT)
        } else {
            Ok(Vec::new())
        }
    }

    /// Keep settings for a take under a name, in place of what had that name.
    pub fn keep(&self, id: &str, name: &str, settings: &str) -> Result<Vec<Kept>, StoreError> {
        self.checked_dir(id)?;
        self.in_turn(id, || {
            let mut kept = self.kept(id)?;
            kept.retain(|k| k.name != name);
            let latest = kept.first().map_or(0, |k| k.kept_at_ms);
            kept.insert(
                0,
                Kept {
                    name: name.to_string(),
                    settings: settings.to_string(),
                    kept_at_ms: now_ms().max(latest + 1),
                },
            );
            write_json(&self.dir(id).join(KEPT), &kept)?;
            Ok(kept)
        })
    }

    /// Let go of settings kept for a take, by when they were kept.
    pub fn unkeep(&self, id: &str, kept_at_ms: u64) -> Result<Vec<Kept>, StoreError> {
        self.checked_dir(id)?;
        self.in_turn(id, || {
            let mut kept = self.kept(id)?;
            kept.retain(|k| k.kept_at_ms != kept_at_ms);
            write_json(&self.dir(id).join(KEPT), &kept)?;
            Ok(kept)
        })
    }

    /// Every stored recording, newest first. An unreadable directory is skipped,
    /// so one bad record cannot empty the list.
    pub fn list(&self) -> Result<Vec<RecordingMeta>, StoreError> {
        let entries = match fs::read_dir(&self.root) {
            Ok(e) => e,
            Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => {
                return Err(StoreError::Io {
                    path: self.root.clone(),
                    source,
                });
            }
        };

        let mut out: Vec<RecordingMeta> = entries
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| is_valid_id(name))
            .filter_map(|id| match self.meta(&id) {
                Ok(m) => Some(m),
                Err(err) => {
                    tracing::warn!("skipping unreadable recording {id}: {err}");
                    None
                }
            })
            .collect();
        out.sort_by(|a, b| {
            b.created_at_ms
                .cmp(&a.created_at_ms)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(out)
    }

    pub fn voiceprint(&self, id: &str) -> Result<Voiceprint, StoreError> {
        self.meta(id)?;
        self.read_json(id, VOICEPRINT)
    }

    pub fn audio(&self, id: &str) -> Result<Vec<u8>, StoreError> {
        let path = self.checked_dir(id)?.join(AUDIO);
        fs::read(&path).map_err(|source| match source.kind() {
            io::ErrorKind::NotFound => StoreError::NotFound(id.to_string()),
            _ => StoreError::Io { path, source },
        })
    }

    pub fn delete(&self, id: &str) -> Result<(), StoreError> {
        let dir = self.checked_dir(id)?;
        self.in_turn(id, || {
            fs::remove_dir_all(&dir).map_err(|source| StoreError::Io { path: dir, source })
        })
    }

    fn dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    /// Resolve a recording directory. Ids come from the URL, so the *shape* is
    /// validated: `../` and absolute paths are simply unknown recordings.
    fn checked_dir(&self, id: &str) -> Result<PathBuf, StoreError> {
        if !is_valid_id(id) {
            return Err(StoreError::NotFound(id.to_string()));
        }
        let dir = self.dir(id);
        if !dir.is_dir() {
            return Err(StoreError::NotFound(id.to_string()));
        }
        Ok(dir)
    }

    fn read_json<T: for<'de> Deserialize<'de>>(
        &self,
        id: &str,
        name: &str,
    ) -> Result<T, StoreError> {
        let path = self.checked_dir(id)?.join(name);
        let bytes = fs::read(&path).map_err(|source| match source.kind() {
            io::ErrorKind::NotFound => StoreError::NotFound(id.to_string()),
            _ => StoreError::Io {
                path: path.clone(),
                source,
            },
        })?;
        serde_json::from_slice(&bytes).map_err(|e| StoreError::Corrupt {
            id: id.to_string(),
            detail: format!("{name}: {e}"),
        })
    }
}

const AUDIO: &str = "audio.wav";
const VOICEPRINT: &str = "voiceprint.json";
const META: &str = "meta.json";
const KEPT: &str = "kept.json";

/// Length of the hex id: 64 bits, so a collision is far less likely than losing
/// the disk.
const ID_LEN: usize = 16;

fn content_id(audio: &[u8]) -> String {
    use std::fmt::Write as _;
    let digest = Sha256::digest(audio);
    digest
        .iter()
        .take(ID_LEN / 2)
        .fold(String::with_capacity(ID_LEN), |mut id, b| {
            // Infallible: writing to a String cannot fail.
            let _ = write!(id, "{b:02x}");
            id
        })
}

fn is_valid_id(id: &str) -> bool {
    id.len() == ID_LEN
        && id
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Writes so far, to tell their temporary files apart.
static WRITES: AtomicU64 = AtomicU64::new(0);

/// Replace `path` in one step, or leave it as it was.
///
/// `fs::write` truncates and then writes, so a reader mid-write sees a corrupt
/// take and a crash leaves it corrupt. Write-then-rename gives a reader the whole
/// old file or the whole new one. The temp is a sibling because `rename` across
/// filesystems fails, and the recordings live on a volume mount.
///
/// ⚠ Atomic per file, not exclusive between processes: two of them editing the
/// same take can lose one update, never tear a file. Within this one,
/// [`Store::in_turn`] keeps writers apart.
fn write(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let io = |path: &Path| {
        let path = path.to_path_buf();
        move |source| StoreError::Io { path, source }
    };
    // Its own name for every write: two writers sharing one took the file from
    // under each other, and a fifth of all reads failed after a schema bump.
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        WRITES.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = path.with_file_name(name);

    fs::write(&tmp, bytes).map_err(io(&tmp))?;
    fs::rename(&tmp, path).map_err(|source| {
        // Best effort: the rename failure is the news.
        let _ = fs::remove_file(&tmp);
        StoreError::Io {
            path: path.to_path_buf(),
            source,
        }
    })
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| StoreError::Corrupt {
        id: path.display().to_string(),
        detail: e.to_string(),
    })?;
    write(path, &bytes)
}
