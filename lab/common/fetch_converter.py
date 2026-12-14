"""Fetches llama.cpp's GGUF converter scripts for the same release as Saraswati's llama.cpp
binaries, from the source archive of that tag, and checks the archive's SHA-256.

    python fetch_converter.py <destination folder>

Only the converter is unpacked: convert_hf_to_gguf.py, convert_lora_to_gguf.py, the
`conversion` package and `gguf-py` (they must stay together), plus the licence.
Standard library only.
"""

from __future__ import annotations

import hashlib
import io
import shutil
import sys
import urllib.request
import zipfile
from pathlib import Path

TAG = "b12977"
URL = f"https://github.com/ggml-org/llama.cpp/archive/refs/tags/{TAG}.zip"
# SHA-256 of that archive as first downloaded on 2026-12-14 (docs/DECISIONS.md D-021).
SHA256 = "15250a194555f6c437d2b4fe8b75d12754bfac1f0c3b7e18158209ab677c7b74"
WANTED = ("convert_hf_to_gguf.py", "convert_lora_to_gguf.py", "LICENSE", "conversion/", "gguf-py/")


def main() -> None:
    destination = Path(sys.argv[1]).resolve()
    marker = destination / ".saraswati-tag"
    needed = ("convert_hf_to_gguf.py", "conversion/__init__.py", "gguf-py/gguf/__init__.py")
    complete = all((destination / name).is_file() for name in needed)
    if complete and marker.is_file() and marker.read_text(encoding="utf-8").strip() == TAG:
        print(f"the converter for {TAG} is already in {destination}", flush=True)
        return
    print(f"downloading {URL}", flush=True)
    request = urllib.request.Request(URL, headers={"User-Agent": "saraswati-lab"})
    with urllib.request.urlopen(request, timeout=120) as response:
        data = response.read()
    digest = hashlib.sha256(data).hexdigest()
    if digest != SHA256:
        raise SystemExit(f"the archive's SHA-256 is {digest}, expected {SHA256}; nothing was unpacked")
    prefix = f"llama.cpp-{TAG}/"
    staging = destination.with_name(destination.name + ".new")
    shutil.rmtree(staging, ignore_errors=True)
    count = 0
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        for info in archive.infolist():
            if info.is_dir() or not info.filename.startswith(prefix):
                continue
            relative = info.filename[len(prefix):]
            if not relative.startswith(WANTED):
                continue
            target = (staging / relative).resolve()
            if staging.resolve() not in target.parents:
                raise SystemExit(f"refusing a path outside the destination: {info.filename}")
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(archive.read(info))
            count += 1
    (staging / ".saraswati-tag").write_text(TAG, encoding="utf-8")
    shutil.rmtree(destination, ignore_errors=True)
    staging.rename(destination)
    print(f"unpacked {count} files for {TAG} into {destination} (checksum verified)", flush=True)


if __name__ == "__main__":
    main()
