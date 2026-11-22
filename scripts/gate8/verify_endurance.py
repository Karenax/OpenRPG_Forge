"""Verify the four-block dashboard endurance receipt against its raw observations."""

import argparse
import csv
from hashlib import sha256
import json
from math import ceil, isfinite
from pathlib import Path
from statistics import median


PANELS = ("open", "closed", "closed", "open")


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def require(condition, message):
    if not condition:
        raise ValueError(message)


def verify_checkpoint(path, pickup):
    saved = path.read_bytes()
    checkpoint = json.loads(saved)["checkpoint"]
    state = checkpoint["session"]["state"]
    seats = checkpoint["roster"]
    require(len(seats) == 4 and len(set(seats)) == 4 and seats[2] == pickup["actor"],
            "Saved characters do not match the four endurance seats")
    require(len(state["receipts"]) == state["sequence"] == 1, "Expected one committed pickup")
    receipt = state["receipts"][0]
    request = receipt["request"]
    require(request["actor"] == seats[2]
            and request["action"] == {"kind": "pickup", "object": pickup["id"]}
            and state["objects"][pickup["id"]]["consumed"] is True,
            "Saved receipt does not consume the endurance object")
    inventory = [sum(state["actors"][actor]["inventory"].values()) for actor in seats]
    require(inventory == [0, 0, 1, 0], "Saved inventory does not contain exactly one pickup")
    return {"checkpoint_sha256": sha256(saved).hexdigest(), "receipt_command_id": request["command_id"],
            "receipt_sequence": receipt["sequence"], "object": pickup["id"], "seat": 2,
            "inventory_units_by_seat": inventory}


def verify(directory, block_seconds, checkpoint=None):
    result = read(directory / "result.json")
    recipe = read(directory / "setup.json")
    require(result["schema"] == "forge.gate8.release-server-endurance.v1" and result["recipe"] == recipe,
            "Setup and completed receipt identify different runs")
    require(recipe["phase_seconds"] == block_seconds and result["measured_seconds"] == 4 * block_seconds,
            "Unexpected configured measurement duration")
    require(block_seconds != 1800 or recipe["kind"] == "full" and recipe["warmup_seconds"] >= 120,
            "Full qualification requires four thirty-minute blocks after warm-up")
    require(tuple(recipe["pattern"]) == PANELS and len(result["blocks"]) == len(PANELS),
            "Expected open, closed, closed, open dashboard blocks")
    pids = [recipe["server_pid"], *recipe["graphical_pids"], recipe["workload_pid"]]
    require(len(pids) == len(set(pids)) == 4 and all(pid > 0 for pid in pids)
            and recipe["graphical_seats"] == [0, 1] and recipe["workload_seats"] == [2, 3],
            "Authority, native clients and workload process must be distinct")
    graphical = recipe["graphics_startup"]
    require([item["seat"] for item in graphical] == [0, 1] and all(item["logs"] for item in graphical),
            "Native graphical startup evidence missing")
    records = [[] for _ in PANELS]
    last_stamp, last_block, last_misses = 0, 1, 0
    with (directory / "steps.csv").open(encoding="utf-8", newline="") as stream:
        for row in csv.DictReader(stream):
            block = int(row["block"])
            stamp = int(row["epoch_ms"])
            misses = int(row["missed_deadlines"])
            p95, p99 = int(row["step_p95_us"]), int(row["step_p99_us"])
            cadence = float(row["ticks_per_second"])
            require(1 <= block <= 4 and block in (last_block, last_block + 1)
                    and row["panel"] == PANELS[block - 1] and stamp > last_stamp
                    and misses >= last_misses and 0 <= p95 <= p99 and isfinite(cadence) and cadence > 0,
                    f"Inconsistent observation at {stamp}")
            records[block - 1].append((stamp, misses, p99, cadence))
            last_stamp, last_block, last_misses = stamp, block, misses

    per_panel = {"open": [], "closed": []}
    checked = []
    for number, (panel, recorded, claimed) in enumerate(zip(PANELS, records, result["blocks"], strict=True), 1):
        require(len(recorded) >= max(5, int(block_seconds * .96))
                and (claimed["label"], claimed["seconds"], claimed["samples"]) == (panel, block_seconds, len(recorded)),
                f"Observation count or phase label differs in block {number}")
        span = (recorded[-1][0] - recorded[0][0]) / 1_000
        require(block_seconds - 4 <= span <= block_seconds, f"Incomplete block {number}: {span} s")
        per_window = sorted(row[2] for row in recorded)
        ranks = {f"p{rank}": per_window[ceil(rank * len(per_window) / 100) - 1] for rank in (50, 95, 99)}
        ranks["max"] = per_window[-1]
        missed = recorded[-1][1] - recorded[0][1]
        require(ranks == claimed["window_step_p99_us"] and missed == claimed["missed_deadline_delta"],
                f"Step statistics differ in block {number}")
        if block_seconds == 1800:
            require(len(claimed["workload_packets"]) == len(claimed["workload_inputs"]) == 2
                    and min(claimed["workload_packets"]) >= 48 * (block_seconds - 10)
                    and min(claimed["workload_inputs"]) >= 23 * (block_seconds - 10),
                    f"Movement load too low in block {number}")
        per_panel[panel].extend(per_window)
        checked.append({"block": number, "panel": panel, "samples": len(recorded), "sample_span_seconds": span,
                        "median_tick_hz": median(row[3] for row in recorded),
                        "window_step_p99_us": ranks, "missed_deadlines_between_samples": missed})

    opened, closed = (median(per_panel[panel]) for panel in ("open", "closed"))
    misses = sum(block["missed_deadlines_between_samples"] for block in checked)
    require(opened == result["median_of_one_second_step_p99_open_us"]
            and closed == result["median_of_one_second_step_p99_closed_us"] and closed > 0
            and round(100 * (opened - closed) / closed, 3) == result["median_window_cost_change_percent"]
            and max(max(values) for values in per_panel.values()) == result["max_reported_window_step_p99_us"]
            and misses == result["missed_deadlines_in_measured_blocks"], "Overall statistics do not match the raw CSV")
    require(result["same_pickup_after_stop_and_restart"] is True
            and result["duplicate_input_did_not_duplicate_receipt"] is True, "Missing recovery outcome")
    return {"runtime_sha256": recipe["runtime_sha256"], "measured_seconds": result["measured_seconds"],
            "blocks": checked, "observed_deadlines_missed_between_samples": misses,
            "final_deadline_counter": last_misses, "median_window_cost_change_percent": result["median_window_cost_change_percent"],
            "final_checkpoint": verify_checkpoint(checkpoint, recipe["pickup"]) if checkpoint else None}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("proof_directory", type=Path)
    parser.add_argument("--block-seconds", type=int, default=1800)
    parser.add_argument("--checkpoint", type=Path)
    args = parser.parse_args()
    if args.block_seconds < 10:
        parser.error("Each block must be at least ten seconds")
    try:
        checked = verify(args.proof_directory, args.block_seconds, args.checkpoint)
    except (KeyError, OSError, TypeError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print(json.dumps(checked, indent=2))


if __name__ == "__main__":
    main()
