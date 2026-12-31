# Plan: native TinyASR support in Hex (draft, no code)

Status: draft for the owner's review, Dec 31, 2026. Nothing is implemented yet. Based on three research threads run on the owner's Windows PC (Ryzen 5 7600X3D, Windows 11, MSVC, Rust 1.100.1).

## 1. What the research established

- **TinyASR builds and runs on this Windows PC.** `dkaraush/tinyasr` at commit `c2e03f26442ab2e4b9e14c3919a85eede2f86d84` (Apache-2.0): `cargo build --release` passed in 15.6 s (one dead-code warning), `--features c-api` passed in 31.2 s, and 32/32 unit tests plus 2/2 doc-tests passed. It also builds with Hex's static-CRT flag. Pure Rust, zero dependencies, SIMD picked at runtime (AVX-512 VNNI, AVX2, ...), so no `target-cpu=native` is needed.
- **License:** Apache-2.0 for the library and the models. **Trap:** crates.io `tinyasr 0.1.0` is GPL-3.0-or-later, so never depend on crates.io. Upstream git holds about 1.36 GB of weights, so never use a plain git dependency on `dkaraush/tinyasr`.
- **Model files** (HF `TelegramMessenger/TinyASR`, rev `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239`, all SHA-256 verified):
  - `models/en-es-it-pt.tzf.gz`: 32,201,841 B, `7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20`
  - `models/silero_vad.onnx.gz`: 1,936,861 B, `4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13`
  - `models/tinylid.bin.gz`: 3,877,996 B, `40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876`
  - `models/tinypar.tpar.gz`: 714,826 B, `cc84c450dd4e4fd84932e09f1e4154cced22ce2026a2e949d26ceeca072a4d50` (paragraphs; skip in v1)
- **Smoke tests:** an English SAPI clip (8.4 s) and a real Spanish clip (2.8 s, "Como cabos bombillas.") were transcribed exactly, with punctuation. A 37.7 s English clip was accurate.
- **Speed (uncontended, batch, beam 4):** 2.8 s Spanish clip 68 ms on 1 thread; 8.4 s English clip 220 ms on 1 thread; 37.7 s clip 1.19 s. On short clips 1 thread beat 4 threads. Model load 0.48 to 0.77 s. Peak memory about 121 MiB with all four files loaded, 56 MB without tinylid/tinypar. Live streaming was much slower (1.8 to 3x real time), so use batch.
- **Accuracy:** English WER 7.98% on 60 FLEURS clips (beam 4), 8.51% at beam 1. Spanish WER not measured yet (upstream publishes 5.7% on FLEURS). No comparison against Parakeet v3, Whisper or Qwen3-ASR on this PC yet.
- **Language is the main risk.** TinyASR takes exactly one language per clip. With the wrong language it can return **empty text**: Spanish forced to `en` gave 100% WER, English forced to `es` 97.2% WER, samples empty. tinylid on 1 s clips choosing between en/es: English 69/70, Spanish 66/70 (choosing among en/es/it/pt: 68/70 and 61/70). tinylid on 2 to 5 s clips is not measured. Mixed EN+ES in one clip: tinylid picks the dominant language; `en` mode dropped the Spanish sentence, `es` mode kept Spanish and partly kept English.
- **Hex side:** tap-to-toggle recording and paste into the focused box already work on Windows and don't depend on the model. The model catalog assumes one GGUF file per model. Several files are near the 1,500-line cap (`app_settings.rs` 6 lines left, `local_transcriber.rs` 18, `engine.rs` 20).
- **Prior art:** community branches nullvoid10/hex `feat/tinyasr` (macOS), darshanlarekal/hex `feat/tinyasr-linux`, silent-knight19/hex `feat/tinyasr-backend` (upstream issues #4961, #4832). The silent-knight19 branch is macOS only, behind Labs, has two pack entries and neither covers Spanish, keeps models cached forever, and checks "installed" by file existence only.

## 2. Architecture

- **Runtime variant:** add `ModelRuntime::TinyAsr(&'static TinyAsrBundle)` next to `Gguf` and `AppleSpeech` in `src/transcription/definitions.rs`, holding the HF repository, pinned revision and the list of `.gz` files (name, gz bytes, gz sha256, raw bytes, raw sha256). Add `is_downloaded()` (true for GGUF and TinyASR) and replace the `is_gguf()` checks that control download, verify, delete, readiness and progress.
- **Dependency:** vendor the Apache-2.0 source at `vendor/tinyasr` from commit `c2e03f26`, with `LICENSE` and an `UPSTREAM.md` recording the commit and any local changes. Put it in the workspace `exclude` list, add `vendor/tinyasr/rustfmt.toml` with `disable_all_formatting = true` (upstream has files over the 1,500-line cap; `vendor/` is skipped by the code-shape check), add `../vendor` to `nix/package.nix`, and set `[profile.dev.package.tinyasr] opt-level = 3`. Fallback: a code-only fork pinned by revision, as Hex does for transcribe.cpp. Optional later: adopt two Apache-2.0 patches from alesha-pro/tinyasr-server (EOF encoder reuse, about 30% faster on short clips; short-utterance blank-output rescue) and its trailing-"..." to "." fix.
- **Engine:** on Windows/Linux the engine thread owns a `LocalTranscriber`. Rename the current struct to `GgufTranscriber` and make `LocalTranscriber` an enum `Gguf | TinyAsr`, so `engine.rs` keeps its types. The new code lives in a child module `local_transcriber/tiny_asr.rs` to respect the line cap. Always CPU: report `cpu` and skip GPU health/fallback logic. Drop the models on idle unload, no global cache. Start with 1 to 4 threads and retest on an idle PC. Add a macOS `Transcriber::TinyAsr` arm in `src/transcription.rs`, or mark the model unavailable on macOS.
- **Audio:** Hex already supplies 16 kHz mono f32 in [-1, 1], which is exactly what TinyASR wants. No conversion. Use batch `Transcription` (`streams: false`), which fits tap-to-toggle.
- **Vocabulary:** pass Hex's terms through `set_context_phrases` later; report none until then.

## 3. Catalog entry and downloads

- One picker entry: id `tinyasr`, name "TinyASR", languages `en, es, it, pt` plus Auto, `streams: false`, `accepts_language_hint: true`, `supports_language_detection: true`. Rows appear automatically from `MODELS`; no layout change.
- Download about 38 MB: `en-es-it-pt.tzf.gz`, `silero_vad.onnx.gz`, `tinylid.bin.gz`. Skip `tinypar` in v1 (it only affects text over about 300 characters and inserts line breaks).
- New `src/transcription/model_bundle.rs`, following the multi-file OCR pattern in `ocr.rs`: take the download lock, check free space, download each file to `.gz.partial` via `net::download` with one combined progress total, verify size and SHA-256, decompress with `flate2` (already a dependency) to `.tmp` with a size cap, sync, rename into `models/tinyasr/<revision>/`, and write one bundle receipt last. "Ready" means the receipt matches every file.
- CLI: `install`, `check` and `transcribe` work once the bundle is routed; `status` and `remove` currently treat non-GGUF models as "managed by macOS" and need explicit support.
- Other places that compile but misbehave if missed: `preparation.rs:212`, `local_api/model_prepare.rs:51`, `readiness.rs:28,132`, `models.rs:513,578`, `service.rs:552`, `control/cli/local_models.rs:54`, `app_settings.rs:613`, `custom_models.rs:503`, `found_models.rs:370`, `parakeet.rs:325`.

## 4. Language handling (es / en / Auto)

- Hex setting `en`, `es`, `it`, `pt`: pass the plain code through. TinyASR rejects `auto`, `es-MX`, `pt-BR` and empty strings.
- `auto`: run tinylid restricted to the user's "Only my languages" if set, otherwise `en, es` for the owner (the four-way choice was worse for Spanish). Compare candidates with each other rather than using a fixed confidence cutoff. On a close call, use the last confident language. **If the transcript is empty but speech was detected, retry with the next candidate**, so a wrong guess never loses the dictation. Report the chosen language.
- Until Auto is measured on 2 to 5 s clips, default to an explicit language.
- Mixed Spanish and English inside one clip is a known limitation: one language per clip.

## 5. Labs gating

Hex's `AGENTS.md` says new or unproven features start in Labs, off by default; the bot reply on #4961 says speech models normally go straight into the picker. Recommendation: in our fork, ship it behind a Labs toggle (`labs.tinyasr`, following Parakeet Ultra: `is_labs_gated` in `models.rs:109`, `available_where` in `definitions.rs:180`, `labs/feature.rs:179`, `labs/gates.rs:393`) until the benchmark against Parakeet v3 is done, then decide. The owner decides.

## 6. Licensing and notices

- Add a TinyASR section to `THIRD_PARTY_NOTICES.md`: library and INT4 models by Dmytro Karaush and Telegram, Apache-2.0, commit `c2e03f26`; HF tree URL for the pinned revision (a test in `models.rs:1475` requires it); YODAS v3 training data credit (CC BY 3.0); Silero VAD MIT notice; credit alesha-pro/tinyasr-server if its patches are adopted. Ship the Apache-2.0 text with the app.
- Weights are not committed to the repo; Hex downloads them.

## 7. PR breakdown (all on ozymandiasvc/hex, base `dev`, never merged without the owner's OK)

1. **Vendor TinyASR.** `vendor/tinyasr/**`, root `Cargo.toml` (dependency + exclude + dev profile), `Cargo.lock`, `nix/package.nix`, `THIRD_PARTY_NOTICES.md`. Check: Windows release build and clippy.
2. **Catalog and bundle installer.** `src/transcription/definitions.rs`, `artifacts.rs`, `models.rs`, new `model_bundle.rs`, `preparation.rs`, `readiness.rs`, `local_api/model_prepare.rs`, `control/cli/local_models.rs`, `custom_models.rs`, `found_models.rs`, `app_settings.rs` (tight line cap). UI: `src/rune_ui/picker/facts.rs` (size and blurb arms), `src/rune_ui/picker.rs`, `src/rune_ui/picker/list.rs`, `speech_model.rs` (`is_gguf()` swaps), i18n strings in all 14 languages. Labs toggle files if gated.
3. **Engine.** New `src/transcription/local_transcriber/tiny_asr.rs`, `local_transcriber.rs`, possibly `service.rs`, macOS `src/transcription.rs`. Explicit language only.
4. **Auto with tinylid and empty-output retry.** `tiny_asr.rs` plus language mapping in `definitions.rs`.
5. **Benchmark and docs.** Batch runner, results, `model_benchmarks.rs`, README/docs.

## 8. Test and benchmark plan

- Unit: stable id, language mapping, combined size, installer failures (bad hash, truncated or oversized gzip, cancel, resume, lock contention, crash before receipt), Auto candidate limits and empty-text retry, idle unload, delete removes the bundle.
- CLI smoke with a separate `HEX_APPLICATION_SUPPORT_DIR`: install, status, check, transcribe in en, es and auto, remove. Dictation path with `HEX_AUDIO_FIXTURE`; model switching mid-session.
- End to end on Windows: hotkey, speak Spanish, hotkey, text pasted into Notepad and a browser text box; same in English.
- Benchmark: TinyASR vs Parakeet v3, Whisper large-v3-turbo, Qwen3-ASR 0.6B (and Parakeet Unified for English). At least 200 FLEURS clips per language, 2 s and 5 s cuts, about 30 of the owner's own dictations per language including mixed. Same normaliser, WER with confidence intervals, empty-output and wrong-language rates, cold load, warm p50/p95, peak memory, only when background CPU is under about 10%.
- Suggested bar: Spanish WER within 1.5 points of Parakeet v3, 5 s clips under 200 ms p95 on an idle PC, no lost dictations in Auto.

## 9. Risks

- Wrong-language empty output in Auto.
- Spanish accuracy not yet measured on this PC; no head-to-head with built-in models.
- Line caps in `app_settings.rs`, `local_transcriber.rs`, `engine.rs`.
- Many `is_gguf()` call sites that silently misbehave.
- Mixed-language dictation.
- Trailing "..." when a clip is cut right after the last word.
- Baseline Hex release build on this PC was still running at wrap-up (see report).

## 10. Open decisions for the owner

1. Labs toggle or straight into the picker?
2. Vendor `vendor/tinyasr` (recommended) or a code-only fork?
3. Default language: explicit es/en, or Auto once measured?
4. Include `tinypar` paragraphs (default: no)?
5. Support macOS in the same work, or Windows first?
6. Approve starting implementation next session.
