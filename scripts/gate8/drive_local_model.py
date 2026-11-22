"""Generate a bounded, reproducible Ollama load for local game qualification."""

import argparse
from http.client import HTTPConnection, HTTPException
import json
import re
import time


MAX_REPLY_BYTES = 1024 * 1024
PROMPT = (
    "Imagine a fictional village during a market festival. "
    "Write twenty numbered, descriptive sentences about its shops, lamps, and music."
)


def read_json(port, path, body=None, timeout=10):
    connection = HTTPConnection("127.0.0.1", port, timeout=timeout)
    try:
        if body is None:
            connection.request("GET", path)
        else:
            connection.request("POST", path, json.dumps(body), {"Content-Type": "application/json"})
        response = connection.getresponse()
        if response.status != 200:
            raise ValueError(f"Ollama {path} returned HTTP {response.status}")
        encoded = response.read(MAX_REPLY_BYTES + 1)
        if len(encoded) > MAX_REPLY_BYTES:
            raise ValueError(f"Ollama {path} response exceeds the capture budget")
        value = json.loads(encoded)
        if not isinstance(value, dict):
            raise ValueError(f"Ollama {path} returned an unexpected document")
        return value
    finally:
        connection.close()


def matching_model(models, name):
    found = next((model for model in models if model.get("model") == name), None)
    if found is None:
        raise ValueError(f"Model {name} is missing from the isolated Ollama instance")
    if not re.fullmatch(r"[0-9a-f]{64}", found.get("digest", "")):
        raise ValueError(f"Model {name} has no valid digest")
    if found.get("details", {}).get("format") != "gguf":
        raise ValueError(f"Model {name} must be a local GGUF model")
    return found


def generate(port, model, request_number, output_tokens):
    start = time.time_ns()
    document = read_json(port, "/api/generate", {
        "model": model,
        "stream": False,
        "keep_alive": "1m",
        "prompt": f"Exercise {request_number}. {PROMPT}",
        "options": {"num_ctx": 2048, "num_predict": output_tokens, "temperature": 0, "seed": 8},
    }, timeout=30)
    end = time.time_ns()
    input_count = document["prompt_eval_count"]
    output_count = document["eval_count"]
    evaluated_ns = document["eval_duration"]
    if (document.get("model") != model or document.get("done") is not True
            or type(input_count) is not int or input_count <= 0
            or type(output_count) is not int or not 0 < output_count <= output_tokens
            or type(evaluated_ns) is not int or evaluated_ns <= 0
            or end < start):
        raise ValueError("The model did not return a valid completed inference")
    return {
        "started_unix_ns": start,
        "finished_unix_ns": end,
        "input_tokens": input_count,
        "output_tokens": output_count,
        "generation_ns": evaluated_ns,
    }


def work(port, name, seconds, output_tokens, emit):
    installed = matching_model(read_json(port, "/api/tags")["models"], name)
    digest = installed["digest"]
    warmup = generate(port, name, 0, 8)
    loaded = matching_model(read_json(port, "/api/ps")["models"], name)
    if loaded["digest"] != digest or type(loaded["size_vram"]) is not int or loaded["size_vram"] < 0:
        raise ValueError("Loaded model differs from the pinned model or has no placement data")
    emit({"event": "loaded", "model": name, "digest": digest,
          "resident_model_bytes": loaded["size"], "vram_bytes": loaded["size_vram"], "warmup": warmup})
    start = time.monotonic()
    count = 0
    tokens = 0
    while time.monotonic() - start < seconds:
        count += 1
        sample = generate(port, name, count, output_tokens)
        tokens += sample["output_tokens"]
        emit({"event": "inference", "ordinal": count, **sample})
    final = matching_model(read_json(port, "/api/ps")["models"], name)
    if (final["digest"], final["size_vram"]) != (digest, loaded["size_vram"]):
        raise ValueError("Model identity or device placement changed during the load")
    emit({"event": "finished", "requests": count, "output_tokens": tokens,
          "elapsed_seconds": time.monotonic() - start})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--model", required=True)
    parser.add_argument("--seconds", type=int, default=60)
    parser.add_argument("--output-tokens", type=int, default=128)
    args = parser.parse_args()
    if not 1 <= args.port <= 65_535 or not 10 <= args.seconds <= 600 or not 32 <= args.output_tokens <= 512:
        parser.error("Invalid port, workload duration or token limit")
    if (not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.-]{0,63}:[A-Za-z0-9][A-Za-z0-9_.-]{0,63}", args.model)
            or args.model.lower().endswith("-cloud")):
        parser.error("Use a named model with an explicit local tag")
    try:
        work(args.port, args.model, args.seconds, args.output_tokens,
             lambda event: print(json.dumps(event), flush=True))
    except (HTTPException, KeyError, OSError, TypeError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
