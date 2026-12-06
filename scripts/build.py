#!/usr/bin/env python3
"""Cross-compile droidfacker for arm64-v8a + x86_64, verify 16 KB ELF alignment, and pack module zip."""

from __future__ import annotations

import argparse
import os
import platform
import shutil
import struct
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGETS = {
    "arm64-v8a": ("aarch64-linux-android", "aarch64-linux-android30-clang"),
    "x86_64": ("x86_64-linux-android", "x86_64-linux-android30-clang"),
}
MIN_PAGE_ALIGN = 0x4000  # 16 KB

UPDATE_BINARY = """#!/sbin/sh
umask 022
ui_print() { echo "$1"; }
require_new_magisk() {
  ui_print "*******************************"
  ui_print " Please install Magisk v20.4+  "
  ui_print " or KernelSU / APatch          "
  ui_print "*******************************"
  exit 1
}
OUTFD=$2
ZIPFILE=$3
mount /data 2>/dev/null
[ -f /data/adb/magisk/util_functions.sh ] || require_new_magisk
. /data/adb/magisk/util_functions.sh
[ $MAGISK_VER_CODE -lt 20400 ] && require_new_magisk
install_module
exit 0
"""

UPDATER_SCRIPT = "#MAGISK\n"


def find_cargo() -> str:
    cargo = shutil.which("cargo")
    if cargo:
        return cargo
    candidate = Path.home() / ".cargo" / "bin" / ("cargo.exe" if os.name == "nt" else "cargo")
    if candidate.is_file():
        return str(candidate)
    raise RuntimeError("cargo not found on PATH or ~/.cargo/bin")


def find_ndk(explicit: str | None) -> Path:
    candidates: list[Path] = []
    if explicit:
        candidates.append(Path(explicit))
    for env_var in ("ANDROID_NDK_HOME", "ANDROID_NDK_ROOT", "NDK_HOME"):
        val = os.environ.get(env_var)
        if val:
            candidates.append(Path(val))

    sdk_roots: list[Path] = []
    for env_var in ("ANDROID_HOME", "ANDROID_SDK_ROOT"):
        val = os.environ.get(env_var)
        if val:
            sdk_roots.append(Path(val))
    if os.name == "nt":
        local_app = os.environ.get("LOCALAPPDATA")
        if local_app:
            sdk_roots.append(Path(local_app) / "Android" / "Sdk")
    else:
        sdk_roots.append(Path.home() / "Android" / "Sdk")

    for sdk in sdk_roots:
        ndk_parent = sdk / "ndk"
        if ndk_parent.is_dir():
            versions = sorted(ndk_parent.iterdir(), reverse=True)
            candidates.extend(versions)

    for cand in candidates:
        if (cand / "toolchains" / "llvm" / "prebuilt").is_dir():
            return cand
    raise RuntimeError("Android NDK not found; set ANDROID_NDK_HOME or pass --ndk")


def host_prebuilt_dir(ndk: Path) -> Path:
    prebuilt = ndk / "toolchains" / "llvm" / "prebuilt"
    sys_name = platform.system().lower()
    preferred = {
        "windows": "windows-x86_64",
        "linux": "linux-x86_64",
        "darwin": "darwin-x86_64",
    }.get(sys_name, "linux-x86_64")
    direct = prebuilt / preferred
    if direct.is_dir():
        return direct
    for child in prebuilt.iterdir():
        if child.is_dir():
            return child
    raise RuntimeError(f"No LLVM prebuilt directory found under {prebuilt}")


def linker_path(bin_dir: Path, clang_name: str) -> Path:
    if os.name == "nt":
        cmd = bin_dir / f"{clang_name}.cmd"
        if cmd.is_file():
            return cmd
    p = bin_dir / clang_name
    if p.is_file():
        return p
    raise RuntimeError(f"Linker {clang_name} not found in {bin_dir}")


def verify_elf_16k_alignment(elf_path: Path) -> list[int]:
    """Parses ELF64 program headers and verifies every PT_LOAD p_align >= 0x4000."""
    data = elf_path.read_bytes()
    if len(data) < 64 or data[:4] != b"\x7fELF":
        raise RuntimeError(f"{elf_path} is not a valid ELF file")
    ei_class = data[4]
    if ei_class != 2:
        raise RuntimeError(f"{elf_path} is not ELF64 (class={ei_class})")
    e_phoff = struct.unpack_from("<Q", data, 32)[0]
    e_phentsize, e_phnum = struct.unpack_from("<HH", data, 54)

    aligns: list[int] = []
    for i in range(e_phnum):
        off = e_phoff + i * e_phentsize
        p_type = struct.unpack_from("<I", data, off)[0]
        if p_type == 1:  # PT_LOAD
            p_align = struct.unpack_from("<Q", data, off + 48)[0]
            aligns.append(p_align)
            if p_align < MIN_PAGE_ALIGN:
                raise RuntimeError(
                    f"{elf_path}: PT_LOAD[{i}] has p_align=0x{p_align:x} (< 0x{MIN_PAGE_ALIGN:x})"
                )
    if not aligns:
        raise RuntimeError(f"{elf_path}: no PT_LOAD segments found")
    return aligns


def read_module_version() -> str:
    prop = (ROOT / "module" / "module.prop").read_text(encoding="utf-8")
    for line in prop.splitlines():
        if line.startswith("version="):
            return line.split("=", 1)[1].strip()
    return "v0.0.0"


def configure_windows_msvc_env(env: dict[str, str]) -> None:
    """Populate PATH and LIB for MSVC host proc-macro builds if not already configured."""
    if os.name != "nt" or env.get("LIB"):
        return
    vs_root = Path(r"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC")
    sdk_root = Path(r"C:\Program Files (x86)\Windows Kits\10\Lib")
    if not vs_root.is_dir() or not sdk_root.is_dir():
        return
    msvc_dirs = sorted(vs_root.iterdir(), reverse=True)
    sdk_dirs = sorted(sdk_root.iterdir(), reverse=True)
    if not msvc_dirs or not sdk_dirs:
        return
    vc = msvc_dirs[0]
    sdk = sdk_dirs[0]
    host_bin = vc / "bin" / "Hostx64" / "x64"
    if host_bin.is_dir():
        env["PATH"] = str(host_bin) + os.pathsep + env.get("PATH", "")
    libs = [vc / "lib" / "x64", sdk / "um" / "x64", sdk / "ucrt" / "x64"]
    if all(p.is_dir() for p in libs):
        env["LIB"] = os.pathsep.join(str(p) for p in libs)


def build_targets(ndk: Path, profile: str, offline: bool) -> dict[str, tuple[Path, Path]]:
    cargo = find_cargo()
    bin_dir = host_prebuilt_dir(ndk) / "bin"
    env = os.environ.copy()
    cargo_bin = str(Path(cargo).parent)
    env["PATH"] = cargo_bin + os.pathsep + env.get("PATH", "")
    configure_windows_msvc_env(env)

    outputs: dict[str, tuple[Path, Path]] = {}
    for abi, (triple, clang_name) in TARGETS.items():
        linker = linker_path(bin_dir, clang_name)
        env_key = f"CARGO_TARGET_{triple.upper().replace('-', '_')}_LINKER"
        env[env_key] = str(linker)
        ar = bin_dir / ("llvm-ar.exe" if os.name == "nt" else "llvm-ar")
        if ar.is_file():
            env[f"CARGO_TARGET_{triple.upper().replace('-', '_')}_AR"] = str(ar)

        cmd = [cargo, "build", "--target", triple, "-p", "df-cli", "-p", "df-zygisk"]
        if profile == "release":
            cmd.append("--release")
        if offline:
            cmd.append("--offline")
        print(f"==> Building {abi} ({triple}) using {linker.name}")
        subprocess.run(cmd, cwd=ROOT, env=env, check=True)

        target_dir = ROOT / "target" / triple / profile
        cli_bin = target_dir / "droidfackerd"
        zygisk_so = target_dir / "libdroidfacker.so"
        for artifact in (cli_bin, zygisk_so):
            aligns = verify_elf_16k_alignment(artifact)
            hex_aligns = ", ".join(f"0x{a:x}" for a in aligns)
            print(f"    [OK 16KB] {artifact.name} ({abi}) PT_LOAD p_align=[{hex_aligns}]")
        outputs[abi] = (cli_bin, zygisk_so)

    return outputs


def write_lf_text(zf: zipfile.ZipFile, arcname: str, text: str, mode: int = 0o644) -> None:
    info = zipfile.ZipInfo(arcname)
    info.compress_type = zipfile.ZIP_DEFLATED
    info.external_attr = (0o100000 | mode) << 16
    lf_bytes = text.replace("\r\n", "\n").encode("utf-8")
    zf.writestr(info, lf_bytes)


def write_binary(zf: zipfile.ZipFile, arcname: str, path: Path, mode: int = 0o755) -> None:
    info = zipfile.ZipInfo(arcname)
    info.compress_type = zipfile.ZIP_DEFLATED
    info.external_attr = (0o100000 | mode) << 16
    zf.writestr(info, path.read_bytes())


def pack_zip(outputs: dict[str, tuple[Path, Path]], out_zip: Path) -> None:
    out_zip.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(out_zip, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        write_lf_text(zf, "META-INF/com/google/android/update-binary", UPDATE_BINARY, 0o755)
        write_lf_text(zf, "META-INF/com/google/android/updater-script", UPDATER_SCRIPT, 0o644)

        for fname, mode in [
            ("module.prop", 0o644),
            ("config.toml", 0o644),
            ("customize.sh", 0o755),
            ("post-fs-data.sh", 0o755),
            ("service.sh", 0o755),
            ("uninstall.sh", 0o755),
            ("susfs-boot-hook.sh", 0o755),
        ]:
            src = ROOT / "module" / fname
            write_lf_text(zf, fname, src.read_text(encoding="utf-8"), mode)

        for prof in sorted((ROOT / "profiles").glob("*.toml")):
            write_lf_text(zf, f"profiles/{prof.name}", prof.read_text(encoding="utf-8"), 0o644)

        webroot_dir = ROOT / "module" / "webroot"
        if webroot_dir.is_dir():
            for asset in sorted(webroot_dir.rglob("*")):
                if asset.is_file():
                    rel = asset.relative_to(webroot_dir).as_posix()
                    if asset.suffix.lower() in {".html", ".css", ".js", ".json", ".svg", ".txt"}:
                        write_lf_text(zf, f"webroot/{rel}", asset.read_text(encoding="utf-8"), 0o644)
                    else:
                        write_binary(zf, f"webroot/{rel}", asset, 0o644)

        for abi, (cli_bin, zygisk_so) in outputs.items():
            write_binary(zf, f"bin/{abi}/droidfackerd", cli_bin, 0o755)
            write_binary(zf, f"zygisk/{abi}.so", zygisk_so, 0o644)

    print(f"==> Packed module zip: {out_zip} ({out_zip.stat().st_size} bytes)")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--ndk", help="Path to Android NDK root")
    ap.add_argument("--debug", action="store_true", help="Build debug profile instead of release")
    ap.add_argument("--offline", action="store_true", help="Pass --offline to cargo")
    ap.add_argument("--out", help="Output zip path (default: dist/droidfacker-<version>.zip)")
    args = ap.parse_args()

    ndk = find_ndk(args.ndk)
    print(f"Using Android NDK: {ndk.name}")
    profile = "debug" if args.debug else "release"
    outputs = build_targets(ndk, profile, args.offline)

    version = read_module_version()
    out_zip = Path(args.out) if args.out else ROOT / "dist" / f"droidfacker-{version}.zip"
    pack_zip(outputs, out_zip)
    return 0


if __name__ == "__main__":
    sys.exit(main())
