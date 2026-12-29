use super::{attach_notice, log_follows, missing_model_key};
use runebook_agent::AttachError;

#[test]
fn the_log_follows_while_it_is_near_the_bottom() {
    assert!(log_follows(0., 0.));
    assert!(log_follows(-200., 200.));
    assert!(log_follows(-170., 200.));
    assert!(!log_follows(-100., 200.));
}

#[test]
fn a_missing_openai_key_uses_the_settings_sentence() {
    assert_eq!(
        missing_model_key("openai:gpt-6-luna"),
        "Set the OpenAI key in Settings."
    );
}

#[test]
fn attach_errors_keep_their_sentences() {
    assert_eq!(
        attach_notice(&AttachError::TooLarge {
            name: "big.png".to_string(),
        }),
        "big.png is larger than 8 MiB."
    );
    assert_eq!(
        attach_notice(&AttachError::Unsupported {
            name: "data.bin".to_string(),
        }),
        "data.bin is not a supported file."
    );
    assert_eq!(
        attach_notice(&AttachError::NotUtf8 {
            name: "note.txt".to_string(),
        }),
        "note.txt is not UTF-8 text."
    );
    assert_eq!(
        attach_notice(&AttachError::Read {
            name: "note.txt".to_string(),
        }),
        "Cannot read note.txt."
    );
}
