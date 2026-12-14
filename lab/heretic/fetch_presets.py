"""Fetches Heretic's preset configuration files for the pinned release (v2.1.0).

    python fetch_presets.py <destination folder>

The PyPI package does not include them; they are in the (archived) Git repository. Each file's
SHA-256 is pinned below. They are downloaded, not committed to Saraswati's repository, because
Heretic is AGPL-licensed and Saraswati keeps none of it in its own tree. Standard library only.
"""

from __future__ import annotations

import hashlib
import sys
import urllib.request
from pathlib import Path

TAG = "v2.1.0"
BASE = f"https://raw.githubusercontent.com/p-e-w/heretic/{TAG}/"
# SHA-256 of each file as first downloaded on 2026-12-14 (docs/DECISIONS.md D-022).
PRESETS = {
    "config.terse.toml": "c740a6834ff97f64a89c4eccd4c54448b6161d14f6b747c62b6b418888419f4c",
    "config.nosyco.toml": "98b6097c005185583446a45a74c6d946e545c3fd24960efcdd744f9d8815a4ad",
    "config.noslop.toml": "f58b61c2d7a09c0edd50f4b801411c732e8e9d48726573d22b57bbd2f29fd1a1",
}


def main() -> None:
    destination = Path(sys.argv[1]).resolve()
    destination.mkdir(parents=True, exist_ok=True)
    for name, expected in PRESETS.items():
        target = destination / name
        if target.is_file() and hashlib.sha256(target.read_bytes()).hexdigest() == expected:
            print(f"{name}: already present", flush=True)
            continue
        request = urllib.request.Request(BASE + name, headers={"User-Agent": "saraswati-lab"})
        with urllib.request.urlopen(request, timeout=60) as response:
            data = response.read()
        digest = hashlib.sha256(data).hexdigest()
        if digest != expected:
            raise SystemExit(f"{name}: SHA-256 is {digest}, expected {expected}; not saved")
        target.write_bytes(data)
        print(f"{name}: downloaded from {TAG} (checksum verified)", flush=True)


if __name__ == "__main__":
    main()
