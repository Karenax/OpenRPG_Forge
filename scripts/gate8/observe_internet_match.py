"""Record an installed two-player Internet session from its local authority."""

import argparse
from hashlib import sha256
from ipaddress import IPv4Address
import json
from math import ceil
from pathlib import Path
import re
import secrets
import socket
import time


PRESENCE = ((True, False), (True, True), (True, False), (True, True))
STAGES = ("host_ready", "guest_arrived", "guest_absent", "guest_returned")


class ObservationError(ValueError):
    """A diagnostic that can be shared with the participants."""


def authority_at(registry):
    if (registry.name != "authoring.json" or registry.parent.name != "authority"
            or registry.parents[3].name != "cooperative" or registry.parents[5].name != "games"):
        raise ObservationError("Use the game's local authority registry")
    with registry.open("rb") as stream:
        raw = stream.read(4097)
    if len(raw) > 4096:
        raise ObservationError("Authority registry exceeds the supported size")
    record = json.loads(raw)
    if (record["version"] != 4 or record.get("saved") is not False
            or record.get("player_count", 2) != 2 or record["pid"] <= 0):
        raise ObservationError("Expected a running two-seat authority for this candidate")
    if not re.fullmatch(r"module-[0-9]{1,20}-[0-9]{1,20}", record["session"]):
        raise ObservationError("Invalid running authority session")
    token = bytes(record["token"])
    if len(token) != 16 or not any(token):
        raise ObservationError("Invalid local status token")
    certificate = bytes.fromhex(record["certificate"])
    if not 0 < len(certificate) <= 2048:
        raise ObservationError("Expected a QUIC certificate")
    address, port = record["status"].rsplit(":", 1)
    if address != "127.0.0.1" or not 0 < int(port) < 65536:
        raise ObservationError("Status polling must use its local IPv4 endpoint")
    internet = registry.parents[6] / "game-sessions" / record["session"] / "cooperative-internet"
    with internet.open(encoding="utf-8") as stream:
        advertised = stream.read(96)
    public_host, public_port = advertised.strip().rsplit(":", 1)
    bound_host, bound_port = record["game"].rsplit(":", 1)
    if (not IPv4Address(public_host).is_global or IPv4Address(bound_host).is_unspecified
            or IPv4Address(bound_host).is_loopback or not 0 < int(public_port) < 65536
            or int(bound_port) != int(public_port)):
        raise ObservationError("The launcher did not register a matching public QUIC invitation endpoint")
    return (address, int(port)), token, record["pid"], sha256(certificate).hexdigest()


def telemetry(wire, token, pid):
    challenge = b"\x01" + token + secrets.token_bytes(16)
    try:
        wire.send(challenge)
        reply = wire.recv(1058)
    except (TimeoutError, ConnectionResetError):
        return None
    if not reply.startswith(challenge) or not 0 < len(reply) - len(challenge) <= 1024:
        return None
    datagram = json.loads(reply[len(challenge):])
    freshness = time.time_ns() // 1_000_000 - datagram["sampled_at_ms"]
    if (datagram["version"] != 1 or datagram["pid"] != pid or bytes(datagram["nonce"]) != token
            or not 0 <= freshness <= 3500):
        return None
    state = datagram["simulation"]
    online = tuple(state["online"])
    if len(online) != 2 or not all(type(value) is bool for value in online):
        raise ObservationError("Unexpected number of seats in the live authority")
    network = state.get("network") or {}
    return {"sampled_at_ms": datagram["sampled_at_ms"], "online": online,
            "worst_quic_rtt_us": network.get("worst_rtt_us"),
            "receive_bits_per_second": network.get("receive_bits_per_second"),
            "send_bits_per_second": network.get("send_bits_per_second"),
            "loss_percent": network.get("loss_percent")}


def observe(registry, trial, seconds):
    connection = authority_at(registry)
    socket_address, token, pid, certificate = connection
    deadline = time.monotonic() + seconds
    samples, stages, final_rtt = [], [], []
    consecutive = 0
    last_stamp = 0
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as wire:
        wire.connect(socket_address)
        wire.settimeout(0.25)
        while time.monotonic() < deadline:
            sample = telemetry(wire, token, pid)
            if sample is not None and sample["sampled_at_ms"] > last_stamp:
                last_stamp = sample["sampled_at_ms"]
                samples.append(sample)
                online = sample["online"]
                index = len(stages)
                if index < len(PRESENCE):
                    consecutive = consecutive + 1 if online == PRESENCE[index] else 0
                    if consecutive >= 2:
                        stages.append({"event": STAGES[index], "observed_at_ms": last_stamp})
                        consecutive = 0
                if len(stages) == len(PRESENCE):
                    if online == PRESENCE[-1] and type(sample["worst_quic_rtt_us"]) is int:
                        final_rtt.append(sample["worst_quic_rtt_us"])
                    else:
                        final_rtt.clear()
                    if len(final_rtt) >= 5:
                        break
            time.sleep(0.2)
    if len(stages) != len(PRESENCE) or len(final_rtt) < 5:
        raise ObservationError(f"Missing stable presence or RTT evidence after {len(stages)} observed stages")
    if authority_at(registry) != connection:
        raise ObservationError("The authority changed during the measured session")
    rtt = sorted(row["worst_quic_rtt_us"] for row in samples
                 if row["online"] == PRESENCE[-1] and type(row["worst_quic_rtt_us"]) is int)
    return {"schema": "forge.gate8.internet-authority-observation.v1", "trial": trial,
            "authority_pid": pid, "quic_certificate_sha256": certificate,
            "presence": stages, "two_player_rtt_samples": len(rtt), "worst_of_both_rtt_p95_us": rtt[ceil(.95 * len(rtt)) - 1],
            "samples": samples}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("registry", type=Path)
    parser.add_argument("--trial", required=True)
    parser.add_argument("--seconds", type=int, default=600)
    args = parser.parse_args()
    if not re.fullmatch(r"[A-Za-z0-9-]{1,64}", args.trial) or not 20 <= args.seconds <= 1800:
        parser.error("Invalid trial identifier or duration")
    try:
        result = observe(args.registry, args.trial, args.seconds)
    except ObservationError as error:
        parser.exit(1, f"{error}\n")
    except (AttributeError, IndexError, KeyError, OSError, TypeError, ValueError) as error:
        parser.exit(1, f"Observation failed: {type(error).__name__}\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
