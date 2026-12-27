"""Apply constant delay or seeded UDP profiles to loopback test traffic."""
import argparse
import asyncio
import contextlib
import heapq
import itertools
import json
from math import ceil
from pathlib import Path
from random import Random
import selectors
import socket
import time
from typing import NamedTuple

UDP_PROFILES = {
    "lan": (5, 0, 0.0),
    "nominal": (60, 5, 0.005),
    "degraded": (120, 15, 0.02),
    "reordered": (60, 5, 0.005),
    "upload-limited": (60, 5, 0.005),
}
HOLD_EVERY = 17
HOLD_SECONDS = 0.080
DUPLICATE_EVERY = 23
DUPLICATE_SPACING_SECONDS = 0.003
UPLOAD_LIMIT_KBIT_S = 64
UPLOAD_QUEUE_LIMIT_MS = 250
IPV4_UDP_HEADER_BYTES = 28


class ScheduledDatagram(NamedTuple):
    due: float
    order: int
    direction: int
    entered: float
    target: socket.socket
    destination: tuple | None
    payload: bytes
    ingress: int
    duplicate: bool


async def relay(reader, writer, delay):
    clock = asyncio.get_running_loop().time
    pending = asyncio.Queue(maxsize=32)

    async def receive():
        while data := await reader.read(4096):
            await pending.put((clock() + delay, data))
        await pending.put((clock() + delay, None))

    async def forward():
        while True:
            due, data = await pending.get()
            await asyncio.sleep(max(0, due - clock()))
            if data is None:
                writer.write_eof()
                return
            writer.write(data)
            await writer.drain()

    async with asyncio.TaskGroup() as tasks:
        tasks.create_task(receive())
        tasks.create_task(forward())


async def serve(port, delay):
    active = 0

    async def handle(reader, writer):
        nonlocal active
        if active >= 4:
            writer.close()
            return
        active += 1
        upstream = None
        try:
            remote_reader, upstream = await asyncio.open_connection("127.0.0.1", port)
            try:
                async with asyncio.TaskGroup() as tasks:
                    tasks.create_task(relay(reader, upstream, delay))
                    tasks.create_task(relay(remote_reader, writer, delay))
            except* OSError:
                pass
        except OSError:
            pass
        finally:
            active -= 1
            for side in (writer, upstream):
                if side is not None:
                    side.close()
                    with contextlib.suppress(OSError):
                        await side.wait_closed()

    async with await asyncio.start_server(handle, "127.0.0.1", 0) as server:
        actual_port = server.sockets[0].getsockname()[1]
        print(f"FORGE_COOP_DELAY_READY 127.0.0.1:{actual_port}", flush=True)
        await server.serve_forever()


def serve_udp(port, delay, profile=None, seed=0, stop=None, result=None, packet_limit=40_000):
    """Give each client a separate upstream UDP socket and apply the profile."""
    pending = []
    order = itertools.count()
    if profile is None:
        jitter, loss = 0.0, 0.0
    else:
        rtt_ms, jitter_ms, loss = UDP_PROFILES[profile]
        delay = rtt_ms / 2000
        jitter = jitter_ms / 1000
    generators = (Random(seed), Random(seed + 65_537))
    delays_ms = [[], []]
    received = [0, 0]
    dropped = [0, 0]
    send_errors = [0, 0]
    held = [0, 0]
    copies_scheduled = [0, 0]
    copies_forwarded = [0, 0]
    originals_reordered = [0, 0]
    last_forwarded = {}
    upload_available_at = {}
    upload_queue_waits_ms = []
    upload_queue_drops = 0
    upload_bytes_forwarded = 0
    with contextlib.ExitStack() as resources:
        listener = resources.enter_context(socket.socket(socket.AF_INET, socket.SOCK_DGRAM))
        listener.bind(("127.0.0.1", 0))
        listener.setblocking(False)
        selector = resources.enter_context(selectors.DefaultSelector())
        selector.register(listener, selectors.EVENT_READ)
        clients = {}
        print(f"FORGE_COOP_DELAY_READY 127.0.0.1:{listener.getsockname()[1]}", flush=True)
        # UDP delay accounting uses the QPC clock (time.perf_counter): the Windows
        # monotonic clock is GetTickCount64, whose 15.625 ms resolution floors a
        # 30 ms one-way delay into a single 47 ms sample.
        while stop is None or not stop.exists():
            now = time.perf_counter()
            while pending and pending[0].due <= now:
                packet = heapq.heappop(pending)
                try:
                    if packet.destination is None:
                        packet.target.send(packet.payload)
                    else:
                        packet.target.sendto(packet.payload, packet.destination)
                except (BlockingIOError, ConnectionResetError):
                    send_errors[packet.direction] += 1
                else:
                    if result is not None:
                        direction = packet.direction
                        delays_ms[direction].append((time.perf_counter() - packet.entered) * 1000)
                        if profile == "upload-limited" and direction == 0:
                            upload_bytes_forwarded += len(packet.payload) + IPV4_UDP_HEADER_BYTES
                        if packet.duplicate:
                            copies_forwarded[direction] += 1
                        else:
                            flow = direction, packet.destination or packet.target
                            previous = last_forwarded.get(flow, 0)
                            if packet.ingress < previous:
                                originals_reordered[direction] += 1
                            else:
                                last_forwarded[flow] = packet.ingress
            wait = max(0, pending[0].due - time.perf_counter()) if pending else None
            if stop is not None:
                wait = min(wait, 0.1) if wait is not None else 0.1
            if profile is not None and pending:
                # The timed Winsock select can overshoot a short UDP delay.
                # Poll ready sockets and use short sleeps only while data is scheduled.
                events = selector.select(0)
                if not events and wait > 0:
                    time.sleep(min(wait, 0.001))
            else:
                events = selector.select(wait)
            for event, _ in events:
                if event.fileobj is listener:
                    data, client = listener.recvfrom(65536)
                    if client not in clients:
                        if len(clients) >= 8:
                            raise RuntimeError("Too many clients for the local UDP delay relay")
                        upstream = resources.enter_context(
                            socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                        )
                        upstream.connect(("127.0.0.1", port))
                        upstream.setblocking(False)
                        selector.register(upstream, selectors.EVENT_READ, client)
                        clients[client] = upstream
                    target, destination, direction = clients[client], None, 0
                else:
                    try:
                        data = event.fileobj.recv(65536)
                    except (BlockingIOError, ConnectionResetError):
                        continue
                    target, destination, direction = listener, event.data, 1
                if profile is not None:
                    received[direction] += 1
                    if sum(received) > packet_limit:
                        raise RuntimeError("UDP qualification packet limit reached")
                    if generators[direction].random() < loss:
                        dropped[direction] += 1
                        continue
                entered = time.perf_counter()
                added = delay + generators[direction].uniform(-jitter, jitter) if jitter else delay
                if profile == "upload-limited" and direction == 0:
                    started = max(entered, upload_available_at.get(target, entered))
                    wire_bytes = len(data) + IPV4_UDP_HEADER_BYTES
                    finished = started + 8 * wire_bytes / (1000 * UPLOAD_LIMIT_KBIT_S)
                    if (finished - entered) * 1000 > UPLOAD_QUEUE_LIMIT_MS:
                        upload_queue_drops += 1
                        continue
                    upload_available_at[target] = finished
                    upload_queue_waits_ms.append((started - entered) * 1000)
                    added += finished - entered
                ingress = received[direction]
                if profile == "reordered" and ingress % HOLD_EVERY == 0:
                    added += HOLD_SECONDS
                    held[direction] += 1
                duplicate = profile == "reordered" and ingress % DUPLICATE_EVERY == 0
                if len(pending) + 1 + duplicate > 256:
                    raise RuntimeError("UDP delay relay queue exhausted")
                heapq.heappush(pending, ScheduledDatagram(
                    entered + added, next(order), direction, entered, target, destination, data, ingress, False
                ))
                if duplicate:
                    copies_scheduled[direction] += 1
                    heapq.heappush(pending, ScheduledDatagram(
                        entered + added + DUPLICATE_SPACING_SECONDS, next(order),
                        direction, entered, target, destination, data, ingress, True
                    ))

    if result is not None:
        directions = {}
        for index, name in enumerate(("clients_to_server", "server_to_clients")):
            samples = sorted(delays_ms[index])
            queue_drops = upload_queue_drops if index == 0 else 0
            directions[name] = {
                "received": received[index], "loss_injected": dropped[index],
                "forwarded": len(samples), "socket_send_errors": send_errors[index],
                "holds_injected": held[index], "copies_scheduled": copies_scheduled[index],
                "copies_forwarded": copies_forwarded[index], "originals_forwarded_out_of_order": originals_reordered[index],
                "upload_queue_drops": queue_drops,
                "pending_at_stop": received[index] - dropped[index] + copies_scheduled[index]
                - len(samples) - send_errors[index] - queue_drops,
                "observed_delay_p95_ms": samples[ceil(.95 * len(samples)) - 1] if samples else None,
            }
        upload_shaping = None
        if profile == "upload-limited":
            queue_waits = sorted(upload_queue_waits_ms)
            upload_shaping = {
                "limit_kbit_s_per_client": UPLOAD_LIMIT_KBIT_S,
                "max_serialization_and_queue_ms": UPLOAD_QUEUE_LIMIT_MS,
                "ipv4_udp_header_bytes_per_datagram": IPV4_UDP_HEADER_BYTES,
                "forwarded_ipv4_bytes": upload_bytes_forwarded,
                "queued_datagrams": sum(wait > 0 for wait in queue_waits),
                "queue_wait_p95_ms": queue_waits[ceil(.95 * len(queue_waits)) - 1] if queue_waits else None,
            }
        with result.open("x", encoding="utf-8") as stream:
            json.dump({"schema": "forge.gate8.local-udp-profile.v1", "profile": profile, "seed": seed,
                       "packet_limit": packet_limit,
                       "configured_added_rtt_ms": rtt_ms, "configured_one_way_jitter_ms": jitter_ms,
                       "loss_probability_each_way": loss,
                       "hold_every_n_datagrams": HOLD_EVERY if profile == "reordered" else None,
                       "hold_added_ms": HOLD_SECONDS * 1000 if profile == "reordered" else None,
                       "duplicate_every_n_datagrams": DUPLICATE_EVERY if profile == "reordered" else None,
                       "upload_shaping": upload_shaping,
                       "directions": directions}, stream, indent=2)
            stream.write("\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--upstream-port", type=int, required=True)
    modes = parser.add_mutually_exclusive_group(required=True)
    modes.add_argument("--added-round-trip-ms", type=float)
    modes.add_argument("--profile", choices=UDP_PROFILES)
    parser.add_argument("--datagrams", action="store_true")
    parser.add_argument("--seed", type=int, default=3701)
    parser.add_argument("--stop", type=Path)
    parser.add_argument("--result", type=Path)
    parser.add_argument("--packet-limit", type=int, default=40_000)
    args = parser.parse_args()
    if not 0 < args.upstream_port < 65536:
        parser.error("Expected a local upstream port")
    if args.profile is not None:
        if not 1 <= args.packet_limit <= 200_000:
            parser.error("UDP qualification packet limit must be in [1, 200000]")
        if not args.datagrams or args.stop is None or args.result is None:
            parser.error("UDP profiles require --datagrams, --stop and --result")
        if args.stop.exists() or args.result.exists() or args.stop == args.result:
            parser.error("The stop signal and result must be distinct new files")
        serve_udp(args.upstream_port, 0, args.profile, args.seed, args.stop, args.result, args.packet_limit)
        return
    if args.stop is not None or args.result is not None:
        parser.error("Stop markers and result files are only used by UDP profiles")
    if not 0 < args.added_round_trip_ms <= 500:
        parser.error("Expected a local port and an added round trip in (0, 500] ms")
    delay = args.added_round_trip_ms / 2000
    if args.datagrams:
        serve_udp(args.upstream_port, delay)
    else:
        asyncio.run(serve(args.upstream_port, delay))


if __name__ == "__main__":
    main()
