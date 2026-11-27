"""Play the harbour quest through the installed runtime and two local QUIC clients."""

import hashlib
import json
from pathlib import Path
import secrets
import subprocess
import sys
import time


def step(time_ms, action, **parameters):
    return dict(type=action, at_ms=time_ms, **parameters)


HOST = [
    step(350, "MoveTo", position_xz=[40.8, -116.2]),
    step(2300, "Talk"),
    step(3150, "Capture"),
    step(4200, "ChooseDialogue", choice=0),
    step(5100, "MoveTo", position_xz=[39, -114.5]),
    step(18300, "Reconnect"),
    step(21100, "Journal", index=1),
    step(24000, "Exit"),
]
GUEST = [
    step(5050, "MoveTo", position_xz=[46, -119]),
    step(7600, "MoveTo", position_xz=[49.5, -124]),
    step(10300, "Pickup"),
    step(11600, "MoveTo", position_xz=[46, -119]),
    step(14300, "MoveTo", position_xz=[43.1, -116.5]),
    step(16600, "Talk"),
    step(17200, "Capture"),
    step(17800, "ChooseDialogue", choice=0),
    step(22700, "Journal", index=1),
    step(25000, "Exit"),
]


def run(plan, work, qualification_client):
    work.mkdir()
    children = {}
    keys = [secrets.token_hex(16) for _ in range(2)]
    stop = work / "server" / "cooperative-stop"

    def start(name, role, configuration):
        folder = work / name
        folder.mkdir()
        config = folder / "cooperative-launch.json"
        config.write_text(json.dumps(configuration), encoding="utf-8")
        arguments = list(plan["arguments"])
        for flag, leaf in (("--cache", "cache"), ("--save-root", "saves")):
            arguments[arguments.index(flag) + 1] = str(folder / leaf)
        environment = {**plan["environment"], "NO_COLOR": "1"}
        if role == "server":
            executable = plan["executable"]
            environment.update(FORGE_COOPERATIVE_ROLE=role, FORGE_COOPERATIVE_CONFIG=str(config))
        else:
            executable = qualification_client
            arguments = ["--coop-client", str(config), *arguments]
        with (folder / "runtime.log").open("xb") as log:
            child = subprocess.Popen(
                [executable, *arguments], cwd=folder, env=environment,
                stdout=log, stderr=log, creationflags=subprocess.CREATE_NO_WINDOW,
            )
        children[name] = child
        return child

    def ready(prefix):
        deadline = time.monotonic() + 60
        while time.monotonic() < deadline and children["server"].poll() is None:
            for line in (work / "server/runtime.log").read_text(
                    encoding="utf-8", errors="replace").splitlines():
                if line.startswith(prefix):
                    return line.removeprefix(prefix)
            time.sleep(.15)
        raise RuntimeError(f"No signal {prefix}. See {work / 'server/runtime.log'}")

    try:
        start("server", "server", dict(address="127.0.0.1:0", keys=keys,
              seconds=180, quic=True, campaign=str(work / "campaign"), stop=str(stop)))
        address = ready("FORGE_COOP_SERVER_READY ")
        certificate = bytes.fromhex(ready("FORGE_COOP_SERVER_CERT "))
        for seat, (name, steps) in enumerate((("host", HOST), ("guest", GUEST))):
            folder = work / name
            start(name, "client", dict(address=address, seat=seat, key=keys[seat],
                  player_count=2, quic_certificate=certificate.hex(),
                  replay=dict(report=str(folder / "report.json"), capture=str(folder / "screen.png"),
                              steps=steps)))
        for name in ("host", "guest"):
            if children[name].wait(timeout=100) != 0:
                raise RuntimeError(f"{name} failed. See {work / name / 'runtime.log'}")
        host, guest = (json.loads((work / name / "report.json").read_bytes())
                       for name in ("host", "guest"))
        package = Path(plan["arguments"][plan["arguments"].index("--module") + 1])
        manifest = json.loads((package / "module.json").read_bytes())
        zone = next(zone for zone in manifest["zones"] if zone["area_id"] ==
                    plan["arguments"][plan["arguments"].index("--zone") + 1])
        document = json.loads((package / zone["archive_path"]).read_bytes())["head"]["corrections"]["gameplay"]
        quest = next(entry for entry in document["quests"] if entry["name"] == "La lanterne du port")
        checkpoint = json.loads((work / "campaign/authoring.json").read_bytes())["checkpoint"]
        saved = checkpoint["session"]["state"]
        inventories = [saved["actors"][actor]["inventory"] for actor in checkpoint["roster"]]

        def observed(report, kind, **fields):
            return any(event["kind"] == kind and all(event.get(key) == value
                       for key, value in fields.items()) for event in report["events"])

        checks = {
            "host_accepted": observed(host, "dialogue_choice", accepted=True),
            "guest_picked_up": observed(guest, "pickup", accepted=True),
            "guest_turned_in": observed(guest, "dialogue_choice", accepted=True),
            "host_rejoined_with_completed_quest": observed(
                host, "resume", quests=["available", "completed"]),
            "guest_finished_with_one_item": observed(
                guest, "exit", quests=["available", "completed"], inventory=[0, 1]),
            "checkpoint_has_only_the_guest_reward": (saved["quests"][quest["id"]] == "completed"
                and inventories == [{}, {quest["reward_item"]: quest["reward_quantity"]}]),
            "screens_captured": all((work / name / "screen.png").is_file()
                                     for name in ("host", "guest")),
        }
        proof = dict(runtime=plan["executable_sha256"], module=plan["package_manifest_sha256"],
                     qualification_client=hashlib.sha256(qualification_client.read_bytes()).hexdigest(),
                     transport="QUIC loopback", checks=checks)
        (work / "result.json").write_text(json.dumps(proof, indent=2), encoding="utf-8")
        if not all(checks.values()):
            raise RuntimeError(json.dumps(proof))
        print(json.dumps(proof, indent=2))
    finally:
        if "server" in children and children["server"].poll() is None:
            stop.touch()
        for child in children.values():
            if child.poll() is None:
                try:
                    child.wait(timeout=6)
                except subprocess.TimeoutExpired:
                    child.terminate()
                    child.wait(timeout=6)


if __name__ == "__main__":
    launch, destination, qualification_client = map(Path, sys.argv[1:])
    run(json.loads(launch.read_bytes()), destination.resolve(), qualification_client.resolve())
