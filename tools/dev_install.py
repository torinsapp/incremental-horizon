"""Pack this mod folder as incremental.hmod into a Horizon profile and build its native mods.

    python -I tools/dev_install.py [--home <game folder>] [--instance <instance>] [--no-build]

The launcher builds the profile's enabled native mods, so the folder goes in as a source package,
the same thing a player installs. The launcher's program is looked for on the PATH, in the folder
its Windows setup uses and in Downloads; the environment variable HORIZON_LAUNCHER names another
place. Needs Python 3.10 or newer.
"""
import argparse, os, shutil, subprocess, sys, zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# The Horizon this mod is made for, the one `horizon` in horizon-mod.toml pins. On another one the
# launcher would build the game without the mod.
HORIZON = "nightly-2026-12-20-c666da0"
KEEP_TOP = {"horizon-mod.toml", "Cargo.toml", "Cargo.lock", "LICENSE", "README.md", "icon.png"}
KEEP_DIRS = ("src", "assets", "data")


def profile_home() -> Path:
    """The game folder of the launcher's IncrementalCraft profile, where the launcher keeps it by default."""
    if sys.platform == "win32":
        data = Path(os.environ["APPDATA"])
    elif sys.platform == "darwin":
        data = Path.home() / "Library" / "Application Support"
    else:
        data = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local" / "share")
    return data / "horizon" / "ports" / "incrementalcraft" / "home"


def launcher() -> str | None:
    if given := os.environ.get("HORIZON_LAUNCHER"):
        return given
    places = [Path.home() / "Downloads" / "horizon-launcher.exe"]
    if local := os.environ.get("LOCALAPPDATA"):
        places.insert(0, Path(local) / "Programs" / "Horizon Launcher" / "horizon-launcher.exe")
    return shutil.which("horizon-launcher") or next((str(p) for p in places if p.is_file()), None)


def pack(out: Path) -> int:
    files = [p for p in ROOT.iterdir() if p.is_file() and p.name in KEEP_TOP]
    for d in KEEP_DIRS:
        files += [p for p in (ROOT / d).rglob("*") if p.is_file() and not p.name.startswith(".")]
    out.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for p in sorted(files):
            info = zipfile.ZipInfo(p.relative_to(ROOT).as_posix(), date_time=(1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            z.writestr(info, p.read_bytes())
    return len(files)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--instance", default="port:incrementalcraft")
    ap.add_argument("--home", type=Path, default=profile_home(), help="the instance's game folder")
    ap.add_argument("--no-build", action="store_true")
    a = ap.parse_args()
    if not a.home.parent.is_dir():
        ap.error(f"there is no {a.home.parent}: import the pack in the launcher first, or name the game folder with --home")
    out = a.home / "horizon-native-mods" / "incremental.hmod"
    print(f"packed {pack(out)} files into {out}")
    toggles = a.home / "horizon-mods.txt"
    lines = toggles.read_text(encoding="utf-8").splitlines() if toggles.exists() else []
    if "mod.incremental:true" not in lines:
        lines = [l for l in lines if not l.startswith("mod.incremental:")] + ["mod.incremental:true"]
        toggles.write_text("\n".join(lines) + "\n", encoding="utf-8")
    if a.no_build:
        return 0
    program = launcher()
    if program is None or not Path(program).is_file():
        print(f"The launcher's program was not found{f' at {program}' if program else ''}, so nothing is built yet. "
              "Set the environment variable HORIZON_LAUNCHER to it and run this again.")
        return 1
    try:
        built = subprocess.call(
            [program, "native-build", "--instance", a.instance, "--version", HORIZON, "--trust-native-code"])
    except OSError as e:
        print(f"{program} could not be started ({e}), so nothing is built yet. "
              "Set the environment variable HORIZON_LAUNCHER to the launcher's program and run this again.")
        return 1
    if built:
        print(f"Not built, see the launcher's message above. The mod needs {HORIZON}, installed and prepared.")
    return built


if __name__ == "__main__":
    sys.exit(main())
