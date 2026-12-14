"""Shared helpers for Saraswati's Lab scripts.

Each Lab tool has its own Python environment; this one file is put on PYTHONPATH for all of
them. It has no dependencies beyond the standard library until a function needs torch.

The supervisor (`saraswati lab supervise`) passes these environment variables:
  SARASWATI_JOB_DIR       the job's folder; `result.json` is written there
  SARASWATI_GPU_FRACTION  the share of the card this job may use (0..1)
  SARASWATI_GPU_CAP_MIB   the same limit in MiB, for tools that take an amount
"""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

EVENT_PREFIX = "@@saraswati "


def use_utf8_output() -> None:
    """Log files are read as UTF-8; Windows would otherwise write the console code page."""
    for stream in (sys.stdout, sys.stderr):
        try:
            stream.reconfigure(encoding="utf-8", errors="replace", line_buffering=True)
        except (AttributeError, ValueError):
            pass


def emit(event: str, **fields) -> None:
    """One structured line for the UI (loss points, progress, samples)."""
    # On a line of its own even when a progress bar was just redrawn without a line break
    # (bars go to stderr, which shares the log file with this stream).
    sys.stderr.flush()
    print("\n" + EVENT_PREFIX + json.dumps({"event": event, **fields}, ensure_ascii=False), flush=True)


def say(text: str) -> None:
    print(text, flush=True)


def job_dir() -> Path:
    return Path(os.environ.get("SARASWATI_JOB_DIR") or ".").resolve()


def write_result(result: dict) -> None:
    """Merged into the job's result by the supervisor, and kept with the model it produces."""
    path = job_dir() / "result.json"
    existing = {}
    if path.is_file():
        try:
            existing = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            existing = {}
    existing.update(result)
    path.write_text(json.dumps(existing, indent=2, ensure_ascii=False), encoding="utf-8")


def require_cuda():
    """Stops with a clear message unless PyTorch can use the GPU. Returns the torch module."""
    import torch

    if not torch.cuda.is_available():
        say(
            "PyTorch cannot use the GPU in this environment "
            f"(torch {torch.__version__}, built for CUDA {torch.version.cuda}). "
            "Run `saraswati lab setup` again, or see docs/research/lab.md section A."
        )
        raise SystemExit(3)
    return torch


def apply_gpu_cap() -> float | None:
    """Limits this process's GPU memory so the desktop keeps working.

    Without a limit the Windows driver lets a process spill into shared system memory, which
    does not fail: it makes everything, including the screen, crawl. With the limit PyTorch
    raises an out-of-memory error at the cap instead.
    """
    torch = require_cuda()
    raw = os.environ.get("SARASWATI_GPU_FRACTION")
    if not raw:
        if os.environ.get("SARASWATI_JOB_ID"):
            # Inside a job the limit is always given (the GPU step works it out). Running
            # without it could take the desktop down with the job, so stop instead.
            say("this job was given no GPU memory limit (SARASWATI_GPU_FRACTION is not set); stopping")
            raise SystemExit(4)
        say("no GPU memory limit was given (run by hand, outside a job)")
        return None
    fraction = max(0.05, min(0.97, float(raw)))
    torch.cuda.set_per_process_memory_fraction(fraction, 0)
    total = torch.cuda.get_device_properties(0).total_memory / 2**20
    say(
        f"GPU: {torch.cuda.get_device_name(0)}, torch {torch.__version__} (CUDA {torch.version.cuda}); "
        f"this process may use {fraction * total:.0f} of {total:.0f} MiB"
    )
    return fraction


def peak_gpu_mib() -> int:
    import torch

    return int(torch.cuda.max_memory_allocated(0) / 2**20) if torch.cuda.is_available() else 0
