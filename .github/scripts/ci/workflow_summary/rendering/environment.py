from ..models.provenance import Availability
from .markdown import PLATFORMS, Detail, display, heading, join, literal, source_link, table


CLI = (
    ("Runner OS", "runner_os"), ("CPU Architecture", "runner_arch"), ("Runner Image", "runner_image"),
    ("Python Version", "python_version"),
    ("Rust Toolchain", "toolchain"), ("Rust Compiler", "rustc"), ("Cargo", "cargo"), ("Target Triple", "target"),
)
PACKAGE = (
    ("Runner Label", "runner_label"), ("Runner OS", "runner_os"), ("CPU Architecture", "cpu_architecture"),
    ("Runner Image", "runner_image_name"), ("Image Version", "runner_image_version"), ("OS Name", "os_name"),
    ("OS Version", "os_version"), ("OS Build", "os_build"),
)


def environment_section(data, index):
    def runner(field, rows):
        values = [getattr(platform, field) for platform in data.base.platforms]
        return table(("Field", *PLATFORMS), (
            (label, *(display(item, lambda fields: literal(dict(fields).get(key))) for item in values))
            for label, key in rows
        )), any(item.availability is Availability.UNAVAILABLE or (
            item.value is not None and any(key not in dict(item.value) for _, key in rows)) for item in values)

    cli, cli_abnormal = runner("cli_environment", CLI)
    package, package_abnormal = runner("package_environment", PACKAGE)
    runtimes = (data.base.preflight_python, *(item.package_python for item in data.base.platforms))
    runtime_table = table(("Runner", "Python Version"), (
        (label, display(runtime, literal) if runtime is not None else "Unavailable")
        for label, runtime in zip(("Preflight", *(f"{name} Package" for name in PLATFORMS)), runtimes, strict=True)
    ))
    return [Detail("Detailed Runner Environment", join(
        heading(3, "Python Runtime", runtime_table),
        heading(3, "CLI Runner", cli), heading(3, "Package Runner", package),
    ), len(CLI) + len(PACKAGE) + len(runtimes), source_link(data.context), cli_abnormal or package_abnormal
       or any(item and item.availability is Availability.UNAVAILABLE for item in runtimes))]
