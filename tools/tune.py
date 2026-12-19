"""Tune the [scoring] weights in spec/variant-rules.toml (and, with --rule-penalties, each
rule's penalty) on the tune split of data/testset.tsv.

It runs `engine-cli eval --split tune` with a temporary copy of the spec for each trial and
keeps a change only if it raises top-1 + top-5 hits (a coordinate search). It prints the
proposed values; it never writes to spec/. Check the result on the holdout split with
`engine-cli eval --gate` after copying the values into spec/variant-rules.toml.
"""

import argparse
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from romanize import ROOT  # noqa: E402

RULES_FILE = "variant-rules.toml"
SKIPPED = {"user_weight"}
FACTORS = (0.5, 0.75, 1.25, 1.5, 2.0)
FROM_ZERO = (0.5, 1.0, 2.0)
PAIR_WEIGHTS = (0.2, 0.35, 0.5, 0.65, 0.8, 0.9)
SLOT = re.compile(r"^(\s*)([a-z_]+)(\s*=\s*)(-?[0-9][0-9_.eE+-]*)(\s*(?:#.*)?)$")
TOP = re.compile(r"^top-([15]): (\d+)/(\d+)", re.MULTILINE)


def find_slots(text):
    lines = text.split("\n")
    slots = {}
    section = None
    rule = 0
    for index, line in enumerate(lines):
        stripped = line.strip()
        if stripped == "[scoring]":
            section = "scoring"
            continue
        if stripped == "[[rule]]":
            section = "rule"
            rule += 1
            continue
        if stripped.startswith("["):
            section = None
            continue
        match = SLOT.match(line)
        if not match:
            continue
        key = match.group(2)
        if section == "scoring":
            slots[key] = (index, float(match.group(4)))
        elif section == "rule" and key == "penalty":
            slots[f"rule {rule}"] = (index, float(match.group(4)))
    return lines, slots


def format_value(value):
    return repr(float(round(value, 4)))


def with_values(text, values):
    lines, slots = find_slots(text)
    for name, value in values.items():
        index, _ = slots[name]
        match = SLOT.match(lines[index])
        lines[index] = f"{match.group(1)}{match.group(2)}{match.group(3)}{format_value(value)}{match.group(5)}"
    return "\n".join(lines)


def describe(text, name):
    if not name.startswith("rule "):
        return name
    rules = tomllib.loads(text).get("rule", [])
    number = int(name.split()[1])
    rule = rules[number - 1] if 0 < number <= len(rules) else {}
    target = f" -> {rule['canonical']}" if "canonical" in rule else ""
    return f"{name} ({rule.get('scope', '?')}: {'/'.join(rule.get('variants', []))}{target})"


def choices(name, value):
    if name == "pair_weight":
        return [v for v in PAIR_WEIGHTS if v != value]
    if value == 0:
        return list(FROM_ZERO)
    return [round(value * f, 4) for f in FACTORS]


def parse_eval(output):
    found = {kind: (int(hits), int(total)) for kind, hits, total in TOP.findall(output)}
    if "1" not in found or "5" not in found:
        raise ValueError("eval printed no top-1/top-5 lines:\n" + output[-2000:])
    return found["1"][0], found["5"][0], found["1"][1]


def coordinate_search(values, names, evaluate, rounds, log=print):
    best = dict(values)
    best_score = evaluate(best)
    log(f"start: top-1 {best_score[0]}, top-5 {best_score[1]} of {best_score[2]}")
    for number in range(1, rounds + 1):
        improved = False
        for name in names:
            for value in choices(name, best[name]):
                trial = dict(best)
                trial[name] = value
                score = evaluate(trial)
                if score[0] + score[1] > best_score[0] + best_score[1]:
                    log(f"round {number}: {name} {format_value(best[name])} -> {format_value(value)}: "
                        f"top-1 {score[0]}, top-5 {score[1]}")
                    best, best_score, improved = trial, score, True
        if not improved:
            break
    return best, best_score


def default_engine():
    name = "engine-cli.exe" if sys.platform == "win32" else "engine-cli"
    return ROOT / "target" / "release" / name


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--testset", default=str(ROOT / "data" / "testset.tsv"), help="test set with a split column")
    parser.add_argument("--dict", default=str(ROOT / "data" / "dict.tsv"), help="TSV dictionary (not a built folder)")
    parser.add_argument("--spec", default=str(ROOT / "spec"), help="spec folder to start from")
    parser.add_argument("--engine", default=str(default_engine()), help="engine-cli program (release build)")
    parser.add_argument("--rounds", type=int, default=3, help="most passes over the weights")
    parser.add_argument("--rule-penalties", action="store_true", help="also tune each rule's penalty")
    parser.add_argument("--out", help="also write the proposed variant-rules.toml here (not in spec/)")
    args = parser.parse_args(argv)

    if not Path(args.testset).is_file():
        print(f"waiting on data: {args.testset} not found (import it with tools/import_testset.py)")
        return 0
    if not Path(args.dict).is_file():
        print(f"error: {args.dict} is not a TSV dictionary; a built folder bundles the rules, so tune "
              f"needs the TSV files", file=sys.stderr)
        return 1
    if not Path(args.engine).is_file():
        print(f"error: {args.engine} not found; build it with: cargo build --release -p engine-cli",
              file=sys.stderr)
        return 1
    spec_root = (ROOT / "spec").resolve()
    if args.out and spec_root in Path(args.out).resolve().parents:
        print("error: --out must not be in spec/; copy the values in by hand", file=sys.stderr)
        return 1

    text = (Path(args.spec) / RULES_FILE).read_text(encoding="utf-8")
    _, slots = find_slots(text)
    names = [n for n in slots if not n.startswith("rule ") and n not in SKIPPED]
    if args.rule_penalties:
        names += [n for n in slots if n.startswith("rule ")]
    start = {name: value for name, (_, value) in slots.items()}

    with tempfile.TemporaryDirectory(prefix="myanglish-tune-") as tmp:
        spec_dir = Path(tmp) / "spec"
        shutil.copytree(args.spec, spec_dir)
        cache = {}

        def evaluate(values):
            key = tuple(sorted(values.items()))
            if key not in cache:
                (spec_dir / RULES_FILE).write_text(with_values(text, values), encoding="utf-8", newline="")
                run = subprocess.run(
                    [args.engine, "eval", "--dict", args.dict, "--spec", str(spec_dir),
                     "--split", "tune", args.testset],
                    capture_output=True, text=True, encoding="utf-8", errors="replace",
                )
                if run.returncode != 0:
                    raise RuntimeError(f"engine-cli eval failed:\n{run.stdout[-1000:]}{run.stderr}")
                cache[key] = parse_eval(run.stdout)
            return cache[key]

        try:
            best, score = coordinate_search(start, names, evaluate, args.rounds)
        except (RuntimeError, ValueError) as e:
            print(f"error: {e}", file=sys.stderr)
            return 1

    changed = [n for n in best if best[n] != start[n]]
    print(f"tune split: top-1 {score[0]}, top-5 {score[1]} of {score[2]} after {len(cache)} trials")
    if not changed:
        print("no change raised the score; spec/variant-rules.toml can stay as it is")
        return 0
    print("proposed changes for spec/variant-rules.toml:")
    for name in changed:
        print(f"  {describe(text, name)}: {format_value(start[name])} -> {format_value(best[name])}")
    if args.out:
        Path(args.out).write_text(with_values(text, best), encoding="utf-8", newline="")
        print(f"wrote the proposed file -> {args.out}")
    print("then check the holdout split: engine-cli eval --gate")
    return 0


if __name__ == "__main__":
    sys.exit(main())
