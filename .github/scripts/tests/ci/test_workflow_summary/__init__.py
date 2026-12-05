"""Tests discovered by the CI preflight."""
from pathlib import Path
import sys

CI_SCRIPTS = Path(__file__).resolve().parents[3] / "ci"
sys.path.insert(0, str(CI_SCRIPTS))
