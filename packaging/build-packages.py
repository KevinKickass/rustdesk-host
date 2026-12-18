"""Build installers from the same binaries as the portable host artifacts."""

import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "target/host-packages"


def host_version():
    with open("Cargo.toml", "rb") as manifest:
        version = tomllib.load(manifest)["package"]["version"]
    updater = Path("src/host/update.rs").read_text(encoding="utf-8")
    match = re.search(r'^const TAG: .*"-host\.(\d+)"\);$', updater, re.MULTILINE)
    if not match:
        raise ValueError("Cannot determine the host revision from the updater tag")
    return version, int(match[1])


def linux(work, version, revision):
    os.umask(0o022)
    stage = work / "root"
    for src, dst, mode in [
        ("target/host-release/rustdesk-host", "usr/lib/rustdesk-host/rustdesk-host", 0o755),
        ("target/host-release/libsciter-gtk.so", "usr/lib/rustdesk-host/libsciter-gtk.so", 0o755),
        ("packaging/rustdesk-host.service", "usr/lib/systemd/system/rustdesk-host.service", 0o644),
        ("packaging/rustdesk-host.desktop", "usr/share/applications/rustdesk-host.desktop", 0o644),
        ("res/128x128.png", "usr/share/icons/hicolor/128x128/apps/rustdesk-host.png", 0o644),
        ("LICENCE", "usr/share/doc/rustdesk-host/copyright", 0o644),
    ]:
        dest = stage / dst
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src, dest)
        dest.chmod(mode)
    (stage / "usr/bin").mkdir()
    (stage / "usr/bin/rustdesk-host").symlink_to("../lib/rustdesk-host/rustdesk-host")

    subprocess.run([
        "rpmbuild", "-bb", "--define", f"_topdir {work}",
        "--define", f"_tmppath {work}", "--define", f"host_version {version}",
        "--define", f"host_revision {revision}", "packaging/rustdesk-host.spec",
    ], env=dict(os.environ, HOST_STAGE=str(stage)), check=True)
    rpm = work / f"RPMS/x86_64/rustdesk-host-{version}-{revision}.x86_64.rpm"

    debian = stage / "DEBIAN"
    shutil.copytree("packaging/debian", debian)
    control = debian / "control"
    control.write_text(control.read_text().replace("@VERSION@", f"{version}-{revision}"))
    deb = work / f"rustdesk-host_{version}-{revision}_amd64.deb"
    subprocess.run(["dpkg-deb", "--root-owner-group", "--build", stage, deb], check=True)
    for package in (rpm, deb):
        package.replace(OUTPUT / package.name)


def windows(work, version, revision, wix):
    # Windows Installer compares only three fields, with 16 bits for the last.
    major, minor, patch = map(int, version.split("."))
    build = patch * 100 + revision
    if revision >= 100 or build > 65535:
        raise ValueError("Host version exceeds the MSI version range")
    tag = f"v{version}-host.{revision}"
    license_file = work / "license.rtf"
    text = Path("LICENCE").read_text(encoding="ascii")
    text = text.replace("\\", "\\\\").replace("{", "\\{").replace("}", "\\}")
    license_file.write_text(
        r"{\rtf1\ansi\b RustDesk Host " + tag + r" by KevinKickass\b0\par "
        r"Setup installs and starts a Windows service for incoming remote access. "
        r"Open RustDesk Host from the Start menu to configure the permanent password.\par\par "
        + text.replace("\n", "\\par\n") + "}", encoding="ascii",
    )
    obj = work / "host.wixobj"
    msi = work / f"rustdesk-host-{tag}-x86.msi"
    subprocess.run([
        wix / "candle.exe", "-nologo", "-arch", "x86",
        f"-dVersion={major}.{minor}.{build}", f"-dHostTag={tag}",
        f"-dLicense={license_file}", "-out", obj, "packaging/rustdesk-host.wxs",
    ], check=True)
    subprocess.run([
        wix / "light.exe", "-nologo", "-ext", "WixUIExtension", "-cultures:en-us",
        "-out", msi, obj,
    ], check=True)
    msi.replace(OUTPUT / msi.name)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="platform", required=True)
    commands.add_parser("linux")
    commands.add_parser("windows").add_argument("wix", type=Path, help="WiX 3 tools directory")
    args = parser.parse_args()
    os.chdir(ROOT)
    OUTPUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=OUTPUT) as tmp:
        if args.platform == "linux":
            linux(Path(tmp), *host_version())
        else:
            windows(Path(tmp), *host_version(), args.wix)
