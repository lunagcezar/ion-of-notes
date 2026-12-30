#!/usr/bin/env bash
# Package the Windows client and server executables (spec 0673).
# On Windows this builds natively. From Linux/macOS it cross-compiles with a
# MinGW-w64 GNU toolchain (or --docker with the bundled Rust+MinGW image).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
profile="release"
out_dir=""
skip_build=0
use_docker=0
while [ $# -gt 0 ]; do
    case "$1" in
        --profile|-Profile) profile="$2"; shift 2 ;;
        --output-dir|-OutputDir) out_dir="$2"; shift 2 ;;
        --skip-build|-SkipBuild) skip_build=1; shift ;;
        --docker|-Docker) use_docker=1; shift ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
case "$profile" in release|debug) ;; *) echo "invalid --profile: $profile" >&2; exit 2 ;; esac
if [ -z "$out_dir" ]; then out_dir="dist/windows-x86_64"; fi
case "$out_dir" in /*) ;; *) out_dir="$root/$out_dir" ;; esac
cd "$root"
uname_s="$(uname -s 2>/dev/null || echo Windows)"
if [ "$uname_s" = "Windows" ] || [ "${OS:-}" = "Windows_NT" ]; then
    triple="x86_64-pc-windows-msvc"
    target_args=()
    exe=".exe"
else
    triple="${ION_OF_NOTES_WINDOWS_TARGET:-x86_64-pc-windows-gnu}"
    target_args=(--target "$triple")
    exe=".exe"
fi
if [ "$use_docker" -eq 1 ]; then
    image="ion-of-notes-windows-builder:local"
    docker build -f packaging/windows/Dockerfile -t "$image" .
    container_out="$(mktemp -d "${TMPDIR:-/tmp}/ion-win-dist-XXXXXX")"
    cleanup_container_out() {
        if ! rm -rf -- "$container_out" 2>/dev/null; then
            # Files written by the container are root-owned on Linux; remove
            # them from inside the same image before removing the directory.
            docker run --rm -v "$container_out:/out" "$image" bash -c 'rm -rf /out/*' >/dev/null 2>&1 || true
            rm -rf -- "$container_out" 2>/dev/null || true
        fi
    }
    trap cleanup_container_out EXIT
    docker run --rm -v "$root:/src" -v "$container_out:/out" "$image" bash -c "
        set -euo pipefail
        export PATH="/usr/local/cargo/bin:$PATH"
        cd /src
        flags=(); [ '$profile' = release ] && flags+=(--release)
        cargo build --locked \"\${flags[@]}\" --bin ion-of-notes --target $triple
        cargo build --locked \"\${flags[@]}\" --no-default-features --features native-tray,postgres,redis --bin ion-of-notes-server --target $triple
        bash scripts/bash/package-windows.sh --profile '$profile' --output-dir /out/windows --skip-build
    "
    rm -rf -- "$out_dir"
    cp -R "$container_out/windows" "$out_dir"
    mkdir -p "$root/dist"
    cp "$container_out"/ion-of-notes-*.zip "$root/dist/" 2>/dev/null || true
    echo "package directory: $out_dir"
    archive="$(ls -1t "$root"/dist/ion-of-notes-*-"$profile".zip 2>/dev/null | head -1 || true)"
    [ -z "$archive" ] || echo "archive: $archive"
    exit 0
fi
profile_dir="$profile"
cargo_flags=()
if [ "$profile" = release ]; then cargo_flags+=(--release); fi
if [ "$skip_build" -eq 0 ]; then
    if [ "${#target_args[@]}" -eq 0 ]; then
        cargo build --locked "${cargo_flags[@]}" --bin ion-of-notes
        cargo build --locked "${cargo_flags[@]}" --no-default-features --features native-tray,postgres,redis --bin ion-of-notes-server
        artifact_root="$root/target/$profile_dir"
    else
        linker="${CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER:-}"
        if [ -z "$linker" ]; then linker="$(command -v x86_64-w64-mingw32-gcc || true)"; fi
        if [ -z "$linker" ]; then
            echo "Windows cross-build needs a MinGW-w64 linker (x86_64-w64-mingw32-gcc), ION_OF_NOTES_WINDOWS_LINKER/CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER, or --docker." >&2
            exit 1
        fi
        rustup target add "$triple" >/dev/null 2>&1 || true
        echo "== build Windows client ($profile, $triple) =="
        CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$linker" cargo build --locked "${cargo_flags[@]}" --bin ion-of-notes "${target_args[@]}"
        echo "== build Windows server ($profile, $triple) =="
        CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$linker" cargo build --locked "${cargo_flags[@]}" --no-default-features --features native-tray,postgres,redis --bin ion-of-notes-server "${target_args[@]}"
        artifact_root="$root/target/$triple/$profile_dir"
    fi
else
    artifact_root="$root/target/$profile_dir"
    if [ "${#target_args[@]}" -gt 0 ]; then artifact_root="$root/target/$triple/$profile_dir"; fi
fi
client="$artifact_root/ion-of-notes$exe"
server="$artifact_root/ion-of-notes-server$exe"
[ -f "$client" ] || { echo "missing Windows client binary: $client" >&2; exit 1; }
[ -f "$server" ] || { echo "missing Windows server binary: $server" >&2; exit 1; }
rm -rf -- "$out_dir"
mkdir -p "$out_dir/bin" "$out_dir/share/ion-of-notes/vendor" "$out_dir/share/licenses/ion-of-notes"
cp "$client" "$out_dir/bin/ion-of-notes.exe"
cp "$server" "$out_dir/bin/ion-of-notes-server.exe"
cp "$root/LICENSE" "$out_dir/share/licenses/ion-of-notes/LICENSE"
cp "$root/THIRD_PARTY_NOTICES.md" "$out_dir/share/licenses/ion-of-notes/THIRD_PARTY_NOTICES.md"
cp -R "$root/vendor/dictionaries" "$out_dir/share/ion-of-notes/vendor/dictionaries"
version="$(python3 -c 'import re; print(re.search(r"^version = \"([^\"]+)\"", open("Cargo.toml").read(), re.M).group(1))')"
archive="$(python3 - "$out_dir" "$version" "$triple" "$profile" <<'PY'
import datetime, hashlib, json, sys, zipfile
from pathlib import Path
out, version, triple, profile = Path(sys.argv[1]), sys.argv[2], sys.argv[3], sys.argv[4]
artifacts = []
for path in sorted(out.rglob("*")):
    if not path.is_file() or path.name in {"manifest.json", "SHA256SUMS"}:
        continue
    rel = path.relative_to(out).as_posix()
    kind = "client" if rel.endswith("bin/ion-of-notes.exe") else ("server" if rel.endswith("bin/ion-of-notes-server.exe") else "support")
    artifacts.append({
        "name": path.name,
        "path": rel,
        "kind": kind,
        "size_bytes": path.stat().st_size,
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
    })
manifest = {
    "platform": "windows",
    "target": triple,
    "profile": profile,
    "version": version,
    "generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "artifacts": artifacts,
}
(out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
lines = []
for path in sorted(out.rglob("*")):
    if path.is_file() and path.name not in {"SHA256SUMS"}:
        lines.append(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.relative_to(out).as_posix()}")
(out / "SHA256SUMS").write_text("\n".join(lines) + "\n")
archive = out.parent / f"ion-of-notes-{version}-{triple}-{profile}.zip"
with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as zf:
    for path in sorted(out.rglob("*")):
        if path.is_file():
            zf.write(path, path.relative_to(out).as_posix())
print(archive)
PY
)"
echo "package directory: $out_dir"
echo "archive: $archive"
