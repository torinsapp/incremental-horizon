"""Pack this mod folder as incremental.hmod into a Horizon instance and build its native mods.

    python -I tools/dev_install.py [--instance incrementalcraft-horizon] [--no-build]

The launcher builds the instance's enabled native mods, so the folder goes in as a source package,
the same thing a player installs.
"""
import argparse, os, subprocess, sys, zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LAUNCHER = Path(os.environ.get("HORIZON_LAUNCHER", str(Path.home() / "Downloads" / "horizon-launcher.exe")))
KEEP_TOP = {"horizon-mod.toml", "Cargo.toml", "Cargo.lock", "LICENSE", "README.md", "icon.png"}
KEEP_DIRS = ("src", "assets", "data")


def pack(out: Path) -> int:
    files = [p for p in ROOT.iterdir() if p.is_file() and p.name in KEEP_TOP]
    for d in KEEP_DIRS:
        files += [p for p in (ROOT / d).rglob("*") if p.is_file()]
    out.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for p in sorted(files):
            info = zipfile.ZipInfo(p.relative_to(ROOT).as_posix(), date_time=(1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            z.writestr(info, p.read_bytes())
    return len(files)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--instance", default="incrementalcraft-horizon")
    ap.add_argument("--home", default=os.path.expandvars(r"%APPDATA%\horizon\instances\incrementalcraft-horizon"))
    ap.add_argument("--no-build", action="store_true")
    a = ap.parse_args()
    home = Path(a.home)
    n = pack(home / "horizon-native-mods" / "incremental.hmod")
    print(f"packed {n} files into {home / 'horizon-native-mods' / 'incremental.hmod'}")
    toggles = home / "horizon-mods.txt"
    lines = toggles.read_text(encoding="utf-8").splitlines() if toggles.exists() else []
    if "mod.incremental:true" not in lines:
        lines = [l for l in lines if not l.startswith("mod.incremental:")] + ["mod.incremental:true"]
        toggles.write_text("\n".join(lines) + "\n", encoding="utf-8")
    if a.no_build:
        return 0
    return subprocess.call([str(LAUNCHER), "native-build", "--instance", a.instance, "--trust-native-code"])


if __name__ == "__main__":
    sys.exit(main())
