use super::*;

#[test]
fn a_saved_key_in_a_research_error_is_redacted() {
    let text = redact_research(
        "request failed sk-saved-key-value".to_string(),
        &["sk-saved-key-value".to_string()],
    );
    assert!(!text.contains("sk-saved-key-value"));
    assert!(text.contains("[redacted]"));
}

#[test]
fn card_phase_is_the_node_while_the_job_runs() {
    let run = Investigation::start(
        NoteId::parse("research").expect("id"),
        String::new(),
        Vec::new(),
    );
    run.set_phase(ResearchNode::Search);
    let job = Job {
        run,
        started: None,
        running: true,
    };
    assert_eq!(card_phase(&job), "Searching");
    let waiting = Job {
        running: false,
        ..job
    };
    assert_eq!(card_phase(&waiting), "Waiting");
}
