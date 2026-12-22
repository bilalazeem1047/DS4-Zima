"""Validate the shared layout of the installer and portable packages."""

from pathlib import Path


APPLICATION_FILES = (
    "DS4Windows.dll",
    "DS4Windows.deps.json",
    "DS4Windows.runtimeconfig.json",
)
# Required by both publish modes. A self-contained publish also carries the
# runtime host; a framework-dependent one must not carry any part of it.
RUNTIME_FILES = {
    "Runtime/BouncyCastle.Cryptography.dll",
    *(f"Runtime/{name}" for name in APPLICATION_FILES),
}
SELF_CONTAINED_FILES = (
    "Runtime/coreclr.dll",
    "Runtime/hostfxr.dll",
    "Runtime/hostpolicy.dll",
)


def validate_runtime_layout(root: Path) -> None:
    unexpected = sorted(
        path.name for path in root.iterdir()
        if path.suffix.casefold() == ".dll" or path.name.casefold() in
        {name.casefold() for name in APPLICATION_FILES}
    )
    if unexpected:
        raise SystemExit("Unexpected top-level runtime files: " + ", ".join(unexpected))
    present = [name for name in SELF_CONTAINED_FILES if (root / name).is_file()]
    if present and len(present) != len(SELF_CONTAINED_FILES):
        missing = sorted(set(SELF_CONTAINED_FILES) - set(present))
        raise SystemExit("Incomplete self-contained runtime; missing: " + ", ".join(missing))
