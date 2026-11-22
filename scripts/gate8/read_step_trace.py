"""Measure pooled authority step percentiles for an ABBA dashboard trial."""

import argparse
from bisect import bisect_left, bisect_right
import csv
import json
from pathlib import Path


PANELS = ("open", "closed", "closed", "open")
PERIOD_NS = 16_666_667
# The first full window begins after the block boundary and the last sample
# precedes the next dashboard transition.
BOUNDARY_TOLERANCE_MS = 3_000


def ranked(ordered, percentile):
    return ordered[(percentile * len(ordered) + 99) // 100 - 1]


def load_trace(path):
    windows = []
    with path.open(encoding="utf-8") as stream:
        for line in stream:
            window = json.loads(line)
            durations = window["durations_ns"]
            if (
                not durations
                or len(durations) != window["last_tick"] - window["first_tick"] + 1
                or any(type(duration) is not int or duration < 0 for duration in durations)
            ):
                raise ValueError(f"Incomplete step window at tick {window['first_tick']}")
            if windows:
                previous = windows[-1]
                if (
                    window["first_tick"] != previous["last_tick"] + 1
                    or window["sampled_at_ms"] <= previous["sampled_at_ms"]
                    or window["missed_deadlines"] < previous["missed_deadlines"]
                ):
                    raise ValueError(f"Missing, repeated or unordered window at tick {window['first_tick']}")
            windows.append(window)
    if not windows:
        raise ValueError("The authority trace is empty")
    return windows


def observations(path):
    groups = [[] for _ in PANELS]
    current_block = 1
    last_sample_ms = 0
    with path.open(encoding="utf-8", newline="") as stream:
        for row in csv.DictReader(stream):
            block = int(row["block"])
            sample_ms = int(row["epoch_ms"])
            if (
                block not in range(1, len(PANELS) + 1)
                or block not in (current_block, current_block + 1)
                or row["panel"] != PANELS[block - 1]
                or sample_ms <= last_sample_ms
            ):
                raise ValueError("The dashboard samples must be ordered in open/closed/closed/open blocks")
            current_block = block
            last_sample_ms = sample_ms
            groups[block - 1].append(row)
    if not all(groups):
        raise ValueError("The dashboard log needs all four measurement blocks")
    return groups


def evaluate(trace_path, samples_path, block_seconds):
    windows = load_trace(trace_path)
    stamps = [window["sampled_at_ms"] for window in windows]
    by_stamp = dict(zip(stamps, windows, strict=True))
    pooled = {"open": [], "closed": []}
    blocks = []
    for number, (panel, rows) in enumerate(zip(PANELS, observations(samples_path), strict=True), 1):
        for row in rows:
            stamp = int(row["epoch_ms"])
            window = by_stamp.get(stamp)
            if window is None:
                raise ValueError(f"No authority trace for dashboard sample {stamp}")
            ordered_window = sorted(window["durations_ns"])
            if (
                ranked(ordered_window, 95) // 1_000 != int(row["step_p95_us"])
                or ranked(ordered_window, 99) // 1_000 != int(row["step_p99_us"])
                or window["missed_deadlines"] != int(row["missed_deadlines"])
            ):
                raise ValueError(f"Dashboard and authority disagree at sample {stamp}")

        start_ms = int(rows[0]["epoch_ms"])
        end_ms = int(rows[-1]["epoch_ms"])
        covered_ms = end_ms - start_ms
        nominal_ms = block_seconds * 1_000
        if not nominal_ms - BOUNDARY_TOLERANCE_MS <= covered_ms <= nominal_ms:
            raise ValueError(f"Unexpected measurement span in block {number}: {covered_ms / 1_000} s")

        # The first dashboard sample marks the boundary. Its window may begin
        # before the phase, so its tick count and durations belong to the guard interval.
        start = bisect_right(stamps, start_ms)
        end = bisect_left(stamps, end_ms) + 1
        selected = windows[start:end]
        ordered = sorted(value for window in selected for value in window["durations_ns"])
        missed = selected[-1]["missed_deadlines"] - windows[start - 1]["missed_deadlines"]
        pooled[panel].extend(ordered)
        blocks.append({
            "block": number, "panel": panel, "covered_ms": covered_ms, "windows": len(selected),
            "steps": len(ordered), "p95_ns": ranked(ordered, 95), "p99_ns": ranked(ordered, 99),
            "max_ns": ordered[-1], "missed_deadlines": missed,
        })
    open_p99 = ranked(sorted(pooled["open"]), 99)
    closed_p99 = ranked(sorted(pooled["closed"]), 99)
    return {
        "steps": len(pooled["open"]) + len(pooled["closed"]),
        "blocks": blocks,
        "open_p99_ns": open_p99,
        "closed_p99_ns": closed_p99,
        "open_overhead_percent": 100 * (open_p99 - closed_p99) / closed_p99 if closed_p99 else None,
        "at_most_five_percent_p99_overhead": 100 * open_p99 <= 105 * closed_p99,
        "within_step_budget_in_each_block": all(4 * item["p99_ns"] <= 3 * PERIOD_NS for item in blocks),
        "within_missed_deadline_budget_in_each_block": all(
            1_000 * item["missed_deadlines"] < item["steps"] for item in blocks
        ),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("authority_trace", type=Path)
    parser.add_argument("dashboard_samples", type=Path)
    parser.add_argument("--block-seconds", type=int, default=1_800)
    args = parser.parse_args()
    if args.block_seconds < 10:
        parser.error("Each measurement block must be at least ten seconds")
    try:
        result = evaluate(args.authority_trace, args.dashboard_samples, args.block_seconds)
    except (KeyError, OSError, TypeError, ValueError) as exc:
        parser.exit(1, f"{exc}\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
