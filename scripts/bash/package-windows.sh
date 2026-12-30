#!/usr/bin/env bash
# Package the Windows client and server executables (spec 0673; transactional
# staging and manifest identity in specs 0685/0686; emits manifest.json and
# SHA256SUMS via scripts/package_manifest.py).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
profile="release"
out_dir=""
skip_build=0
use_docker=0
tested_sha256=""
while [ $# -gt 0 ]; do
    case "$1" in
        --profile|-Profile) profile="$2"; shift 2 ;;
        --output-dir|-OutputDir) out_dir="$2"; shift 2 ;;
        --skip-build|-SkipBuild) skip_build=1; shift ;;
        --docker|-Docker) use_docker=1; shift ;;
        --tested-sha256|-TestedSha256) tested_sha256="$2"; shift 2 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
case "$profile" in release|debug) ;; *) echo "invalid --profile: $profile" >&2; exit 2 ;; esac
if [ -z "$out_dir" ]; then out_dir="dist/windows-x86_64"; fi
case "$out_dir" in /*) ;; *) out_dir="$root/$out_dir" ;; esac
cd "$root"
if [ -z "$tested_sha256" ]; then tested_sha256="${ION_OF_NOTES_TESTED_SHA256:-}"; fi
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
features="native-tray,postgres,redis"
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
        cargo build --locked \"\${flags[@]}\" --no-default-features --features $features --bin ion-of-notes-server --target $triple
        bash scripts/bash/package-windows.sh --profile '$profile' --output-dir /out/windows --skip-build --tested-sha256 '$tested_sha256'
    "
    [ -d "$container_out/windows" ] || { echo "missing packaged Windows output" >&2; exit 1; }
    stage_dir="${out_dir}.stage.$$"
    cleanup_stage() { rm -rf -- "$stage_dir" 2>/dev/null || true; }
    trap 'cleanup_stage; cleanup_container_out' EXIT
    rm -rf -- "$stage_dir"
    cp -R "$container_out/windows" "$stage_dir"
    archive_dir="${ION_OF_NOTES_DIST_DIR:-$root/dist}"
    mkdir -p "$archive_dir"
    archive_src="$(ls -1t "$container_out"/ion-of-notes-*.zip 2>/dev/null | head -1 || true)"
    [ -n "$archive_src" ] || { echo "missing Windows archive in container output" >&2; exit 1; }
    archive="$archive_dir/$(basename "$archive_src")"
    archive_tmp="$archive.tmp.$$"
    cp "$archive_src" "$archive_tmp"
    python3 scripts/package_publish.py --package "$stage_dir" --archive-temp "$archive_tmp" --output-dir "$out_dir" --archive "$archive"
    echo "package directory: $out_dir"
    echo "archive: $archive"
    exit 0
fi
profile_dir="$profile"
cargo_flags=()
if [ "$profile" = release ]; then cargo_flags+=(--release); fi
if [ "$skip_build" -eq 0 ]; then
    if [ "${#target_args[@]}" -eq 0 ]; then
        cargo build --locked "${cargo_flags[@]}" --bin ion-of-notes
        cargo build --locked "${cargo_flags[@]}" --no-default-features --features "$features" --bin ion-of-notes-server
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
        CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$linker" cargo build --locked "${cargo_flags[@]}" --no-default-features --features "$features" --bin ion-of-notes-server "${target_args[@]}"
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
stage_dir="${out_dir}.stage.$$"
cleanup() { rm -rf -- "$stage_dir" 2>/dev/null || true; }
trap cleanup EXIT
mkdir -p "$stage_dir/bin" "$stage_dir/share/ion-of-notes/vendor" "$stage_dir/share/licenses/ion-of-notes"
cp "$client" "$stage_dir/bin/ion-of-notes.exe"
cp "$server" "$stage_dir/bin/ion-of-notes-server.exe"
cp "$root/LICENSE" "$stage_dir/share/licenses/ion-of-notes/LICENSE"
cp "$root/THIRD_PARTY_NOTICES.md" "$stage_dir/share/licenses/ion-of-notes/THIRD_PARTY_NOTICES.md"
cp -R "$root/vendor/dictionaries" "$stage_dir/share/ion-of-notes/vendor/dictionaries"
version="$(python3 -c 'import re; print(re.search(r"^version = \"([^\"]+)\"", open("Cargo.toml").read(), re.M).group(1))')"
python3 scripts/package_manifest.py write --root "$root" --out "$stage_dir" \
    --platform windows --version "$version" --profile "$profile" --target "$triple" \
    --features "$features" --server-mode native \
    --tested-sha256 "$tested_sha256"
archive_dir="${ION_OF_NOTES_DIST_DIR:-$(dirname "$out_dir")}"
archive="$archive_dir/ion-of-notes-${version}-${triple}-${profile}.zip"
archive_tmp="${archive}.tmp.$$"
mkdir -p "$archive_dir"
python3 - "$stage_dir" "$archive_tmp" <<'PY'
import sys, zipfile
from pathlib import Path
stage, archive = Path(sys.argv[1]), Path(sys.argv[2])
with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as zf:
    for path in sorted(stage.rglob("*")):
        if path.is_file():
            zf.write(path, path.relative_to(stage).as_posix())
PY
python3 scripts/package_manifest.py verify --out "$stage_dir" --archive "$archive_tmp"
python3 scripts/package_publish.py --package "$stage_dir" --archive-temp "$archive_tmp" --output-dir "$out_dir" --archive "$archive"
trap - EXIT
echo "package directory: $out_dir"
echo "archive: $archive"
