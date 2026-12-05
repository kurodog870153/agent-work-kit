from ..models.provenance import Availability
from .markdown import PLATFORMS, Detail, display, heading, join, literal, source_link, table


RUST = (
    ("Runner OS", "runner_os"), ("CPU Architecture", "runner_arch"), ("Runner Image", "runner_image"),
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

    rust, rust_abnormal = runner("rust_environment", RUST)
    package, package_abnormal = runner("package_environment", PACKAGE)
    return [Detail("Detailed Runner Environment", join(
        heading(3, "Rust Runner", rust), heading(3, "Package Runner", package),
    ), len(RUST) + len(PACKAGE), source_link(data.context), rust_abnormal or package_abnormal)]
