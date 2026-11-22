"""Bound remote projection latency with an independently measured clock offset."""

import argparse
import json
from pathlib import Path


def analyze(report, source_seat, offset_min_us, offset_max_us):
    if report["schema"] != "forge.cooperative-client-replay.v1":
        raise ValueError("Unsupported cooperative replay report")
    if report["remote_projections_truncated"]:
        raise ValueError("The remote projection trace was truncated")
    if source_seat == report["seat"] or not 0 <= source_seat < 8:
        raise ValueError("Choose a remote source seat")
    if offset_min_us > offset_max_us:
        raise ValueError("The clock offset interval is reversed")

    intervals = []
    seen = set()
    for observation in report["remote_projections"]:
        if observation["source_seat"] != source_seat:
            continue
        origin = observation["motion_started_unix_us"]
        projection = observation["projection_unix_us"]
        if origin <= 0 or projection <= 0 or origin in seen:
            raise ValueError("Missing timestamp or duplicate motion in the selected seat")
        seen.add(origin)
        apparent = projection - origin
        lower = max(0, apparent + offset_min_us)
        upper = apparent + offset_max_us
        if upper < lower:
            raise ValueError("A projection precedes its origin even with the supplied clock offset")
        intervals.append((lower, upper))

    if not intervals:
        raise ValueError("The report has no projections for the selected seat")
    lower = sorted(interval[0] for interval in intervals)
    upper = sorted(interval[1] for interval in intervals)
    result = {
        "observer_seat": report["seat"],
        "source_seat": source_seat,
        "samples": len(intervals),
        "source_minus_observer_clock_offset_us": [offset_min_us, offset_max_us],
    }
    for rank in (50, 95, 100):
        index = (len(intervals) * rank + 99) // 100 - 1
        result[f"p{rank}_projection_bounds_us"] = [lower[index], upper[index]]
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("--source-seat", type=int, required=True)
    parser.add_argument("--source-minus-observer-min-us", type=int, required=True)
    parser.add_argument("--source-minus-observer-max-us", type=int, required=True)
    args = parser.parse_args()
    try:
        report = json.loads(args.report.read_text(encoding="utf-8"))
        result = analyze(report, args.source_seat, args.source_minus_observer_min_us,
                         args.source_minus_observer_max_us)
    except (KeyError, OSError, TypeError, ValueError) as exc:
        parser.exit(1, f"{exc}\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
