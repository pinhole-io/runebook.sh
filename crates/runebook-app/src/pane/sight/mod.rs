//! Speech and frame review after a Sight recording stops.
//!
//! The microphone audio goes to Groq. The frames go to the Archivist model.
//! This module does not write a wav, and it does not keep the frames.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use gpui_kit::Context;
use runebook::NoteId;
use superglue::openai::{ChatMessage, ContentPart, ImageUrl, MessageContent};
use superglue::providers::ProviderId;
use superglue::{CallOptions, Client};

use super::{Capture, EditorPane, Root, SightVoice};
use crate::archivist::ModelAccess;
use crate::capture::{
    self, ScreenCapture, SpeechRequest, VoiceClip, VoiceOutcome, end_voice, transcribe_clip,
};
use crate::locale;
use crate::playback;

mod notice;

use notice::{
    apply_notices, audio_notices, describe, idle, push_review_notices, review_block, runtime,
    short_notice, speech_notices, speech_section,
};
#[cfg(test)]
use notice::{batch_ranges, second_label, section};

const REPLY_LIMIT: usize = 4_000;
const SPEECH_LIMIT: usize = 8_000;

const REVIEW_PROMPT: &str = "\
You describe a screen recording for a note.
The user message is either a set of frames or a timeline.
Write Markdown.
Do not wrap the reply in a code fence.
Do not invent names or events.
";

/// What the microphone produced when the screen capture stopped.
enum HeldAudio {
    Clip(VoiceClip),
    Empty,
    Failed(String),
    Skipped(SkippedVoice),
}

enum SkippedVoice {
    NoKey,
    Failed,
}

enum SpeechEnd {
    Text { text: String, truncated: bool },
    Empty,
    Failed(String),
}

enum Next {
    Stop,
    Transcribe,
    Frames,
}

enum ReviewEnd {
    Done(FrameReview),
    NoKey,
    NoFrames,
}

struct FrameReview {
    timeline: String,
    summary: String,
    error: Option<String>,
}

struct Reviewed {
    end: ReviewEnd,
    shortened: bool,
}

/// One stopped Sight recording, ready for speech and frame review.
pub(super) struct SightJob {
    pub(super) video: ScreenCapture,
    pub(super) voice: SightVoice,
    pub(super) path: PathBuf,
    pub(super) file_name: String,
    pub(super) note_id: Option<NoteId>,
    pub(super) speech: SpeechRequest,
    pub(super) groq: Option<String>,
    pub(super) access: Option<ModelAccess>,
}

/// Notice shown while the screen capture is still running.
pub(super) fn voice_notice(voice: &SightVoice) -> Option<String> {
    match voice {
        SightVoice::Live(_) => None,
        SightVoice::NoKey => Some(locale::text("notice.sight_no_groq").to_string()),
        SightVoice::Failed => Some(locale::text("notice.sight_no_mic").to_string()),
    }
}

/// Stop the video and the microphone, then write the note.
pub(super) fn follow(job: SightJob, cx: &mut Context<Root>) {
    cx.spawn(async move |this, cx| {
        let SightJob {
            video,
            voice,
            path,
            file_name,
            note_id,
            speech,
            groq,
            access,
        } = job;
        let video_job = cx.background_executor().spawn(async move { video.stop() });
        let voice_job = cx
            .background_executor()
            .spawn(async move { take_audio(voice) });
        let video_end = video_job.await;
        let audio = voice_job.await;

        let Some(note_id) = note_id else {
            let _ = this.update(cx, |root, cx| {
                if let Some(pane) = root.pane.as_mut() {
                    idle(pane, &[locale::text("notice.recording_gone").to_string()]);
                }
                cx.notify();
            });
            return;
        };

        let mut notices = Vec::new();
        if let Err(err) = &video_end {
            notices.push(capture::notice(err));
        }
        let has_clip = matches!(audio, HeldAudio::Clip(_));
        if !has_clip {
            notices.extend(audio_notices(&audio));
        }
        let video_ok = video_end.is_ok();
        let id = note_id.clone();
        let stepped = this
            .update_in(cx, |root, window, cx| {
                let mut dirty = false;
                let stepped = 'step: {
                    let Some(pane) = root.pane.as_mut() else {
                        break 'step (Next::Stop, notices);
                    };
                    if video_ok {
                        let link = capture::markdown_link("screen recording", &file_name);
                        match pane.deliver_block(&id, &link, window, cx) {
                            Ok(wrote) => dirty = wrote,
                            Err(err) => {
                                notices.push(err);
                                idle(pane, &notices);
                                cx.notify();
                                break 'step (Next::Stop, notices);
                            }
                        }
                    }
                    if !has_clip && !video_ok {
                        idle(pane, &notices);
                        cx.notify();
                        break 'step (Next::Stop, notices);
                    }
                    pane.capture = if has_clip {
                        Capture::Transcribing
                    } else {
                        Capture::Reviewing
                    };
                    apply_notices(pane, &notices);
                    cx.notify();
                    let next = if has_clip {
                        Next::Transcribe
                    } else {
                        Next::Frames
                    };
                    (next, notices)
                };
                if dirty {
                    root.schedule_autosave(cx);
                }
                stepped
            })
            .ok()
            .unwrap_or((Next::Stop, Vec::new()));
        let (next, mut notices) = stepped;
        if matches!(next, Next::Stop) {
            return;
        }

        let speech_text = if matches!(next, Next::Transcribe) {
            let clip = match audio {
                HeldAudio::Clip(clip) => clip,
                _ => {
                    let _ = this.update(cx, |root, cx| {
                        if let Some(pane) = root.pane.as_mut() {
                            idle(pane, &notices);
                        }
                        cx.notify();
                    });
                    return;
                }
            };
            let key = groq.unwrap_or_default();
            let outcome = cx
                .background_executor()
                .spawn(async move { transcribe_clip(clip, key, speech) })
                .await;
            let speech_end = speech_from(outcome);
            let speech_text = match &speech_end {
                SpeechEnd::Text { text, .. } => text.clone(),
                _ => String::new(),
            };
            let block = speech_section(&speech_end);
            notices.extend(speech_notices(&speech_end));
            let id = note_id.clone();
            let continued = this
                .update_in(cx, |root, window, cx| {
                    let mut dirty = false;
                    let stepped = 'step: {
                        let Some(pane) = root.pane.as_mut() else {
                            break 'step (false, notices);
                        };
                        if let Some(block) = block {
                            match pane.deliver_block(&id, &block, window, cx) {
                                Ok(wrote) => dirty = wrote,
                                Err(err) => {
                                    notices.push(err);
                                    idle(pane, &notices);
                                    cx.notify();
                                    break 'step (false, notices);
                                }
                            }
                        }
                        if video_ok {
                            pane.capture = Capture::Reviewing;
                            apply_notices(pane, &notices);
                            cx.notify();
                            (true, notices)
                        } else {
                            idle(pane, &notices);
                            cx.notify();
                            (false, notices)
                        }
                    };
                    if dirty {
                        root.schedule_autosave(cx);
                    }
                    stepped
                })
                .ok()
                .unwrap_or((false, Vec::new()));
            let (continued, next_notices) = continued;
            notices = next_notices;
            if !continued {
                return;
            }
            speech_text
        } else {
            drop(audio);
            drop(speech);
            drop(groq);
            String::new()
        };

        let reviewed = match access {
            None => {
                drop(path);
                drop(speech_text);
                Reviewed {
                    end: ReviewEnd::NoKey,
                    shortened: false,
                }
            }
            Some(access) => {
                let sampled = cx
                    .background_executor()
                    .spawn(async move { playback::sample_each_second(&path) })
                    .await;
                let shortened = sampled.shortened;
                let end = if sampled.frames.is_empty() {
                    drop(speech_text);
                    ReviewEnd::NoFrames
                } else {
                    let frames = sampled.frames;
                    match runtime()
                        .spawn(async move { describe(access, frames, speech_text).await })
                        .await
                    {
                        Ok(review) => ReviewEnd::Done(review),
                        Err(_) => ReviewEnd::Done(FrameReview {
                            timeline: String::new(),
                            summary: String::new(),
                            error: Some(locale::text("notice.review_failed").to_string()),
                        }),
                    }
                };
                Reviewed { end, shortened }
            }
        };

        let id = note_id;
        let _ = this.update_in(cx, |root, window, cx| {
            let mut dirty = false;
            {
                let Some(pane) = root.pane.as_mut() else {
                    return;
                };
                if reviewed.shortened {
                    notices.push(short_notice());
                }
                push_review_notices(pane, &mut notices, &reviewed.end);
                if let ReviewEnd::Done(review) = &reviewed.end {
                    let block = review_block(&review.timeline, &review.summary);
                    if !block.is_empty() {
                        match pane.deliver_block(&id, &block, window, cx) {
                            Ok(wrote) => dirty = wrote,
                            Err(err) => {
                                notices.push(err);
                                idle(pane, &notices);
                                cx.notify();
                                return;
                            }
                        }
                    }
                }
                idle(pane, &notices);
                cx.notify();
            }
            if dirty {
                root.schedule_autosave(cx);
            }
        });
    })
    .detach();
}

fn take_audio(voice: SightVoice) -> HeldAudio {
    match voice {
        SightVoice::NoKey => HeldAudio::Skipped(SkippedVoice::NoKey),
        SightVoice::Failed => HeldAudio::Skipped(SkippedVoice::Failed),
        SightVoice::Live(capture) => match end_voice(capture) {
            Ok(clip) => HeldAudio::Clip(clip),
            Err(capture::VoiceError::MicEmpty) => HeldAudio::Empty,
            Err(err) => HeldAudio::Failed(capture::voice_notice(&err)),
        },
    }
}

fn speech_from(outcome: Result<VoiceOutcome, capture::VoiceError>) -> SpeechEnd {
    match outcome {
        Ok(outcome) if outcome.text.trim().is_empty() => SpeechEnd::Empty,
        Ok(outcome) => SpeechEnd::Text {
            text: outcome.text,
            truncated: outcome.truncated,
        },
        Err(err) => SpeechEnd::Failed(capture::voice_notice(&err)),
    }
}

#[cfg(test)]
mod tests;
