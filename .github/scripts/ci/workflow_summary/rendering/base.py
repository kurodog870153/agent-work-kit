from .evidence import evidence_section
from .markdown import HOSTS, heading, join, literal, matrix, results


def hosts(platforms, names):
    return tuple(tuple(row for row in platform.hosts if row.host == host and row.name in names)
                 for platform in platforms for host in ("codex", "claude"))


def base_section(data, index):
    base = data.base
    platforms = base.platforms
    package = join(
        heading(4, "Platform Validation", matrix(tuple(platform.package for platform in platforms))),
        heading(4, "Host Package Validation", matrix(hosts(platforms, ("Package Build", "Package Integrity")), HOSTS)),
        heading(4, "Installer Validation", matrix(tuple(platform.installer for platform in platforms))),
        heading(4, "Host Validation", matrix(hosts(platforms, ("Downloader E2E", "Installed Host Smoke")), HOSTS)),
        heading(4, "Package Checksum Verification", matrix(tuple((platform.checksum,) for platform in platforms))),
    )
    evidence, detail = evidence_section(data)
    return [join(
        heading(3, f"{index}.1 Preflight Validation",
                join(f"**Pinned Lean version:** {literal(base.lean_version)}", results(base.preflight))),
        heading(3, f"{index}.2 CLI Validation", matrix(tuple(platform.cli for platform in platforms))),
        heading(3, f"{index}.3 Package Validation", package),
        heading(3, f"{index}.4 Strict Evidence Validation", evidence),
    ), detail]
