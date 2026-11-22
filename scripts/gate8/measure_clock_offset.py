"""Measure conservative clock-offset bounds between two qualification hosts."""

import argparse
import getpass
import hmac
from ipaddress import IPv4Address
import json
import secrets
import socket
import struct
import time


FORMAT = struct.Struct("!4sB16sQQQ")
MARKER = b"FG8C"
REQUEST = 1
REPLY = 2
MAC_BYTES = 32
PACKET_BYTES = FORMAT.size + MAC_BYTES
MAX_UDP_BYTES = 65_535
MIN_SAMPLES = 3
MAX_PROBES = 32


def wall_us():
    return time.time_ns() // 1_000


def pack(key, kind, nonce, timestamps):
    body = FORMAT.pack(MARKER, kind, nonce, *timestamps)
    return body + hmac.digest(key, body, "sha256")


def unpack(key, packet):
    if len(packet) != PACKET_BYTES:
        return None
    body, auth = packet[:-MAC_BYTES], packet[-MAC_BYTES:]
    if not hmac.compare_digest(auth, hmac.digest(key, body, "sha256")):
        return None
    marker, kind, nonce, *timestamps = FORMAT.unpack(body)
    if marker != MARKER:
        return None
    return kind, nonce, timestamps


def serve(wire, key, seconds):
    deadline = time.monotonic() + seconds
    answered = set()
    while len(answered) < MAX_PROBES:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            break
        wire.settimeout(remaining)
        try:
            packet, peer = wire.recvfrom(MAX_UDP_BYTES)
        except TimeoutError:
            break
        source_received = wall_us()
        request = unpack(key, packet)
        if request is None:
            continue
        kind, nonce, (observer_sent, source_receive_field, source_send_field) = request
        if (kind != REQUEST or nonce in answered or observer_sent == 0
                or source_receive_field != 0 or source_send_field != 0):
            continue
        answered.add(nonce)
        source_sent = wall_us()
        wire.sendto(pack(key, REPLY, nonce, (observer_sent, source_received, source_sent)), peer)
    return len(answered)


def bounds(exchanges):
    if len(exchanges) < MIN_SAMPLES:
        raise ValueError(f"Need at least {MIN_SAMPLES} valid clock exchanges")
    lows = []
    highs = []
    for observer_sent, source_received, source_sent, observer_received in exchanges:
        if not 0 < observer_sent <= observer_received or not 0 < source_received <= source_sent:
            raise ValueError("A clock moved backwards during an exchange")
        # Nonnegative flight times bound source time minus observer time.
        # Widen both ends for truncation to whole microseconds.
        low = source_sent - observer_received - 1
        high = source_received - observer_sent + 1
        if low > high:
            raise ValueError("Inconsistent flight times in the clock exchange")
        lows.append(low)
        highs.append(high)
    lower, upper = max(lows), min(highs)
    if lower > upper:
        raise ValueError("Exchanges disagree about the clock offset")
    return lower, upper


def measure(wire, key, probes):
    exchanges = []
    for _ in range(probes):
        nonce = secrets.token_bytes(16)
        observer_sent = wall_us()
        wire.send(pack(key, REQUEST, nonce, (observer_sent, 0, 0)))
        deadline = time.monotonic() + 0.5
        while (remaining := deadline - time.monotonic()) > 0:
            wire.settimeout(remaining)
            try:
                packet = wire.recv(MAX_UDP_BYTES)
            except TimeoutError:
                break
            observer_received = wall_us()
            reply = unpack(key, packet)
            if reply is None:
                continue
            kind, replied_nonce, (echo, source_received, source_sent) = reply
            if kind == REPLY and replied_nonce == nonce and echo == observer_sent:
                exchanges.append((observer_sent, source_received, source_sent, observer_received))
                break
        time.sleep(0.02)
    lower, upper = bounds(exchanges)
    return {
        "schema": "forge.gate8.clock-exchange.v1",
        "source_minus_observer_offset_us": [lower, upper],
        "timestamp_order": ["observer_sent", "source_received", "source_sent", "observer_received"],
        "exchanges_us": exchanges,
        "probes_sent": probes,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("role", choices=("serve", "measure"))
    parser.add_argument("--address", type=IPv4Address, default=IPv4Address("127.0.0.1"))
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--seconds", type=int, default=30, help="lifetime of the source endpoint")
    parser.add_argument("--probes", type=int, default=16)
    args = parser.parse_args()
    if not 1 <= args.port <= 65535 or not 1 <= args.seconds <= 60 or not MIN_SAMPLES <= args.probes <= MAX_PROBES:
        parser.error("Invalid UDP port, endpoint lifetime or probe count")
    if args.address.is_multicast or args.address.is_unspecified or int(args.address) == 0xFFFFFFFF:
        parser.error("Use a single IPv4 endpoint")
    try:
        key = bytes.fromhex(getpass.getpass("One-time clock exchange key (64 hex digits): "))
        if len(key) != 32:
            raise ValueError("The clock exchange key must have 32 bytes")
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as wire:
            address = (str(args.address), args.port)
            if args.role == "serve":
                wire.bind(address)
                print(f"Clock source ready on UDP {address[0]}:{address[1]}", flush=True)
                print(f"Replied to {serve(wire, key, args.seconds)} authenticated probes")
            else:
                wire.connect(address)
                print(json.dumps(measure(wire, key, args.probes), indent=2))
    except (OSError, ValueError) as exc:
        parser.exit(1, f"{exc}\n")


if __name__ == "__main__":
    main()
