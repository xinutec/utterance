//! What can be taken away: the piece as it was heard, and the same in parts.

mod common;

use axum::http::StatusCode;
use common::{Reply, TestApp, talking};
use utterance::zip::Zip;
use utterance_analysis::wav::decode;

/// The files in an archive, by what the list at its end says, as any program reads one.
fn unpacked(zip: &[u8]) -> Vec<(String, Vec<u8>)> {
    let number = |at: usize, bytes: usize| -> usize {
        let of = zip[at..at + bytes].iter().rev();
        of.fold(0, |sum, byte| (sum << 8) | usize::from(*byte))
    };
    let end = zip.len() - 22;
    assert_eq!(number(end, 4), 0x0605_4b50);
    let (count, listed, mut at) = (
        number(end + 10, 2),
        number(end + 12, 4),
        number(end + 16, 4),
    );
    assert_eq!(at + listed, end);
    let mut files = Vec::new();
    for _ in 0..count {
        assert_eq!(number(at, 4), 0x0201_4b50);
        let (size, named, begins) = (number(at + 24, 4), number(at + 28, 2), number(at + 42, 4));
        assert_eq!(number(at + 20, 4), size, "stored as it is");
        let name = zip[at + 46..at + 46 + named].to_vec();
        // The same name before the file itself, and what it sums up to after it.
        assert_eq!(number(begins, 4), 0x0403_4b50);
        assert_eq!(zip[begins + 30..begins + 30 + named], name);
        let from = begins + 30 + named;
        assert_eq!(number(from + size + 4, 4), number(at + 16, 4));
        files.push((
            String::from_utf8(name).unwrap(),
            zip[from..from + size].to_vec(),
        ));
        at += 46 + named;
    }
    assert_eq!(at, end);
    files
}

/// Both ears of a file, or the only one twice.
fn ears(wav: &[u8]) -> [Vec<f32>; 2] {
    let heard = decode(wav).expect("a wav");
    assert_eq!(heard.sample_rate, 44_100);
    let ears = usize::from(heard.channels);
    [0, ears - 1].map(|ear| {
        heard
            .samples
            .iter()
            .skip(ear)
            .step_by(ears)
            .copied()
            .collect()
    })
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt()
}

fn saved_as(reply: &Reply) -> &str {
    let said = reply.header("content-disposition");
    let name = said.split("filename=\"").nth(1).expect("a name");
    name.split('"').next().unwrap()
}

#[test]
fn a_file_is_checked_by_what_everybody_checks_it_by() {
    // The sum that every description of CRC-32 gives for these nine digits.
    let mut zip = Zip::default();
    zip.file("digits");
    zip.more(b"12345".to_vec());
    zip.more(b"6789".to_vec());
    assert_eq!(zip.done()[4..8], 0xcbf4_3926u32.to_le_bytes());
}

#[tokio::test]
async fn a_piece_is_saved_as_it_was_heard_with_the_voice_in_it() {
    let (app, id) = TestApp::singing().await;
    let base = format!("/api/recordings/{id}");
    let render = |more: &str| format!("{base}/render?mapping=tonnetz{more}");
    let music = app.get(&render("")).await;
    let voice = app.get(&render("&blend=1")).await;
    let both = app.get(&render("&blend=0.5")).await;
    assert_eq!(saved_as(&both), "vowel-ah (utterance).wav");
    let recording = app.get(&format!("{base}/sound")).await;
    let [music, voice, both, recording] =
        [music, voice, both, recording].map(|reply| ears(&reply.body)[0].clone());
    // With nothing of the music in it, it is the recording, louder or softer.
    let (from, to) = (4_410, recording.len() - 4_410);
    let gain = rms(&voice[from..to]) / rms(&recording[from..to]);
    for (told, was) in voice[from..to].iter().zip(&recording[from..to]) {
        assert!((told - gain * was).abs() < 0.01, "{told} and {was}");
    }
    assert!(
        (rms(&voice) / rms(&music)).log10().abs() < 0.3,
        "about as loud"
    );
    // And in the middle both, each with half the power.
    for ((both, music), voice) in both.iter().zip(&music).zip(&voice) {
        let wanted = (music + voice) * std::f32::consts::FRAC_1_SQRT_2;
        assert!((both - wanted).abs() < 0.001, "{both} and not {wanted}");
    }
}

#[tokio::test]
async fn the_parts_laid_side_by_side_are_the_piece() {
    let (app, id) = TestApp::singing().await;
    let other = app.take("a/b-hum.wav", "material", talking(4.0)).await;
    let over = format!("take={other}&mapping=notes&beat=1&level=0.6&at=0.25");
    let over: String = url::form_urlencoded::byte_serialize(over.as_bytes()).collect();
    let asked = format!("mapping=tonnetz&beat=1&pace=0.9&part={over}");
    let whole = app
        .get(&format!("/api/recordings/{id}/render?{asked}"))
        .await;
    let reply = app
        .get(&format!("/api/recordings/{id}/parts?{asked}"))
        .await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.header("content-length"), reply.body.len().to_string());
    let name = saved_as(&reply);
    assert!(
        name.starts_with("vowel-ah (utterance ") && name.ends_with(" bpm).zip"),
        "{name}"
    );

    let files = unpacked(&reply.body);
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "1 vowel-ah.wav",
            "1 vowel-ah, voice.wav",
            "2 a-b-hum.wav",
            "2 a-b-hum, voice.wav"
        ]
    );
    let whole = ears(&whole.body);
    let tracks: Vec<[Vec<f32>; 2]> = files.iter().map(|(_, wav)| ears(wav)).collect();
    for track in &tracks {
        assert_eq!(track[0].len(), whole[0].len());
        assert!(rms(&track[0]) > 0.003);
    }
    for ear in [0, 1] {
        for (i, sum) in whole[ear].iter().enumerate().step_by(7) {
            let parts = tracks[0][ear][i] + tracks[2][ear][i];
            assert!((parts - sum).abs() < 0.001, "{parts} and not {sum} at {i}");
        }
    }
}

#[tokio::test]
async fn a_part_that_is_muted_is_not_among_them() {
    let (app, id) = TestApp::singing().await;
    let over: String = url::form_urlencoded::byte_serialize(
        format!("take={id}&mapping=notes&muted=true").as_bytes(),
    )
    .collect();
    let asked = format!("/api/recordings/{id}/parts?mapping=field&part={over}");
    let files = unpacked(&app.get(&asked).await.body);
    assert_eq!(files.len(), 2);
}
