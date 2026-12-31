//! The one local model Linux and Windows hold: a GGUF on transcribe.cpp, or
//! TinyASR on its own CPU engine. Callers don't tell them apart; what only
//! transcribe.cpp does (live streams, the GPU) answers "no" for TinyASR.

use std::sync::atomic::AtomicBool;

use color_eyre::eyre::Result;

use super::{GgufTranscriber, TimedSpan};
use crate::app_settings::TranscriptionDevice;
use crate::transcription::gpu_health;
use crate::transcription::models::{
    ModelRuntime, TranscriptionModelId, TranscriptionSelection, definition,
};
use crate::transcription::tiny_asr::TinyAsrTranscriber;
use crate::transcription::transcript::{TimestampLevel, Transcript};
use crate::transcription::{Heard, SpeechBackend, pad_gguf_samples};

pub enum LocalTranscriber {
    Gguf(Box<GgufTranscriber>),
    TinyAsr(Box<TinyAsrTranscriber>),
}

/// Runs the same call on whichever model is loaded.
macro_rules! each {
    ($any:expr, $model:ident => $call:expr) => {
        match $any {
            LocalTranscriber::Gguf($model) => $call,
            LocalTranscriber::TinyAsr($model) => $call,
        }
    };
}

impl LocalTranscriber {
    /// Loads `selection`: a GGUF where Settings › Speech engine says
    /// ([`GgufTranscriber::load_cancellable`]), TinyASR on the CPU.
    pub fn load(selection: &TranscriptionSelection) -> Result<Self> {
        Self::load_cancellable(selection, &AtomicBool::new(false))
    }

    pub(crate) fn load_cancellable(
        selection: &TranscriptionSelection,
        canceled: &AtomicBool,
    ) -> Result<Self> {
        if let ModelRuntime::TinyAsr(bundle) = definition(selection.model).runtime {
            let loaded = TinyAsrTranscriber::load(selection, bundle, super::device(), canceled)?;
            // The CPU is the only place it runs, not Auto's fallback.
            gpu_health::set_auto_on_cpu(false);
            return Ok(Self::TinyAsr(Box::new(loaded)));
        }
        GgufTranscriber::load_cancellable(selection, canceled).map(|model| Self::Gguf(model.into()))
    }

    /// The device setting it loaded for.
    pub(super) fn preference(&self) -> TranscriptionDevice {
        each!(self, model => model.preference)
    }

    /// Whether it fell back to the CPU only because the GPU was full.
    pub(super) fn gpu_full(&self) -> bool {
        matches!(self, Self::Gguf(model) if model.gpu_full)
    }

    fn selection(&self) -> &TranscriptionSelection {
        each!(self, model => &model.selection)
    }

    /// The model this transcriber was loaded for.
    pub(crate) fn model_id(&self) -> TranscriptionModelId {
        self.selection().model
    }

    /// The selection this model was loaded for, so the transcription engine
    /// can say which model it holds.
    pub(crate) fn gguf_selection(&self) -> Option<&TranscriptionSelection> {
        Some(self.selection())
    }

    pub(crate) fn matches_selection(&self, selection: &TranscriptionSelection) -> bool {
        self.selection() == selection
    }

    pub fn device_label(&self) -> &str {
        each!(self, model => &model.device_label)
    }

    /// Where this model runs, for `hex status` and Settings.
    pub(crate) fn backend(&self) -> &SpeechBackend {
        each!(self, model => &model.backend)
    }

    /// See [`GgufTranscriber::out_of_memory`].
    pub(crate) fn out_of_memory(&self) -> Option<&gpu_health::Failure> {
        match self {
            Self::Gguf(model) => model.out_of_memory(),
            Self::TinyAsr(_) => None,
        }
    }

    /// See [`GgufTranscriber::prewarm`]. TinyASR's weights stay in memory and
    /// need no warm-up.
    pub(crate) fn prewarm(&mut self) -> Result<()> {
        match self {
            Self::Gguf(model) => model.prewarm(),
            Self::TinyAsr(_) => Ok(()),
        }
    }

    pub(crate) fn stream_options(&self) -> Option<&transcribe_cpp::StreamOptions> {
        match self {
            Self::Gguf(model) => model.stream_options(),
            Self::TinyAsr(_) => None,
        }
    }

    /// Whether this model's family can stream on some device.
    pub(crate) fn supports_streaming(&self) -> bool {
        matches!(self, Self::Gguf(model) if model.supports_streaming())
    }

    /// See [`GgufTranscriber::refresh_stream`].
    pub(crate) fn refresh_stream(&mut self) {
        if let Self::Gguf(model) = self {
            model.refresh_stream();
        }
    }

    /// Silence a live stream of this model hears before it finalizes, the
    /// same trailing silence its whole-clip runs get.
    pub(crate) fn stream_trailing_silence(&self) -> usize {
        crate::transcription::trailing_silence_samples(Some(self.model_id()))
    }

    /// Whether a live stream of this model must end its text with closing
    /// sentence punctuation before it is trusted, as Unified English's does
    /// (issue 1933).
    pub(crate) fn stream_requires_closing_mark(&self) -> bool {
        crate::transcription::requires_closing_mark(Some(self.model_id()))
    }

    /// See [`GgufTranscriber::streams_buffered_parakeet`].
    pub(crate) fn streams_buffered_parakeet(&mut self) -> bool {
        match self {
            Self::Gguf(model) => model.streams_buffered_parakeet(),
            Self::TinyAsr(_) => false,
        }
    }

    pub(crate) fn with_stream<R>(
        &mut self,
        stream_options: &transcribe_cpp::StreamOptions,
        cancel: &transcribe_cpp::CancelToken,
        drive: impl FnOnce(&mut transcribe_cpp::Stream<'_>) -> R,
    ) -> transcribe_cpp::Result<R> {
        match self {
            Self::Gguf(model) => model.with_stream(stream_options, cancel, drive),
            Self::TinyAsr(_) => Err(transcribe_cpp::Error::NotImplemented(
                "TinyASR transcribes whole clips".into(),
            )),
        }
    }

    /// Transcribes a complete 16 kHz clip, padded as a dictation's clip is:
    /// the minimum duration, then Unified English's trailing silence.
    pub(crate) fn transcribe_clip(&mut self, mut samples: Vec<f32>) -> Result<String> {
        pad_gguf_samples(&mut samples, Some(self.model_id()));
        self.transcribe(&samples)
    }

    pub fn transcribe(&mut self, samples: &[f32]) -> Result<String> {
        self.transcribe_with_language(samples)
            .map(|heard| heard.text)
    }

    /// [`Self::transcribe`] with the language the model reported hearing.
    pub fn transcribe_with_language(&mut self, samples: &[f32]) -> Result<Heard> {
        match self {
            Self::Gguf(model) => model.transcribe_with_language(samples),
            Self::TinyAsr(model) => model
                .transcript_and_language(samples)
                .map(|(transcript, language)| Heard::new(transcript.text, language)),
        }
    }

    /// One piece of a longer dictation, cut at a pause.
    pub(crate) fn transcribe_piece(&mut self, samples: &[f32]) -> Result<Heard> {
        match self {
            Self::Gguf(model) => model.transcribe_with_language(samples),
            Self::TinyAsr(model) => model
                .piece(samples)
                .map(|(transcript, language)| Heard::new(transcript.text, language)),
        }
    }

    /// See [`GgufTranscriber::transcribe_timed`].
    pub(crate) fn transcribe_timed(&mut self, mut samples: Vec<f32>) -> Result<Transcript> {
        match self {
            Self::Gguf(model) => model.transcribe_timed(samples),
            Self::TinyAsr(model) => {
                pad_gguf_samples(&mut samples, Some(model.selection.model));
                model.transcript(&samples)
            }
        }
    }

    /// The finest native timings this model gives, as a timed request needs
    /// them. Never the level a caller asked for.
    pub(crate) fn timestamps(&self) -> TimestampLevel {
        match self {
            Self::Gguf(model) => model.timestamps(),
            Self::TinyAsr(_) => TimestampLevel::Word,
        }
    }

    /// See [`GgufTranscriber::transcribe_words`].
    pub fn transcribe_words(&mut self, samples: &[f32]) -> Result<(String, Vec<TimedSpan>)> {
        match self {
            Self::Gguf(model) => model.transcribe_words(samples),
            Self::TinyAsr(model) => {
                let transcript = model.transcript(samples)?;
                let words = transcript
                    .words
                    .into_iter()
                    .map(|word| (word.start_ms, word.end_ms, word.text))
                    .collect();
                Ok((transcript.text, words))
            }
        }
    }

    /// One meeting chunk with segment and word timings, padded as dictation
    /// pads a clip.
    pub(crate) fn transcribe_segments(&mut self, mut samples: Vec<f32>) -> Result<Transcript> {
        match self {
            Self::Gguf(model) => model.transcribe_segments(samples),
            Self::TinyAsr(model) => {
                crate::dictation::pad_for_parakeet(&mut samples);
                model.transcript(&samples)
            }
        }
    }

    /// [`Self::transcribe_segments`] in `language` for this run only, on the
    /// weights already loaded (Labs › Transcribe meetings again).
    pub(crate) fn transcribe_segments_in(
        &mut self,
        mut samples: Vec<f32>,
        language: &str,
    ) -> Result<Transcript> {
        match self {
            Self::Gguf(model) => model.transcribe_segments_in(samples, language),
            Self::TinyAsr(model) => {
                crate::dictation::pad_for_parakeet(&mut samples);
                model.transcript_in(&samples, language)
            }
        }
    }
}
