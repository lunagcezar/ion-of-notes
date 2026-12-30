#!/usr/bin/env bash
# Package the Android client APK and headless server executable (spec 0673,
# transactional staging and manifest identity in specs 0685/0686).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
profile="release"
abi="arm64-v8a"
out_dir=""
skip_build=0
tested_sha256=""
while [ $# -gt 0 ]; do
    case "$1" in
        --profile|-Profile) profile="$2"; shift 2 ;;
        --abi|-Abi) abi="$2"; shift 2 ;;
        --output-dir|-OutputDir) out_dir="$2"; shift 2 ;;
        --skip-build|-SkipBuild) skip_build=1; shift ;;
        --tested-sha256|-TestedSha256) tested_sha256="$2"; shift 2 ;;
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

stage_dir="${out_dir}.stage.$$"
cleanup() {
    rm -rf -- "$stage_dir" 2>/dev/null || true
}
trap cleanup EXIT
mkdir -p "$stage_dir"

if [ "$skip_build" -eq 0 ]; then
    echo "== build Android client APK ($profile, $abi) =="
    bash scripts/bash/build-android.sh --abi "$abi" --profile "$profile" --output "$stage_dir/ion-of-notes.apk"
    echo "== build Android server ($profile, $target) =="
    server_features="${ION_OF_NOTES_ANDROID_SERVER_FEATURES:-postgres,redis}"
    server_args=(build --locked --no-default-features --features "$server_features" --bin ion-of-notes-server --target "$target")
    if [ "$profile" = release ]; then server_args+=(--release); fi
    cargo "${server_args[@]}"
else
    echo "== reuse Android client APK already in $out_dir =="
    server_features="${ION_OF_NOTES_ANDROID_SERVER_FEATURES:-postgres,redis}"
    existing_apk="$out_dir/ion-of-notes.apk"
    [ -f "$existing_apk" ] || { echo "missing Android client APK in $out_dir" >&2; exit 1; }
    cp "$existing_apk" "$stage_dir/ion-of-notes.apk"
fi
server_src="target/$target/$profile/ion-of-notes-server"
[ -x "$server_src" ] || { echo "missing Android server binary: $server_src" >&2; exit 1; }
cp "$server_src" "$stage_dir/ion-of-notes-server"
mkdir -p "$stage_dir/licenses"
cp "$root/LICENSE" "$stage_dir/licenses/LICENSE"
cp "$root/THIRD_PARTY_NOTICES.md" "$stage_dir/licenses/THIRD_PARTY_NOTICES.md"
version="$(python3 -c 'import re; print(re.search(r"^version = \"([^\"]+)\"", open("Cargo.toml").read(), re.M).group(1))')"
if [ -z "$tested_sha256" ]; then
    tested_sha256="${ION_OF_NOTES_TESTED_SHA256:-}"
fi
python3 scripts/package_manifest.py write --root "$root" --out "$stage_dir" \
    --platform android --version "$version" --profile "$profile" --target "$target" \
    --abi "$abi" --features "$server_features" --server-mode native \
    --tested-sha256 "$tested_sha256" \
    --install "adb install -r ion-of-notes.apk"
# Writes manifest.json and SHA256SUMS inside the staged package.
archive_dir="${ION_OF_NOTES_DIST_DIR:-$root/dist}"
archive="$archive_dir/ion-of-notes-${version}-android-${abi}-${profile}.tar.gz"
archive_tmp="${archive}.tmp.$$"
mkdir -p "$archive_dir"
tar -czf "$archive_tmp" -C "$stage_dir" .
python3 scripts/package_manifest.py verify --out "$stage_dir" --archive "$archive_tmp"
python3 scripts/package_publish.py --package "$stage_dir" --archive-temp "$archive_tmp" --output-dir "$out_dir" --archive "$archive"
trap - EXIT
echo "package directory: $out_dir"
echo "archive: $archive"
echo "client: $out_dir/ion-of-notes.apk"
echo "server: $out_dir/ion-of-notes-server"
