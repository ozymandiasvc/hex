#!/usr/bin/env python3
"""Build a FLEURS test-split manifest for `hex model benchmark`, outside git.

Takes the first recording of each sentence in the split's own order, so every
run hears the same clips. References are FLEURS's normalized transcriptions.
FLEURS: https://huggingface.co/datasets/google/fleurs (CC BY 4.0).
"""

import argparse
import csv
import hashlib
import json
from pathlib import Path
import shutil
import tarfile
import urllib.request

REVISION = "70bb2e84b976b7e960aa89f1c648e09c59f894dd"
BASE = f"https://huggingface.co/datasets/google/fleurs/resolve/{REVISION}/data"


def fetch(url, path):
    if path.exists():
        return path
    partial = path.with_name(path.name + ".partial")
    with urllib.request.urlopen(url, timeout=120) as response, partial.open("wb") as file:
        shutil.copyfileobj(response, file)
    partial.replace(path)
    return path


def select(rows, limit):
    seen, chosen = set(), {}
    for sentence, name, _, normalized, *_ in rows:
        if sentence in seen or not normalized.strip():
            continue
        seen.add(sentence)
        chosen[name] = normalized
        if len(chosen) == limit:
            break
    return chosen


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--config", default="es_419", help="FLEURS language, such as en_us")
    parser.add_argument("--clips", type=int, default=100)
    parser.add_argument("--source", type=Path, help="folder that already holds test.tsv and test.tar.gz")
    args = parser.parse_args()
    audio = args.output / "audio"
    audio.mkdir(parents=True, exist_ok=True)
    source = args.source or args.output
    tsv = fetch(f"{BASE}/{args.config}/test.tsv", source / "test.tsv")
    archive = fetch(f"{BASE}/{args.config}/audio/test.tar.gz", source / "test.tar.gz")
    with tsv.open(encoding="utf-8", newline="") as file:
        chosen = select(csv.reader(file, delimiter="\t", quoting=csv.QUOTE_NONE), args.clips)
    hashes = {}
    with tarfile.open(archive, mode="r|gz") as members:
        for member in members:
            name = Path(member.name).name
            if member.isfile() and name in chosen:
                data = members.extractfile(member).read()
                (audio / name).write_bytes(data)
                hashes[name] = hashlib.sha256(data).hexdigest()
                if len(hashes) == len(chosen):
                    break
    missing = [name for name in chosen if name not in hashes]
    if missing or len(chosen) != args.clips:
        raise ValueError(f"found {len(hashes)} of {args.clips} clips")
    clips = [dict(id=Path(name).stem, audio=f"audio/{name}", expected=text, group="ordinary",
                  sha256=hashes[name]) for name, text in chosen.items()]
    manifest = dict(vocabulary=[], provenance=dict(url=f"{BASE}/{args.config}", revision=REVISION,
                    license="CC-BY-4.0", selection="first recording of each test sentence, in split order"), clips=clips)
    (args.output / "manifest.json").write_text(
        json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"Saved {len(clips)} {args.config} clips to {args.output}")


if __name__ == "__main__":
    main()
