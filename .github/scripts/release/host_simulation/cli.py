"""Public CLI subprocess and typed wire assertions."""

import json
import subprocess
from pathlib import Path


TIMEOUT = 60


class Cli:
    """One CLI binary; every call is a new process and returns (exit_code, parsed JSON)."""

    def __init__(self, binary, cwd=None):
        self.binary = Path(binary).resolve()
        self.cwd = cwd
        # Test-only response contract cache. It is not a Runtime contract cache.
        self._descriptions = {}
        self.calls = []

    def raw(self, *args, stdin=None):
        result = subprocess.run([str(self.binary), *map(str, args)], capture_output=True, timeout=TIMEOUT, cwd=self.cwd,
                                input=stdin.encode("utf-8") if stdin is not None else None, check=False)
        parts = []
        for argument in args:
            if str(argument).startswith("--"):
                break
            parts.append(str(argument))
        self.calls.append((" ".join([self.binary.stem, *parts]), result.returncode))
        return result

    def call(self, *args, stdin=None):
        result = self.raw(*args, stdin=stdin)
        try:
            return result.returncode, json.loads(result.stdout.decode("utf-8"))
        except json.JSONDecodeError:
            raise AssertionError(f"{self.binary.name} {args!r} returned non-JSON: "
                                 f"{result.stdout!r} {result.stderr!r}") from None

    def response_description(self, args):
        parts = []
        for argument in args:
            if str(argument).startswith("--"):
                break
            parts.append(str(argument))
        command = " ".join([self.binary.stem, *parts])
        if command not in self._descriptions:
            code, body = self.call("describe", "--command", command)
            check(code == 0, f"missing command contract: {command}")
            value = typed_value(body, "data", "contract-command-description-response")
            check(value["command"] == command and value["description"], "wrong command description")
            self._descriptions[command] = value
        return self._descriptions[command]

    def ok(self, *args, stdin=None, schema=None):
        expected = schema or response_id(self.binary.stem, args)
        code, body = self.call(*args, stdin=stdin)
        check(code == 0, f"{self.binary.name} {args!r} failed: {code} {body!r}")
        return typed_value(body, "data", expected)

    def reject(self, reason, *args, stdin=None):
        code, body = self.call(*args, stdin=stdin)
        check(code == 1, f"{self.binary.name} {args!r} expected failure, got {code} {body!r}")
        error = typed_value(body, "error", f"{self.binary.stem}-error-response")
        check(error["reason"] == reason and error["message"], f"expected {reason}: {error!r}")


def request(**fields):
    return json.dumps(fields, separators=(",", ":"))


def check(condition, message):
    if not condition:
        raise AssertionError(message)


def typed_value(body, key, schema):
    status = "ok" if key == "data" else "error"
    check(isinstance(body, dict) and set(body) == {"status", key} and body["status"] == status,
          f"expected {status} envelope: {body!r}")
    payload = body[key]
    check(isinstance(payload, dict) and set(payload) == {"schema", "value"} and payload["schema"] == schema,
          f"expected typed payload {schema}: {payload!r}")
    return payload["value"]


def response_id(domain, args):
    if args[0] == "list":
        return "contract-list-response"
    if args[0] == "describe":
        return {"--command": "contract-command-description-response",
                "--contract": "contract-data-description-response",
                "--object": "contract-object-description-response"}[args[1]]
    if domain == "skill" or args[0] == "status":
        return f"{domain}-{args[0]}-response"
    command = tuple(args[:2])
    if command == ("record", "validate"):
        return "work-record-validate-response"
    if command == ("correction", "preview"):
        return "work-correction-preview-response"
    if command[1] == "list":
        return "work-record-list-response"
    if command[1] == "get" or command[0] == "task-preview":
        return f"work-{command[0]}-{command[1]}-response"
    return "work-write-response"
