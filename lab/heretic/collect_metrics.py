"""Reads the numbers Heretic printed (baseline scores, how many trials ran) out of the job log
and adds them to the job's result, next to the trial that was kept. Standard library only.
"""

from __future__ import annotations

import re

from saraswati_lab import job_dir, say, use_utf8_output, write_result


def main() -> None:
    use_utf8_output()
    log = (job_dir() / "job.log").read_text(encoding="utf-8", errors="replace")
    baseline = {}
    for name, value in re.findall(r"^\* Baseline ([^:\n]+):\s*(.+?)\s*$", log, flags=re.MULTILINE):
        baseline[name.strip()] = value.strip()
    trials = [int(n) for n in re.findall(r"^Running trial (\d+) of \d+", log, flags=re.MULTILINE)]
    write_result({"baseline": baseline, "trials_run": max(trials) if trials else 0})
    say(f"baseline: {baseline}; trials run: {max(trials) if trials else 0}")


if __name__ == "__main__":
    main()
