use super::{
    HeldAudio, SpeechEnd, audio_notices, batch_ranges, review_block, second_label, section,
    speech_notices, speech_section,
};

#[test]
fn frames_split_into_batches_of_eight() {
    assert_eq!(runebook_agent::MAX_FILES, 8);
    assert!(batch_ranges(0).is_empty());
    assert_eq!(batch_ranges(8), vec![0..8]);
    assert_eq!(batch_ranges(9), vec![0..8, 8..9]);
    let all = batch_ranges(180);
    assert_eq!(all.len(), 23);
    assert_eq!(all[0], 0..8);
    assert_eq!(all[22], 176..180);
}

#[test]
fn second_labels_use_a_clock() {
    assert_eq!(second_label(0), "0:00");
    assert_eq!(second_label(61), "1:01");
    assert_eq!(second_label(3_600), "1:00:00");
}

#[test]
fn speech_and_review_sections_keep_their_headings() {
    let speech = speech_section(&SpeechEnd::Text {
        text: "  hello  ".to_string(),
        truncated: false,
    })
    .expect("speech");
    assert_eq!(speech, "## Speech\n\nhello");
    assert!(speech_section(&SpeechEnd::Empty).is_none());
    let review = review_block("- 0:00 The editor is open.", "A short edit.");
    assert!(review.starts_with("## Timeline\n\n- 0:00 The editor is open."));
    assert!(review.contains("## Summary\n\nA short edit."));
    assert!(review_block("", "").is_empty());
    assert_eq!(
        review_block("- 0:00 The editor is open.", ""),
        "## Timeline\n\n- 0:00 The editor is open."
    );
    assert!(section("sight.speech", "   ").is_none());
}

#[test]
fn an_empty_microphone_uses_the_no_speech_notice() {
    assert_eq!(
        audio_notices(&HeldAudio::Empty),
        vec!["The recording had no speech".to_string()]
    );
    assert_eq!(
        speech_notices(&SpeechEnd::Text {
            text: "hello".to_string(),
            truncated: true,
        }),
        vec!["The recording was shortened to fit the transcription limit".to_string()]
    );
}
