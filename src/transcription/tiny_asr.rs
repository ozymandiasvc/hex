//! TinyASR (`vendor/tinyasr`): Telegram's small int4 recognizer, on the CPU.
//!
//! It transcribes whole clips in one language it is told. Told the wrong one
//! it tends to write nothing, so a selection always names a language.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use color_eyre::eyre::{Result, eyre};
use tinyasr::{DEFAULT_BEAM, Files, Models, Transcription, Word};

use crate::app_settings::TranscriptionDevice;
use crate::transcription::SpeechBackend;
use crate::transcription::model_bundle::ModelBundle;
use crate::transcription::models::{TranscriptionSelection, validate};
use crate::transcription::transcript::{Transcript, TranscriptSegment};

const RECOGNIZER: &str = "en-es-it-pt.tzf";
const VOICE_DETECTOR: &str = "silero_vad.onnx";

pub struct TinyAsrTranscriber {
    models: Models,
    pub(super) selection: TranscriptionSelection,
    /// The device setting it loaded for; it runs on the CPU whatever it says.
    pub(super) preference: TranscriptionDevice,
    pub(super) device_label: String,
    pub(super) backend: SpeechBackend,
}

impl TinyAsrTranscriber {
    pub(super) fn load(
        selection: &TranscriptionSelection,
        bundle: &ModelBundle,
        preference: TranscriptionDevice,
        canceled: &AtomicBool,
    ) -> Result<Self> {
        let check_canceled = || {
            if canceled.load(Ordering::Acquire) {
                return Err(eyre!("model load was canceled"));
            }
            Ok(())
        };
        check_canceled()?;
        let definition = validate(selection)?;
        if !bundle.is_installed() {
            return Err(eyre!(
                "{} is not installed; run `hex model install {}`",
                definition.name,
                selection.model.as_str()
            ));
        }
        let started = Instant::now();
        let directory = bundle.directory()?;
        let detector = std::fs::read(directory.join(VOICE_DETECTOR))?;
        let recognizer = std::fs::read(directory.join(RECOGNIZER))?;
        check_canceled()?;
        let models = Models::load(Files {
            asr: &recognizer,
            vad: &detector,
        })
        .map_err(|error| eyre!("could not load {}: {error}", definition.name))?;
        check_canceled()?;
        tracing::info!(
            backend = "cpu",
            load_ms = started.elapsed().as_millis(),
            "loaded TinyASR"
        );
        Ok(Self {
            models,
            selection: selection.clone(),
            preference,
            device_label: "CPU (cpu)".into(),
            backend: SpeechBackend {
                kind: "cpu".into(),
                device: "CPU".into(),
                crash_fallback: false,
            },
        })
    }

    /// `samples` (16 kHz mono) in the selected language, with its own word
    /// times; empty when its voice detector hears no speech.
    pub(super) fn transcript(&self, samples: &[f32]) -> Result<Transcript> {
        self.transcript_in(samples, &self.selection.language)
    }

    /// [`Self::transcript`] in `language`, or in the selected one when this
    /// model doesn't have it.
    pub(super) fn transcript_in(&self, samples: &[f32], language: &str) -> Result<Transcript> {
        let language = if self.models.langs().contains(&language) {
            language
        } else {
            &self.selection.language
        };
        let mut run = Transcription::new(&self.models, language, DEFAULT_BEAM)
            .map_err(|error| eyre!("transcription failed: {error}"))?;
        run.push(samples);
        run.finish();
        Ok(assemble(run))
    }
}

/// One segment per piece the recognizer cut at a pause.
fn assemble(pieces: impl Iterator<Item = Vec<Word>>) -> Transcript {
    let ms = |seconds: f32| (f64::from(seconds) * 1_000.0).round() as i64;
    let mut transcript = Transcript::default();
    let mut pieces = pieces.peekable();
    while let Some(mut words) = pieces.next() {
        if pieces.peek().is_none()
            && let Some(last) = words.last_mut()
        {
            close_sentence(&mut last.text);
        }
        let mut text = String::new();
        for word in &words {
            if !text.is_empty() && !word.join {
                text.push(' ');
            }
            text.push_str(word.text.trim());
        }
        let (Some(first), Some(last)) = (words.first(), words.last()) else {
            continue;
        };
        if !transcript.text.is_empty() {
            transcript.text.push(' ');
        }
        transcript.text.push_str(&text);
        transcript.segments.push(TranscriptSegment {
            start_ms: ms(first.start),
            end_ms: ms(last.end),
            text,
        });
        transcript
            .words
            .extend(words.into_iter().map(|word| TranscriptSegment {
                start_ms: ms(word.start),
                end_ms: ms(word.end),
                text: word.text.trim().to_owned(),
            }));
    }
    transcript
}

/// TinyASR ends a clip with "..." when it thinks the speaker had more to say.
/// Whoever let go of the shortcut was done, so it becomes a full stop.
fn close_sentence(last_word: &mut String) {
    if let Some(word) = last_word.strip_suffix("...") {
        *last_word = format!("{word}.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, start: f32, end: f32) -> Word {
        Word {
            text: text.into(),
            start,
            end,
            join: false,
        }
    }

    #[test]
    fn pieces_become_segments_with_word_times_and_one_text() {
        let transcript = assemble(
            [
                vec![word("Hola,", 0.5, 0.9), word("Fede...", 1.0, 1.42)],
                vec![],
                vec![word("¿Qué", 2.0, 2.2), word("tal?", 2.2, 2.6)],
            ]
            .into_iter(),
        );
        assert_eq!(transcript.text, "Hola, Fede... ¿Qué tal?");
        let spans: Vec<_> = transcript
            .segments
            .iter()
            .map(|segment| (segment.start_ms, segment.end_ms, segment.text.as_str()))
            .collect();
        assert_eq!(
            spans,
            [(500, 1_420, "Hola, Fede..."), (2_000, 2_600, "¿Qué tal?")]
        );
        assert_eq!(transcript.words.len(), 4);
        assert_eq!(transcript.words[1].start_ms, 1_000);
    }

    #[test]
    fn a_clip_cut_after_its_last_word_ends_with_a_full_stop() {
        let text = |last: &str| assemble([vec![word(last, 0.0, 1.0)]].into_iter()).text;
        assert_eq!(text("bombillas..."), "bombillas.");
        assert_eq!(text("bombillas."), "bombillas.");
        assert_eq!(text("bombillas?"), "bombillas?");
        assert_eq!(text("bombillas"), "bombillas");
    }

    #[test]
    fn silence_gives_an_empty_transcript() {
        assert_eq!(assemble(std::iter::empty()).text, "");
    }
}
