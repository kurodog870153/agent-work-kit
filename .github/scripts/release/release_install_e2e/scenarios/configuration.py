"""Global Instructions, custom bases and preservation of unknown content."""

import json

from host_simulation.installed_entry import read_installed_entry

from ..layout import HostLayout
from ..verification import assert_failed, assert_installation, assert_installed_resolution, assert_success


def select_global_instructions(package, script, layout, info, run_installer):
    home = layout.home
    assert_success(run_installer(script, home, ["--non-interactive", "--global-instructions", "yes"]))
    assert_installation(layout, info, global_instructions=True)
    if layout.global_file.read_bytes() != (package / "instructions/global-instructions.md").read_bytes():
        raise AssertionError("Global Instructions were not installed from the package")
    assert_success(run_installer(script, home, ["--non-interactive", "--global-instructions", "yes"]))
    assert_installation(layout, info, global_instructions=True)


def preserve_unknown_content(script, root, host, platform, common, run_installer):
    unknown = root / "unknown content"
    unknown.mkdir()
    unknown_layout = HostLayout(unknown, host, platform)
    (unknown_layout.skills / "work").mkdir(parents=True)
    marker = unknown_layout.skills / "work" / "mine.txt"
    marker.write_text("keep", encoding="utf-8")
    before = unknown_layout.snapshot()
    assert_failed(run_installer(script, unknown, common))
    if marker.read_text(encoding="utf-8") != "keep" or unknown_layout.snapshot() != before or unknown_layout.state.exists():
        raise AssertionError("an unknown Skills directory was changed or taken over")
    stale = root / "invalid state"
    stale.mkdir()
    stale_layout = HostLayout(stale, host, platform)
    stale_layout.install.mkdir(parents=True)
    stale_layout.state.write_text("{\"status\": \"installed\"}\n", encoding="utf-8")
    before = stale_layout.snapshot()
    assert_failed(run_installer(script, stale, common))
    if stale_layout.snapshot() != before or (stale_layout.skills / "work").exists():
        raise AssertionError("an invalid state was repaired or taken over")


def install_custom_base(script, default, custom, info, common, run_installer):
    custom_home = custom.home
    custom_options = [*common, "--base-dir", str(custom.base_dir)]
    assert_success(run_installer(script, custom_home, custom_options))
    entries = assert_installation(custom, info, global_instructions=False)
    assert_installed_resolution(entries, custom.home)
    if default.discovery.exists():
        raise AssertionError("custom installation created Host Skills in the user's Home")
    original_state = custom.state.read_bytes()
    for field, value in (("base_dir", str(custom_home)), ("host", "claude" if custom.host == "codex" else "codex")):
        state = json.loads(original_state)
        state[field] = value
        custom.state.write_text(json.dumps(state), encoding="utf-8")
        before_rejection = custom.snapshot()
        result = run_installer(script, custom_home, custom_options)
        assert_failed(result)
        if b"install state belongs to another Host or installation directory" not in result[1] + result[2]:
            raise AssertionError(f"installer did not reject the mismatched State {field}: {result!r}")
        if custom.snapshot() != before_rejection:
            raise AssertionError(f"rejected State {field} changed the custom installation")
    custom.state.write_bytes(original_state)
    before_custom = custom.snapshot()
    assert_success(run_installer(script, custom_home, common))
    assert_installation(default, info, global_instructions=False)
    if custom.snapshot() != before_custom:
        raise AssertionError("default install changed custom installation")
    before_default = default.snapshot()
    assert_success(run_installer(script, custom_home, custom_options))
    assert_installation(custom, info, global_instructions=False)
    if default.snapshot() != before_default:
        raise AssertionError("custom reinstall changed the default installation")
    verify_discovery_identity(default, custom)


def verify_discovery_identity(default, custom):
    before = (default.snapshot(), custom.snapshot())
    diagnostic = "discovery directory does not match installation State"
    for name in ("work", "tooling"):
        entry = default.discovery / name / "SKILL.md"
        original = entry.read_bytes()
        try:
            entry.write_bytes((custom.discovery / name / "SKILL.md").read_bytes())
            try:
                read_installed_entry(default.discovery, name)
            except AssertionError as error:
                if str(error) != diagnostic:
                    raise
            else:
                raise AssertionError("accepted entry pointing to another installation")
        finally:
            entry.write_bytes(original)
        for layout in (default, custom):
            if read_installed_entry(layout.discovery, name)["state"] != layout.state:
                raise AssertionError("restored entry belongs to another installation")
    if (default.snapshot(), custom.snapshot()) != before:
        raise AssertionError("discovery identity check changed the installations")
