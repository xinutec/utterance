//! The recording store, over its public surface.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use utterance::store::{RecordingMeta, Role, Store, StoreError};
use utterance_analysis::resample::ANALYSIS_RATE;
use utterance_analysis::voiceprint::{Source, Voiceprint};

/// A store in a throwaway directory that removes itself when the test ends.
struct TempStore {
    store: Store,
    root: PathBuf,
}

impl TempStore {
    fn open() -> Self {
        // Unique per process and per call, so parallel test threads never share.
        static N: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "utterance-store-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        Self {
            store: Store::open(&root).expect("open store"),
            root,
        }
    }

    fn path(&self) -> &Path {
        &self.root
    }
}

impl std::ops::Deref for TempStore {
    type Target = Store;
    fn deref(&self) -> &Store {
        &self.store
    }
}

impl Drop for TempStore {
    fn drop(&mut self) {
        // Best-effort: a test that already failed should report its own reason,
        // not a cleanup error on top.
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn a_voiceprint() -> Voiceprint {
    let samples: Vec<f32> = (0..ANALYSIS_RATE as usize)
        .map(|i| (2.0 * std::f32::consts::PI * 140.0 * i as f32 / ANALYSIS_RATE as f32).sin())
        .collect();
    utterance_analysis::analyse(
        &samples,
        Source {
            sample_rate_hz: ANALYSIS_RATE,
            channels: 1,
            duration_s: 1.0,
            peak: 1.0,
            clipped_fraction: 0.0,
        },
    )
}

/// Real WAV bytes, so a record can be re-analysed from its audio.
fn wav(secs: f32) -> Vec<u8> {
    let n = (ANALYSIS_RATE as f32 * secs) as usize;
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: ANALYSIS_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut w = hound::WavWriter::new(&mut buf, spec).expect("wav writer");
        for i in 0..n {
            let t = i as f32 / ANALYSIS_RATE as f32;
            let v = (2.0 * std::f32::consts::PI * 140.0 * t).sin() * 0.5;
            w.write_sample((v * 32_767.0) as i16).expect("write sample");
        }
        w.finalize().expect("finalize");
    }
    buf.into_inner()
}

/// Leave a take as an older analyser would have: metadata without what was added
/// since, beside a voiceprint this one cannot read.
fn age(store: &TempStore, id: &str) {
    let dir = store.path().join(id);
    let path = dir.join("meta.json");
    let mut meta: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let fields = meta.as_object_mut().unwrap();
    fields.remove("schemaVersion");
    fields.remove("sketch");
    fs::write(&path, meta.to_string()).unwrap();
    fs::write(dir.join("voiceprint.json"), r#"{"schemaVersion":1}"#).unwrap();
}

#[test]
fn a_take_from_an_older_analyser_is_analysed_again() {
    // The whole reason bumping SCHEMA_VERSION is cheap: the audio is the source
    // of truth and analysis is deterministic, so an out-of-date voiceprint is a
    // stale cache, not lost data.
    //
    // What the audio does not say must survive: the name, the place in the list,
    // and the role, without which a bump would dissolve the speaker for a reason
    // nothing reports.
    let store = TempStore::open();
    let before = store
        .put(&wav(1.0), "vowel-ah", &a_voiceprint(), Role::Calibration)
        .unwrap();
    age(&store, &before.id);

    let after = store.meta(&before.id).unwrap();
    assert_eq!(
        (after.label, after.created_at_ms, after.role),
        (before.label, before.created_at_ms, before.role)
    );
    let voiceprint = store.voiceprint(&before.id).unwrap();
    assert_eq!(voiceprint.schema_version, a_voiceprint().schema_version);
    assert!(voiceprint.frame.count > 0);
}

#[test]
fn what_was_added_to_the_metadata_since_is_read_from_the_voiceprint() {
    // Which is there already: nobody waits for every take they have to be analysed again.
    let store = TempStore::open();
    let before = store
        .put(&wav(1.0), "take", &a_voiceprint(), Role::Material)
        .unwrap();
    let dir = store.path().join(&before.id);
    let path = dir.join("meta.json");
    let mut meta: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    meta.as_object_mut().unwrap().remove("voice");
    fs::write(&path, meta.to_string()).unwrap();
    fs::remove_file(dir.join("audio.wav")).unwrap();
    assert_eq!(store.meta(&before.id).unwrap(), before);
}

#[test]
fn everybody_asking_at_once_after_an_upgrade_gets_an_answer() {
    // Writers shared one temporary name and took it from under each other: 53 of
    // 240 reads failed.
    let store = TempStore::open();
    let ids: Vec<String> = [1.0, 1.1, 1.2]
        .iter()
        .map(|s| {
            store
                .put(&wav(*s), "take", &a_voiceprint(), Role::Material)
                .unwrap()
                .id
        })
        .collect();
    for _ in 0..5 {
        for id in &ids {
            age(&store, id);
        }
        std::thread::scope(|scope| {
            for i in 0..12 {
                let (store, id) = (&store, &ids[i % ids.len()]);
                scope.spawn(move || {
                    store.voiceprint(id).expect("a voiceprint");
                    assert_eq!(store.list().expect("a list").len(), 3);
                });
            }
        });
    }
    // Nothing half-written is left behind.
    for id in &ids {
        let names = fs::read_dir(store.path().join(id)).unwrap();
        assert!(names.map(|e| e.unwrap().file_name()).all(|n| {
            let name = n.to_string_lossy();
            name.rsplit_once('.').is_none_or(|(_, ext)| ext != "tmp")
        }));
    }
}

#[test]
fn stores_and_reads_back_a_recording() {
    let store = TempStore::open();
    let stored = a_voiceprint();
    let meta = store
        .put(b"fake audio", "  brother, take 1 ", &stored, Role::Material)
        .unwrap();
    assert_eq!(store.audio(&meta.id).unwrap(), b"fake audio");
    assert_eq!(meta.label, "brother, take 1");
    assert_eq!(store.meta(&meta.id).unwrap(), meta);
    let read = store.voiceprint(&meta.id).unwrap();
    assert_eq!(read.frame.count, stored.frame.count);
    // The metadata is a summary of it.
    assert_eq!(meta.duration_s, stored.source.duration_s);
    assert_eq!(meta.voiced_fraction, stored.pitch.voiced_fraction());
    assert_eq!(meta.onset_count, stored.events.onset_frames.len());
}

#[test]
fn a_take_with_no_name_is_called_by_its_id() {
    let store = TempStore::open();
    let meta = store
        .put(b"audio", "   ", &a_voiceprint(), Role::Material)
        .unwrap();
    assert_eq!(meta.label, meta.id);
}

#[test]
fn the_same_audio_again_is_the_recording_already_there() {
    // A file picked twice lost its name and, silently, the speaker a vowel.
    let store = TempStore::open();
    let put = |label: &str, role| -> RecordingMeta {
        store.put(&wav(1.0), label, &a_voiceprint(), role).unwrap()
    };
    let first = put("vowel-ah", Role::Calibration);
    assert_eq!(put("download (3).wav", Role::Material), first);
    assert_eq!(store.list().unwrap(), [first]);

    // Offered as calibration it becomes that, which is how a take is recorded for
    // a step it was already sung for.
    let other = store
        .put(&wav(1.5), "a song", &a_voiceprint(), Role::Material)
        .unwrap();
    let now = store
        .put(&wav(1.5), "vowel-ee", &a_voiceprint(), Role::Calibration)
        .unwrap();
    assert_eq!(
        (now.label.as_str(), now.role),
        ("vowel-ee", Role::Calibration)
    );
    assert_eq!(now.created_at_ms, other.created_at_ms);
}

#[test]
fn different_audio_is_a_different_recording() {
    let store = TempStore::open();
    for audio in [b"one", b"two"] {
        store
            .put(audio, "a", &a_voiceprint(), Role::Material)
            .unwrap();
    }
    assert_eq!(store.list().unwrap().len(), 2);
}

#[test]
fn listing_is_newest_first_and_survives_what_it_cannot_read() {
    let store = TempStore::open();
    let mut ids = Vec::new();
    for audio in [b"first", b"other"] {
        let meta = store
            .put(audio, "take", &a_voiceprint(), Role::Material)
            .unwrap();
        ids.insert(0, meta.id);
        // Two in one millisecond would tie.
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    // A damaged record whose audio is no help, and something that is no record.
    let broken = store.path().join("0123456789abcdef");
    fs::create_dir_all(&broken).unwrap();
    fs::write(broken.join("meta.json"), "{").unwrap();
    fs::write(store.path().join(".DS_Store"), "").unwrap();
    let listed: Vec<String> = store.list().unwrap().into_iter().map(|m| m.id).collect();
    assert_eq!(listed, ids);

    // The supported way to start over is deleting data/.
    fs::remove_dir_all(store.path()).unwrap();
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn a_deleted_recording_is_gone() {
    let store = TempStore::open();
    let id = store
        .put(b"audio", "x", &a_voiceprint(), Role::Material)
        .unwrap()
        .id;
    store.delete(&id).unwrap();
    assert!(matches!(store.meta(&id), Err(StoreError::NotFound(_))));
}

#[test]
fn ids_that_are_not_ours_are_not_found_rather_than_resolved() {
    // Ids arrive from the URL path. Validating the shape means `../` is rejected
    // as an unknown recording instead of reaching the filesystem at all.
    let store = TempStore::open();
    for id in [
        "0123456789abcdef",
        "../../etc/passwd",
        "/etc/passwd",
        "..",
        "0123456789ABCDEF",
        "short",
        "",
    ] {
        assert!(
            matches!(store.meta(id), Err(StoreError::NotFound(_))),
            "{id:?}"
        );
        assert!(
            matches!(store.audio(id), Err(StoreError::NotFound(_))),
            "{id:?}"
        );
        assert!(
            matches!(store.keep(id, "a", ""), Err(StoreError::NotFound(_))),
            "{id:?}"
        );
    }
}

#[test]
fn a_take_is_replaced_in_one_step() {
    // A rename replaces the directory entry, so the file is a different inode
    // afterwards; truncating and writing keeps it, and a reader in between sees a
    // corrupt take.
    use std::os::unix::fs::MetadataExt;

    let store = TempStore::open();
    let id = store
        .put(&wav(1.0), "first", &a_voiceprint(), Role::Material)
        .unwrap()
        .id;
    let inode = || {
        let path = store.path().join(&id).join("meta.json");
        fs::metadata(path).unwrap().ino()
    };
    let before = inode();
    store.amend(&id, Some("second"), None).unwrap();
    assert_ne!(before, inode());
}

#[test]
fn writers_to_one_take_do_not_undo_each_other() {
    let store = TempStore::open();
    let id = store
        .put(&wav(1.0), "take", &a_voiceprint(), Role::Material)
        .unwrap()
        .id;
    std::thread::scope(|scope| {
        for i in 0..20 {
            let (store, id) = (&store, &id);
            scope.spawn(move || store.keep(id, &format!("setting {i}"), "").unwrap());
        }
    });
    let kept = store.kept(&id).unwrap();
    assert_eq!(kept.len(), 20);
    // When it was kept is also which it is.
    assert!(kept.windows(2).all(|w| w[0].kept_at_ms > w[1].kept_at_ms));
}
