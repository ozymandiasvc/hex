# Speech model benchmark

`hex model benchmark` measures an installed speech model on this PC: word
error rate, latency, and speed. It runs a clip the way a dictation does, on the
device Settings › Speech engine chooses. Linux and Windows. macOS has
`hex benchmark-transcription` over the same manifests.

```sh
python scripts/speech-fleurs.py .local-corpus/fleurs-es --config es_419 --clips 100
python scripts/speech-fleurs.py .local-corpus/fleurs-en --config en_us --clips 100

hex model benchmark .local-corpus/fleurs-es/manifest.json --model tinyasr --language es > tinyasr-es.jsonl
hex model benchmark .local-corpus/fleurs-es/manifest.json --model parakeet_v3 --language auto > parakeet-es.jsonl
```

Each run writes JSON lines; the last one, `"type":"summary"`, has the totals:

- `wer`: word errors over reference words in the first measured pass, ignoring
  case and punctuation. Numbers written as digits count as errors against
  spelled-out references, so compare models with each other, not with
  published figures.
- `median_clip_ms`, `p95_clip_ms`: time to transcribe one clip.
- `median_rtf`: transcription time over audio time. `median_x_realtime` is its
  inverse.
- `load_ms`, `first_inference_ms`: loading the model, and its first clip.

Time models one at a time with nothing else running. WER does not depend on
load, so it can be measured on a busy PC.

The clips are [FLEURS](https://huggingface.co/datasets/google/fleurs) (CC BY
4.0), read sentences recorded by volunteers. They are cleaner and longer than
most dictation. `.local-corpus/` is ignored by git.

## TinyASR against the built-in models

Word error rate on 250 FLEURS test clips per language, with the language named
(December 2026). Lower is better; the range is a 95% interval.

| Model | Spanish | English |
|---|---|---|
| Whisper large-v3-turbo | 2.81% (2.24 to 3.43) | 4.31% (3.64 to 5.00) |
| Parakeet v3 | 3.95% (2.99 to 5.17) | 4.54% (3.80 to 5.32) |
| Qwen3-ASR 0.6B | 4.24% (3.58 to 4.92) | 3.58% (2.96 to 4.24) |
| TinyASR | 4.92% (4.13 to 5.78) | 8.71% (7.55 to 9.98) |

TinyASR made more errors than all three in both languages. These figures come
from a separate harness that called TinyASR's library directly, and it scores
numbers differently from `hex model benchmark`, so don't compare them with that
command's `wer`.

TinyASR's library can also write nothing for speech it does not follow. In the
right language, English clips cut to 2 seconds came back empty 12 times in 250;
in the wrong one, 74% to 96% of clips did. Hex decodes an empty clip that held
speech once more, which on Auto took empties from 34 to 3 in 3,572 clips. With
the wrong language named, that retry often writes wrong text instead.
