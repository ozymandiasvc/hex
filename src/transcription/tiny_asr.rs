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
/// Silence [`retry_unwritten`] puts before a clip (0.3 s), and the beam it
/// searches with: the pair that rescued the most empty clips.
const RETRY_LEAD_MS: i64 = 300;
const RETRY_BEAM: usize = 1;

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

    /// One piece of a dictation cut at a pause. It keeps the "..." that says
    /// the speaker went on; [`settle_pauses`] resolves it once all are in.
    pub(super) fn piece(&self, samples: &[f32]) -> Result<Transcript> {
        self.run(samples, &self.selection.language)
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
        self.run(samples, language).map(closed)
    }

    fn run(&self, samples: &[f32], language: &str) -> Result<Transcript> {
        let first = self.decode(samples, language, DEFAULT_BEAM)?;
        retry_unwritten(first, || self.decode_led_in(samples, language))
    }

    /// `samples` once more, the way [`retry_unwritten`] wants them.
    fn decode_led_in(&self, samples: &[f32], language: &str) -> Result<Transcript> {
        let mut led_in = vec![0.0; RETRY_LEAD_MS as usize * 16];
        led_in.extend_from_slice(samples);
        self.decode(&led_in, language, RETRY_BEAM)
            .map(|decoded| decoded.transcript)
    }

    fn decode(&self, samples: &[f32], language: &str, beam: usize) -> Result<Decoded> {
        let mut run = Transcription::new(&self.models, language, beam)
            .map_err(|error| eyre!("transcription failed: {error}"))?;
        run.push(samples);
        run.finish();
        let transcript = assemble(&mut run);
        Ok(Decoded {
            transcript,
            heard_speech: run.position() > 0.0,
        })
    }
}

struct Decoded {
    transcript: Transcript,
    /// Whether the voice detector passed any of the clip to the recognizer.
    heard_speech: bool,
}

/// `first`, or `again` when speech was heard and nothing written: now and then
/// the recognizer writes nothing for a clip it can read once it starts a
/// little later ([`RETRY_LEAD_MS`]).
fn retry_unwritten(
    first: Decoded,
    again: impl FnOnce() -> Result<Transcript>,
) -> Result<Transcript> {
    if !first.transcript.text.is_empty() || !first.heard_speech {
        return Ok(first.transcript);
    }
    let mut transcript = again()?;
    tracing::info!(
        rescued = !transcript.text.is_empty(),
        "TinyASR wrote nothing for speech; decoded it again"
    );
    for span in transcript.segments.iter_mut().chain(&mut transcript.words) {
        span.start_ms = (span.start_ms - RETRY_LEAD_MS).max(0);
        span.end_ms = (span.end_ms - RETRY_LEAD_MS).max(0);
    }
    Ok(transcript)
}

/// One segment per piece the recognizer cut at a pause.
fn assemble(pieces: impl Iterator<Item = Vec<Word>>) -> Transcript {
    let ms = |seconds: f32| (f64::from(seconds) * 1_000.0).round() as i64;
    let mut transcript = Transcript::default();
    for words in pieces {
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
fn close_sentence(text: &mut String) {
    if let Some(said) = text.strip_suffix("...") {
        *text = format!("{said}.");
    }
}

/// `transcript` as a whole clip, its end closed ([`close_sentence`]).
fn closed(mut transcript: Transcript) -> Transcript {
    close_sentence(&mut transcript.text);
    for spans in [&mut transcript.segments, &mut transcript.words] {
        if let Some(last) = spans.last_mut() {
            close_sentence(&mut last.text);
        }
    }
    transcript
}

/// Resolves the "..." of a dictation's pieces in order: the sentence goes on
/// after a pause, so it is dropped there, and the last piece with text ends
/// with a full stop.
pub(crate) fn settle_pauses(pieces: &mut [String]) {
    let last = pieces.iter().rposition(|piece| !piece.trim().is_empty());
    for (index, piece) in pieces.iter_mut().enumerate() {
        if Some(index) == last {
            close_sentence(piece);
        } else if let Some(said) = piece.strip_suffix("...") {
            *piece = said.trim_end().to_owned();
        }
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
        let clip = |last: &str| closed(assemble([vec![word(last, 0.0, 1.0)]].into_iter()));
        let text = |last: &str| clip(last).text;
        assert_eq!(text("bombillas..."), "bombillas.");
        assert_eq!(text("bombillas."), "bombillas.");
        assert_eq!(text("bombillas?"), "bombillas?");
        assert_eq!(text("bombillas"), "bombillas");
        let clip = clip("bombillas...");
        assert_eq!(clip.segments[0].text, "bombillas.");
        assert_eq!(clip.words[0].text, "bombillas.");
    }

    #[test]
    fn a_pause_inside_a_sentence_does_not_end_it() {
        let settled = |pieces: &[&str]| {
            let mut pieces: Vec<String> = pieces.iter().map(|&piece| piece.into()).collect();
            settle_pauses(&mut pieces);
            pieces
        };
        assert_eq!(
            settled(&["Es una cultura de que...", "Forma parte un grupo..."]),
            ["Es una cultura de que", "Forma parte un grupo."]
        );
        assert_eq!(
            settled(&["Hola...", ""]),
            ["Hola.", ""],
            "a piece without text is not the end"
        );
        // Marks TinyASR was sure of stay.
        assert_eq!(settled(&["Hola.", "¿Qué?"]), ["Hola.", "¿Qué?"]);
    }

    fn decoded(text: &str, heard_speech: bool) -> Decoded {
        let words = (!text.is_empty()).then(|| vec![word(text, 0.2, 0.9)]);
        Decoded {
            transcript: assemble(words.into_iter()),
            heard_speech,
        }
    }

    #[test]
    fn only_speech_that_wrote_nothing_is_decoded_again() {
        let never = || -> Result<Transcript> { panic!("decoded again") };
        let kept = retry_unwritten(decoded("Hola.", true), never).unwrap();
        assert_eq!(kept.text, "Hola.");
        assert_eq!(kept.segments[0].start_ms, 200);
        assert_eq!(retry_unwritten(decoded("", false), never).unwrap().text, "");
    }

    #[test]
    fn a_rescued_clip_keeps_its_own_times() {
        let again = || Ok(assemble([vec![word("Hola.", 0.2, 0.9)]].into_iter()));
        let rescued = retry_unwritten(decoded("", true), again).unwrap();
        assert_eq!(rescued.text, "Hola.");
        for spans in [&rescued.segments, &rescued.words] {
            assert_eq!((spans[0].start_ms, spans[0].end_ms), (0, 600));
        }
    }

    #[test]
    fn silence_gives_an_empty_transcript() {
        assert_eq!(assemble(std::iter::empty()).text, "");
    }
}
