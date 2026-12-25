"""Elapsed-time diagnostics for existing release validation operations."""

from contextlib import contextmanager
from contextvars import ContextVar
import sys
from time import monotonic

_totals = ContextVar("release_timing_totals", default=None)


@contextmanager
def collect_totals(platform, scope):
    totals = {}
    token = _totals.set(totals)
    try:
        yield
    finally:
        _totals.reset(token)
        for name, (count, seconds, failures) in totals.items():
            print(f"[Timing] platform={platform} scope={scope} operation={name} "
                  f"count={count} total_seconds={seconds:.3f} failures={failures}",
                  file=sys.stderr, flush=True)


@contextmanager
def accumulate(name):
    totals = _totals.get()
    if totals is None:
        yield
        return
    started = monotonic()
    failed = 1
    try:
        yield
        failed = 0
    finally:
        count, seconds, failures = totals.get(name, (0, 0.0, 0))
        totals[name] = (count + 1, seconds + monotonic() - started, failures + failed)


@contextmanager
def operation(platform, scope, name):
    started = monotonic()
    outcome = "failed"
    try:
        yield
        outcome = "completed"
    finally:
        print(f"[Timing] platform={platform} scope={scope} operation={name} "
              f"duration_seconds={monotonic() - started:.3f} outcome={outcome}",
              file=sys.stderr, flush=True)
