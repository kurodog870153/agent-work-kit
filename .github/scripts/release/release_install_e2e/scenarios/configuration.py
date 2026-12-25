"""Global Instructions and custom installation bases."""

import json
from copy import copy

from host_simulation.installed_entry import read_installed_entry

from ..layout import HostLayout
from ..verification import assert_cli_help, assert_failed, assert_installation, assert_installed_resolution, assert_rendered_global, assert_success
from .coexistence import HOST_LANGUAGES


def verify_initial_response_language(script, root, host, platform, info, expected_skills, run_installer):
    for case, answers, enabled, language in (
        ("disabled", "n\ny\n", False, "auto"),
        ("default", "y\n\ny\n", True, "auto"),
        ("explicit", "y\nEnglish (UK)\ny\n", True, "English (UK)"),
    ):
        home = root / f"interactive first install {case}"
        home.mkdir()
        layout = HostLayout(home, host, platform)
        options = ["--base-dir", str(home), "--instructions-dir", str(layout.global_dir)]
        result = run_installer(script, home, options, answers=answers)
        assert_success(result)
        assert_installation(layout, info, expected_skills, global_instructions=enabled, response_language=language)

    print("[PASS] First interactive response language", flush=True)


def select_global_instructions(package, script, layout, info, expected_skills, run_installer):
    home = layout.home
    assert_success(run_installer(script, home, ["--non-interactive", "--global-instructions", "yes"]))
    assert_installation(layout, info, expected_skills, global_instructions=True)
    template = (package / "instructions/global-instructions.md").read_bytes()
    assert_rendered_global(template, layout.global_file.read_bytes(), "auto")
    language = "日本語 (JP)"
    global_options = ["--non-interactive", "--global-instructions", "yes"]
    assert_success(run_installer(script, home, [*global_options, "--response-language", language]))
    assert_installation(layout, info, expected_skills, global_instructions=True, response_language=language)
    updated = layout.global_file.read_bytes()
    assert_rendered_global(template, updated, language)
    assert_success(run_installer(script, home, global_options))
    assert_installation(layout, info, expected_skills, global_instructions=True, response_language=language)
    assert_success(run_installer(script, home, ["--non-interactive", "--global-instructions", "no"]))
    assert_installation(layout, info, expected_skills, global_instructions=False, response_language=language, retained_global=updated)
    interactive = ["--base-dir", str(layout.base_dir), "--global-instructions", "yes",
                   "--instructions-dir", str(layout.global_dir)]
    assert_success(run_installer(script, home, interactive, answers="\ny\n"))
    observed = layout.observe()
    assert_installation(layout, info, expected_skills, global_instructions=True, response_language=language,
                        observation=observed)
    before_cancel = observed.entries
    cancelled = run_installer(script, home, interactive, answers="English (UK)\nn\n")
    assert_failed(cancelled)
    if b"installation cancelled" not in cancelled[1] + cancelled[2] or layout.snapshot() != before_cancel:
        raise AssertionError("cancellation failed to preserve the installed response language")
    assert_success(run_installer(script, home, interactive, answers="English (UK)\ny\n"))
    assert_installation(layout, info, expected_skills, global_instructions=True, response_language="English (UK)")
    assert_success(run_installer(script, home, [*global_options, "--response-language", " AUTO "]))
    assert_installation(layout, info, expected_skills, global_instructions=True)
    assert_rendered_global(template, layout.global_file.read_bytes(), "auto")

    previous_global = layout.global_file.read_bytes()
    moved = copy(layout)
    moved.global_dir = home / "relocated global"
    moved.global_file = moved.global_dir / layout.global_file.name
    retention_notice = b"Previous Global Instructions may remain"
    moved_result = run_installer(script, home, [*global_options, "--instructions-dir", str(moved.global_dir)])
    assert_success(moved_result)
    if retention_notice not in moved_result[1] + moved_result[2] or layout.global_file.read_bytes() != previous_global:
        raise AssertionError("moving Global Instructions did not preserve and report the previous file")
    assert_installation(moved, info, expected_skills, global_instructions=True)
    assert_rendered_global(template, moved.global_file.read_bytes(), "auto")

    modified_global = b"# Global instructions maintained by the user\n"
    moved.global_file.write_bytes(modified_global)
    decline = ["--base-dir", str(layout.base_dir), "--global-instructions", "yes",
               "--instructions-dir", str(moved.global_dir), "--response-language", "auto"]
    declined = run_installer(script, home, decline, answers="n\ny\n")
    assert_success(declined)
    output = declined[1] + declined[2]
    if b"differs" not in output or retention_notice not in output or layout.global_file.read_bytes() != previous_global:
        raise AssertionError("declining Global replacement did not preserve and report the existing files")
    assert_installation(moved, info, expected_skills, global_instructions=False, retained_global=modified_global)
    print("[PASS] Global Instructions relocation and declined replacement", flush=True)


def install_custom_base(script, default, custom, info, expected_skills, common, run_installer, shared_cases, template):
    custom_home = custom.home
    custom_options = ["--non-interactive", "--global-instructions", "yes", "--base-dir", str(custom.base_dir)]
    language = HOST_LANGUAGES[custom.host]
    result = run_installer(script, custom_home, [*custom_options, "--response-language", language],
                           powershell_batch=script.suffix == ".bat")
    assert_success(result)
    entries = assert_installation(custom, info, expected_skills, global_instructions=True, response_language=language)
    global_bytes = custom.global_file.read_bytes()
    assert_rendered_global(template, global_bytes, language)
    assert_cli_help(custom.work)
    assert_installed_resolution(entries, custom.home)
    if default.discovery.exists():
        raise AssertionError("custom installation created Host Skills in the user's Home")
    before_custom = custom.snapshot()
    assert_success(run_installer(script, custom_home, common))
    assert_installation(default, info, expected_skills, global_instructions=False, retained_global=global_bytes)
    if shared_cases:
        verify_mismatched_state(script, default, custom.base_dir, info, expected_skills, common, run_installer, global_bytes)
    if custom.snapshot() != before_custom:
        raise AssertionError("default install changed custom installation")
    before_default = default.snapshot()
    assert_success(run_installer(script, custom_home, custom_options))
    assert_installation(custom, info, expected_skills, global_instructions=True, response_language=language)
    if default.snapshot() != before_default:
        raise AssertionError("custom reinstall changed the default installation")
    verify_discovery_identity(default, custom)


def verify_mismatched_state(script, layout, other_base, info, expected_skills, options, run_installer, global_bytes):
    original_state = layout.state.read_bytes()
    other_host = "claude" if layout.host == "codex" else "codex"
    for field, value in (("base_dir", str(other_base)), ("host", other_host)):
        state = json.loads(original_state)
        state[field] = value
        state["response_language"] = "French"
        layout.state.write_text(json.dumps(state), encoding="utf-8")
        assert_success(run_installer(script, layout.home, options))
        assert_installation(layout, info, expected_skills, global_instructions=False,
                            response_language="auto", retained_global=global_bytes)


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
