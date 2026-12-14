"""Checks a Lab environment before anything else is attempted: can PyTorch use the GPU?

    python check_env.py <tool> <record.json>

Writes what it found to <record.json>; `saraswati lab status` reads that file.
"""

from __future__ import annotations

import importlib.metadata as metadata
import json
import platform
import sys
import time
from pathlib import Path

from saraswati_lab import say, use_utf8_output


def version(package: str) -> str | None:
    try:
        return metadata.version(package)
    except metadata.PackageNotFoundError:
        return None


def main() -> None:
    use_utf8_output()
    tool, record_path = sys.argv[1], Path(sys.argv[2])
    import torch

    record = {
        "tool": tool,
        "checked_at": int(time.time()),
        "python": platform.python_version(),
        "torch": torch.__version__,
        "cuda_build": torch.version.cuda,
        "cuda": bool(torch.cuda.is_available()),
        "gpu": None,
        "packages": {
            name: version(name)
            for name in ("unsloth", "unsloth_zoo", "heretic-llm", "transformers", "peft", "trl", "datasets",
                         "bitsandbytes", "xformers", "triton-windows", "accelerate", "optuna", "lm_eval")
            if version(name)
        },
    }
    say(f"Python {record['python']}, torch {record['torch']} (built for CUDA {record['cuda_build']})")
    if record["cuda"]:
        name = torch.cuda.get_device_name(0)
        major, minor = torch.cuda.get_device_capability(0)
        total = torch.cuda.get_device_properties(0).total_memory // 2**20
        record["gpu"] = f"{name} ({total} MiB, compute capability {major}.{minor})"
        # A real computation, in the 16-bit format training uses: a build without kernels for
        # this card reports "available" and then fails at the first operation.
        x = torch.randn(1024, 1024, device="cuda", dtype=torch.bfloat16)
        record["matmul"] = bool(torch.isfinite((x @ x).float()).all())
        say(f"GPU: {record['gpu']}; a test computation {'worked' if record['matmul'] else 'FAILED'}")
        record["cuda"] = record["cuda"] and record["matmul"]
    else:
        say("torch.cuda.is_available() is False: this environment cannot use the GPU")
    try:
        import bitsandbytes  # noqa: F401

        record["bitsandbytes_ok"] = True
    except Exception as problem:
        record["bitsandbytes_ok"] = False
        say(f"bitsandbytes does not load here: {problem}")
    for name, found in sorted(record["packages"].items()):
        say(f"  {name} {found}")
    record_path.parent.mkdir(parents=True, exist_ok=True)
    record_path.write_text(json.dumps(record, indent=2), encoding="utf-8")
    if not record["cuda"]:
        raise SystemExit(3)


if __name__ == "__main__":
    main()
