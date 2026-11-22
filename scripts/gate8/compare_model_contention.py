"""Compare authority work before and during local inference with the dashboard closed."""

import argparse
from datetime import datetime, timezone
import json
from pathlib import Path

from read_step_trace import PERIOD_NS, load_trace, observations, ranked


def model_intervals(path):
    with path.open(encoding="utf-8") as stream:
        events = [json.loads(line) for line in stream]
    if len(events) < 3 or events[0]["event"] != "loaded" or events[-1]["event"] != "finished":
        raise ValueError("Expected a complete local-model receipt")
    loaded, finished = events[0], events[-1]
    inference = events[1:-1]
    warmup = loaded["warmup"]
    previous = warmup["finished_unix_ns"]
    tokens = 0
    for ordinal, request in enumerate(inference, 1):
        begin, end = request["started_unix_ns"], request["finished_unix_ns"]
        if (request["event"] != "inference" or request["ordinal"] != ordinal
                or begin < previous or end <= begin or request["output_tokens"] <= 0
                or request["generation_ns"] <= 0):
            raise ValueError(f"Incomplete or unordered local inference {ordinal}")
        tokens += request["output_tokens"]
        previous = end
    if (finished["requests"] != len(inference) or finished["output_tokens"] != tokens
            or warmup["started_unix_ns"] >= warmup["finished_unix_ns"]):
        raise ValueError("Local model summary disagrees with its inference events")
    return loaded, inference


def summarize(selected):
    ordered = sorted(duration for _, window in selected for duration in window["durations_ns"])
    first, _ = selected[0]
    _, last = selected[-1]
    misses = last["missed_deadlines"] - first["missed_deadlines"]
    p99 = ranked(ordered, 99)
    return {
        "from_ms": first["sampled_at_ms"],
        "through_ms": last["sampled_at_ms"],
        "steps": len(ordered),
        "windows": len(selected),
        "step_p95_ns": ranked(ordered, 95),
        "step_p99_ns": p99,
        "step_max_ns": ordered[-1],
        "missed_deadlines": misses,
        "within_step_p99_budget": 4 * p99 <= 3 * PERIOD_NS,
        "within_missed_deadline_budget": 1_000 * misses < len(ordered),
    }


def submitted_frames(path):
    epoch = datetime(1970, 1, 1, tzinfo=timezone.utc)
    with path.open(encoding="utf-8-sig") as stream:
        timestamps = [
            (datetime.fromisoformat(line.split(maxsplit=1)[0]) - epoch) // datetime.resolution
            for line in stream
            if 'event_kind="primary_window_present"' in line and "submitted=true" in line
        ]
    if len(timestamps) < 2 or any(a >= b for a, b in zip(timestamps, timestamps[1:])):
        raise ValueError(f"Missing or unordered frame submissions in {path.name}")
    return timestamps


def summarize_frames(timestamps, interval):
    active = [at for at in timestamps if interval["from_ms"] * 1000 <= at <= interval["through_ms"] * 1000]
    if len(active) < 2:
        raise ValueError("The client has no submitted frame series in the paired measurement window")
    gaps = sorted(b - a for a, b in zip(active, active[1:]))
    return {
        "submitted_unix_us": active,
        "submitted_frames": len(active),
        "submitted_frames_per_second": 1_000_000 * len(gaps) / (active[-1] - active[0]),
        "submission_gap_p95_us": ranked(gaps, 95),
        "submission_gap_max_us": gaps[-1],
    }


def compare(trace_path, dashboard_path, model_path, client_logs=()):
    trace = load_trace(trace_path)
    dashboard = observations(dashboard_path)
    model, inferences = model_intervals(model_path)
    by_time = {window["sampled_at_ms"]: window for window in trace}
    baseline_rows, loaded_rows = dashboard[1:3]
    for row in [*baseline_rows, *loaded_rows]:
        stamp = int(row["epoch_ms"])
        window = by_time.get(stamp)
        if window is None or int(row["missed_deadlines"]) != window["missed_deadlines"]:
            raise ValueError(f"Authority and dashboard disagree at {stamp}")
        values = sorted(window["durations_ns"])
        if ranked(values, 99) // 1_000 != int(row["step_p99_us"]):
            raise ValueError(f"Authority and dashboard p99 disagree at {stamp}")

    unloaded_start = int(baseline_rows[0]["epoch_ms"])
    unloaded_end = int(baseline_rows[-1]["epoch_ms"])
    if unloaded_end * 1_000_000 >= model["warmup"]["started_unix_ns"]:
        raise ValueError("Model warmup overlaps the baseline block")
    loaded_start = max(int(loaded_rows[0]["epoch_ms"]),
                       (inferences[0]["started_unix_ns"] + 999_999) // 1_000_000)
    loaded_end = min(int(loaded_rows[-1]["epoch_ms"]),
                     inferences[-1]["finished_unix_ns"] // 1_000_000)
    windows = list(zip(trace, trace[1:]))

    def enclosed(start, end):
        return [(before, after) for before, after in windows
                if before["sampled_at_ms"] >= start and after["sampled_at_ms"] <= end]

    baseline = enclosed(unloaded_start, unloaded_end)
    loaded = enclosed(loaded_start, loaded_end)
    common = min(len(baseline), len(loaded))
    if not common:
        raise ValueError("No complete authority windows overlap baseline and inference")
    without = summarize(baseline[-common:])
    during = summarize(loaded[:common])
    start, end = during["from_ms"] * 1_000_000, during["through_ms"] * 1_000_000
    request_overlap = sum(
        max(0, min(end, request["finished_unix_ns"]) - max(start, request["started_unix_ns"]))
        for request in inferences
    )
    baseline_p99 = without["step_p99_ns"]
    graphical = []
    for seat, log in enumerate(client_logs):
        stamps = submitted_frames(log)
        graphical.append({
            "seat": seat,
            "baseline": summarize_frames(stamps, without),
            "during_local_inference": summarize_frames(stamps, during),
        })
    return {
        "schema": "forge.gate8.local-model-contention.v1",
        "model": {field: model[field] for field in ("model", "digest", "resident_model_bytes", "vram_bytes")},
        "completed_inference_requests": len(inferences),
        "generated_tokens": sum(item["output_tokens"] for item in inferences),
        "local_inference_http_coverage_percent": 100 * request_overlap / (end - start),
        "baseline_block": 2,
        "loaded_block": 3,
        "baseline": without,
        "during_local_inference": during,
        "graphical_client_frame_submissions": graphical,
        "step_p99_change_percent": 100 * (during["step_p99_ns"] - baseline_p99) / baseline_p99
        if baseline_p99 else None,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("authority_trace", type=Path)
    parser.add_argument("dashboard_samples", type=Path)
    parser.add_argument("local_model_log", type=Path)
    parser.add_argument("--client-logs", type=Path, nargs=2, default=(), metavar=("HOST", "GUEST"))
    args = parser.parse_args()
    try:
        result = compare(args.authority_trace, args.dashboard_samples, args.local_model_log, args.client_logs)
    except (KeyError, OSError, TypeError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
