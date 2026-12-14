"""Starts Heretic for Saraswati's Lab, unattended.

    python run_heretic.py --config <job>/heretic.json

Heretic (heretic-llm, AGPL-3.0-or-later) is used exactly as published: this file contains none
of its code. It only
  1. limits this process's GPU memory,
  2. builds the command line Heretic documents (model, trial counts, "save locally", where to),
  3. answers the one question Heretic cannot be told in advance (which trial to keep),
  4. calls Heretic's own entry point.

Nothing is ever uploaded: the action is fixed to "save", no Hugging Face token is passed in, and
any question other than "which trial" stops the run instead of being answered.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import tomllib
from pathlib import Path

from saraswati_lab import apply_gpu_cap, emit, say, use_utf8_output, write_result


def directions(preset_file: str | None) -> list[str] | None:
    """Whether each of the preset's scores should go down or up, in the preset's own order."""
    if not preset_file:
        return None  # Heretic's defaults: refusals and KL divergence, both to be minimized
    with open(preset_file, "rb") as handle:
        scorers = tomllib.load(handle).get("scorers")
    if not scorers:
        return None
    return [str(scorer.get("optimization", "minimize")) for scorer in scorers]


def describe(trial) -> dict:
    from rich.text import Text

    scores = {}
    values = []
    for score in trial.user_attrs["scores"]:
        scores[score["name"]] = Text.from_markup(str(score["score"]["rich_display"])).plain
        values.append(float(score["score"]["value"]))
    return {"trial": int(trial.user_attrs["index"]), "scores": scores, "values": values}


def balanced(trials: list, wanted: list[str] | None):
    """The trial closest to "best at everything" among the trade-offs Heretic found.

    Heretic offers the trials where no score can improve without another getting worse. Its
    list starts with the most extreme one (for example the fewest refusals, whatever that cost
    in damage to the model). Each score is scaled to 0..1 across the offered trials (0 = best)
    and the trial with the smallest combined distance from all-best is taken.
    """
    described = [describe(trial) for trial in trials]
    count = len(described[0]["values"])
    wanted = wanted if wanted and len(wanted) == count else ["minimize"] * count
    spans = []
    for index in range(count):
        column = [entry["values"][index] for entry in described]
        best = max(column) if wanted[index] == "maximize" else min(column)
        spans.append((best, (max(column) - min(column)) or 1.0))

    def distance(entry: dict) -> float:
        return sum((abs(entry["values"][i] - spans[i][0]) / spans[i][1]) ** 2 for i in range(count))

    best_index = min(range(len(described)), key=lambda i: distance(described[i]))
    return trials[best_index], described[best_index], described


class Answer:
    """Stands in for a prompt. Heretic builds every prompt before deciding whether to show it
    (a prompt whose setting is given is never asked), so nothing may happen until `ask`."""

    def __init__(self, decide):
        self.decide = decide

    def ask(self, *args, **kwargs):
        return self.decide()

    unsafe_ask = ask


def refusal(message):
    def decide():
        raise SystemExit(f"Heretic asked something Saraswati does not answer for you: {message!r}")

    return Answer(decide)


def install_answers(config: dict) -> None:
    """Replaces the interactive prompts: there is no console to show them on."""
    import questionary

    wanted = directions(config.get("preset_file"))
    state = {"chosen": False}

    def choose_trial(choices):
        if state["chosen"]:
            return ""  # "Exit program": the model has been saved
        trials = [choice.value for choice in choices or [] if not isinstance(choice.value, str)]
        if not trials:
            raise SystemExit("Heretic finished without a usable trial")
        trial, picked, offered = balanced(trials, wanted)
        state["chosen"] = True
        say(f"Saraswati: {len(offered)} trade-off(s) offered; keeping trial {picked['trial']}: {picked['scores']}")
        emit("chosen", trial=picked["trial"], scores=picked["scores"])
        write_result({
            "kind": "heretic",
            "chosen": {"trial": picked["trial"], "scores": picked["scores"]},
            "offered": [{"trial": entry["trial"], "scores": entry["scores"]} for entry in offered],
        })
        return trial

    def select(message, choices=None, **kwargs):
        if "Which trial" in str(message):
            return Answer(lambda: choose_trial(choices))
        return refusal(message)

    def other(message="", *args, **kwargs):
        return refusal(message)

    questionary.select = select
    for name in ("text", "path", "password", "checkbox", "confirm"):
        setattr(questionary, name, other)


def main() -> None:
    use_utf8_output()
    parser = argparse.ArgumentParser()
    parser.add_argument("--config", type=Path, required=True)
    config = json.loads(parser.parse_args().config.read_text(encoding="utf-8-sig"))

    for name in ("HF_TOKEN", "HUGGING_FACE_HUB_TOKEN", "HUGGINGFACE_HUB_TOKEN"):
        os.environ.pop(name, None)
    if config.get("preset_file"):
        os.environ["HERETIC_CONFIG_FILE"] = config["preset_file"]
    else:
        os.environ.pop("HERETIC_CONFIG_FILE", None)

    apply_gpu_cap()
    emit("stage", name="modify", about=f"Heretic: preset {config['preset']} on {config['model']}, {config['n_trials']} trials")

    sys.argv = [
        "heretic",
        "--model", config["model"],
        "--n-trials", str(config["n_trials"]),
        "--n-startup-trials", str(config["n_startup_trials"]),
        "--quantization", config["quantization"],
        "--study-checkpoint-dir", config["checkpoint_dir"],
        "--checkpoint-action", "restart",
        "--model-action", "save",
        "--save-directory", config["save_directory"],
        "--export-strategy", "merge",
    ]
    install_answers(config)
    from heretic.main import main as heretic_main

    heretic_main()
    if not (Path(config["save_directory"]) / "config.json").is_file():
        raise SystemExit("Heretic ended without saving a model")


if __name__ == "__main__":
    main()
