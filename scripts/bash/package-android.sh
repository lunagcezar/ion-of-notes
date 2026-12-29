#!/usr/bin/env bash
# Package the Android client APK and headless server executable (spec 0673).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
profile="release"
abi="arm64-v8a"
out_dir=""
skip_build=0
while [ $# -gt 0 ]; do
    case "$1" in
        --profile|-Profile) profile="$2"; shift 2 ;;
        --abi|-Abi) abi="$2"; shift 2 ;;
        --output-dir|-OutputDir) out_dir="$2"; shift 2 ;;
        --skip-build|-SkipBuild) skip_build=1; shift ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
case "$profile" in release|debug) ;; *) echo "invalid --profile: $profile" >&2; exit 2 ;; esac
case "$abi" in arm64-v8a|x86_64) ;; *) echo "--abi must be arm64-v8a or x86_64" >&2; exit 2 ;; esac
if [ -z "$out_dir" ]; then out_dir="dist/android-$abi"; fi
case "$out_dir" in /*) ;; *) out_dir="$root/$out_dir" ;; esac
cd "$root"
if [ "$abi" = arm64-v8a ]; then target="aarch64-linux-android"; prefix="aarch64-linux-android"; else target="x86_64-linux-android"; prefix="x86_64-linux-android"; fi
sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Android/Sdk}}"
ndk="${ANDROID_NDK_HOME:-}"
if [ -z "$ndk" ] && [ -d "$sdk/ndk" ]; then ndk="$(find "$sdk/ndk" -mindepth 1 -maxdepth 1 -type d | sort | tail -n 1)"; fi
[ -n "$ndk" ] && [ -d "$ndk" ] || { echo "Android NDK not found; set ANDROID_NDK_HOME" >&2; exit 1; }
prebuilt="$(find "$ndk/toolchains/llvm/prebuilt" -mindepth 1 -maxdepth 1 -type d | head -n 1)"
ext=""; [ -x "$prebuilt/bin/llvm-ar" ] || ext=".exe"
export ANDROID_NDK_HOME="$ndk" ANDROID_NDK_ROOT="$ndk"
clang="$prebuilt/bin/${prefix}24-clang${ext}"
clangxx="$prebuilt/bin/${prefix}24-clang++${ext}"
ar="$prebuilt/bin/llvm-ar${ext}"
var="$(printf '%s' "$target" | tr '-' '_')"
export "CC_${var}=$clang" "CXX_${var}=$clangxx" "AR_${var}=$ar"
export "CARGO_TARGET_$(printf '%s' "$target" | tr 'a-z-' 'A-Z_')_LINKER=$clang"
rm -rf -- "$out_dir"
mkdir -p "$out_dir"
if [ "$skip_build" -eq 0 ]; then
    echo "== build Android client APK ($profile, $abi) =="
    bash scripts/bash/build-android.sh --abi "$abi" --profile "$profile" --output "$out_dir/ion-of-notes.apk"
    echo "== build Android server ($profile, $target) =="
    server_features="${ION_OF_NOTES_ANDROID_SERVER_FEATURES:-postgres,redis}"
    server_args=(build --locked --no-default-features --features "$server_features" --bin ion-of-notes-server --target "$target")
    if [ "$profile" = release ]; then server_args+=(--release); fi
    cargo "${server_args[@]}"
else
    echo "== reuse Android client APK already in $out_dir =="
fi
[ -f "$out_dir/ion-of-notes.apk" ] || { echo "missing Android client APK in $out_dir" >&2; exit 1; }
server_src="target/$target/$profile/ion-of-notes-server"
[ -x "$server_src" ] || { echo "missing Android server binary: $server_src" >&2; exit 1; }
cp "$server_src" "$out_dir/ion-of-notes-server"
mkdir -p "$out_dir/licenses"
cp "$root/LICENSE" "$out_dir/licenses/LICENSE"
cp "$root/THIRD_PARTY_NOTICES.md" "$out_dir/licenses/THIRD_PARTY_NOTICES.md"
version="$(python3 -c 'import re; print(re.search(r"^version = \"([^\"]+)\"", open("Cargo.toml").read(), re.M).group(1))')"
python3 - "$out_dir" "$version" "$abi" "$target" "$profile" <<'PY'
import datetime, hashlib, json, sys
from pathlib import Path
out, version, abi, target, profile = Path(sys.argv[1]), sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5]
artifacts = []
for path in sorted(out.rglob("*")):
    if not path.is_file() or path.name in {"manifest.json", "SHA256SUMS"}:
        continue
    rel = path.relative_to(out).as_posix()
    kind = "client" if rel.endswith(".apk") else ("server" if rel.endswith("ion-of-notes-server") else "support")
    artifacts.append({
        "name": path.name,
        "path": rel,
        "kind": kind,
        "size_bytes": path.stat().st_size,
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
    })
manifest = {
    "platform": "android",
    "abi": abi,
    "target": target,
    "profile": profile,
    "version": version,
    "generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "install": {
        "client": "adb install -r ion-of-notes.apk",
        "server": "adb push ion-of-notes-server /data/local/tmp/ && adb shell chmod 755 /data/local/tmp/ion-of-notes-server",
    },
    "artifacts": artifacts,
}
(out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
lines = []
for path in sorted(out.rglob("*")):
    if path.is_file() and path.name not in {"SHA256SUMS"}:
        lines.append(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.relative_to(out).as_posix()}")
(out / "SHA256SUMS").write_text("\n".join(lines) + "\n")
PY
archive="$root/dist/ion-of-notes-${version}-android-${abi}-${profile}.tar.gz"
mkdir -p "$(dirname "$archive")"
tar -czf "$archive" -C "$out_dir" .
echo "package directory: $out_dir"
echo "archive: $archive"
echo "client: $out_dir/ion-of-notes.apk"
echo "server: $out_dir/ion-of-notes-server"
