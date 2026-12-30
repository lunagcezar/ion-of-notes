#!/usr/bin/env bash
# Build a NativeActivity APK for Android tablets (spec-361, parity with PowerShell).
# Prerequisites: Android SDK + NDK side-by-side, JDK, Rust targets
# (`rustup target add aarch64-linux-android x86_64-linux-android`).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
abi="arm64-v8a"
profile="debug"
output="target/android/ion-of-notes.apk"
skip_cargo=0
while [ $# -gt 0 ]; do
    case "$1" in
        --abi|-Abi) abi="$2"; shift 2 ;;
        --profile|-Profile) profile="$2"; shift 2 ;;
        --output|-Output) output="$2"; shift 2 ;;
        --skip-cargo|-SkipCargo) skip_cargo=1; shift ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
case "$abi" in arm64-v8a|x86_64|both) ;; *) echo "invalid --abi: $abi" >&2; exit 2 ;; esac
case "$profile" in debug|release) ;; *) echo "invalid --profile: $profile" >&2; exit 2 ;; esac
sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Android/Sdk}}"
[ -d "$sdk" ] || { echo "Android SDK not found at $sdk" >&2; exit 1; }
ndk="${ANDROID_NDK_HOME:-}"
if [ -z "$ndk" ] && [ -d "$sdk/ndk" ]; then
    ndk="$(find "$sdk/ndk" -mindepth 1 -maxdepth 1 -type d | sort | tail -n 1)"
fi
[ -n "$ndk" ] && [ -d "$ndk" ] || { echo "Android NDK not installed under $sdk/ndk" >&2; exit 1; }
prebuilt="$(find "$ndk/toolchains/llvm/prebuilt" -mindepth 1 -maxdepth 1 -type d | head -n 1)"
[ -n "$prebuilt" ] && [ -d "$prebuilt/bin" ] || { echo "NDK LLVM toolchain not found under $ndk" >&2; exit 1; }
ext=""
if [ -x "$prebuilt/bin/aapt2" ] || [ -x "$prebuilt/bin/llvm-ar" ]; then ext=""; elif [ -x "$prebuilt/bin/llvm-ar.exe" ]; then ext=".exe"; fi
java_home="${JAVA_HOME:-}"
if [ -z "$java_home" ]; then
    java_bin="$(command -v java || true)"
    [ -n "$java_bin" ] && java_home="$(dirname "$(dirname "$(readlink -f "$java_bin")")")"
fi
[ -n "$java_home" ] || { echo "JAVA_HOME is not set" >&2; exit 1; }
keytool="$java_home/bin/keytool"
[ -x "$keytool" ] || keytool="$(command -v keytool || true)"
[ -n "$keytool" ] && [ -x "$keytool" ] || { echo "keytool not found" >&2; exit 1; }
platforms=("$sdk"/platforms/*)
android_jar="${platforms[${#platforms[@]}-1]}/android.jar"
[ -f "$android_jar" ] || { echo "android.jar not found under $sdk/platforms" >&2; exit 1; }
build_tools="$(find "$sdk/build-tools" -mindepth 1 -maxdepth 1 -type d | sort | grep -v -- '-rc' | tail -n 1 || true)"
[ -n "$build_tools" ] || build_tools="$(find "$sdk/build-tools" -mindepth 1 -maxdepth 1 -type d | sort | tail -n 1)"
aapt2="$build_tools/aapt2"; [ -x "$aapt2" ] || aapt2="$build_tools/aapt2${ext}"
zipalign="$build_tools/zipalign"; [ -x "$zipalign" ] || zipalign="$build_tools/zipalign${ext}"
apksigner="$build_tools/apksigner"; [ -x "$apksigner" ] || apksigner="$build_tools/apksigner${ext}"
d8="$build_tools/d8"; [ -x "$d8" ] || d8="$build_tools/d8${ext}"
for tool in "$aapt2" "$zipalign" "$apksigner" "$d8"; do
    [ -x "$tool" ] || { echo "Android build tool not found: $tool" >&2; exit 1; }
done
javac="$java_home/bin/javac"; [ -x "$javac" ] || javac="$(command -v javac || true)"
[ -n "$javac" ] && [ -x "$javac" ] || { echo "javac not found; JDK required" >&2; exit 1; }
export PATH="$java_home/bin:$PATH"
case "$abi" in
    arm64-v8a) abis=(arm64-v8a) ;;
    x86_64) abis=(x86_64) ;;
    *) abis=(arm64-v8a x86_64) ;;
esac
export ANDROID_NDK_HOME="$ndk" ANDROID_NDK_ROOT="$ndk"
for name in "${abis[@]}"; do
    case "$name" in
        arm64-v8a) target="aarch64-linux-android"; prefix="aarch64-linux-android" ;;
        x86_64) target="x86_64-linux-android"; prefix="x86_64-linux-android" ;;
    esac
    clang="$prebuilt/bin/${prefix}24-clang${ext}"
    clangxx="$prebuilt/bin/${prefix}24-clang++${ext}"
    ar="$prebuilt/bin/llvm-ar${ext}"
    [ -x "$clang" ] || { echo "NDK clang not found: $clang" >&2; exit 1; }
    var="$(printf '%s' "$target" | tr '-' '_')"
    export "CC_${var}=$clang" "CXX_${var}=$clangxx" "AR_${var}=$ar"
    export "CARGO_TARGET_$(printf '%s' "$target" | tr 'a-z-' 'A-Z_')_LINKER=$clang"
    if [ "$skip_cargo" -eq 0 ]; then
        args=(build --no-default-features --features android --lib --target "$target")
        if [ "$profile" = release ]; then args+=(--release); fi
        (cd "$root" && cargo "${args[@]}") || { echo "cargo build failed for $target" >&2; exit 1; }
    fi
    lib="$root/target/$target/$profile/libion_of_notes.so"
    [ -f "$lib" ] || { echo "Missing built library $lib" >&2; exit 1; }
done
work="$root/target/android"
mkdir -p "$work"
unsigned="$work/unsigned.apk"
aligned="$work/aligned.apk"
manifest="$root/android/AndroidManifest.xml"
rm -f "$unsigned"
classes_dir="$work/classes"
dex_dir="$work/dex"
rm -rf "$classes_dir" "$dex_dir"
mkdir -p "$classes_dir" "$dex_dir"
"$javac" -encoding UTF-8 --release 11 -classpath "$android_jar" -d "$classes_dir" \
    "$root/android/java/com/ionofnotes/app/IonActivity.java"
mapfile -t class_files < <(find "$classes_dir" -type f -name '*.class' | sort)
"$d8" --lib "$android_jar" --min-api 28 --output "$dex_dir" "${class_files[@]}"
[ -f "$dex_dir/classes.dex" ] || { echo "d8 did not produce classes.dex" >&2; exit 1; }
"$aapt2" link -o "$unsigned" -I "$android_jar" --manifest "$manifest" \
    --min-sdk-version 28 --target-sdk-version 36
# Add an ABI-ordered, uncompressed native library entry for each ABI and profile
# plus the compiled activity dex.
python3 - "$unsigned" "$root" "$profile" "$dex_dir/classes.dex" "${abis[@]}" <<'PY'
import sys, zipfile
from pathlib import Path
unsigned, root, profile, dex_path, *abis = sys.argv[1:]
root = Path(root)
with zipfile.ZipFile(unsigned, "a") as zf:
    for name in abis:
        target = "aarch64-linux-android" if name == "arm64-v8a" else "x86_64-linux-android"
        lib = root / "target" / target / profile / "libion_of_notes.so"
        entry = f"lib/{name}/libion_of_notes.so"
        info = zipfile.ZipInfo(entry)
        info.compress_type = zipfile.ZIP_STORED
        zf.writestr(info, lib.read_bytes())
    zf.write(dex_path, "classes.dex", compress_type=zipfile.ZIP_DEFLATED)
PY
"$zipalign" -f 4 "$unsigned" "$aligned"
keystore="$HOME/.android/debug.keystore"
if [ ! -f "$keystore" ]; then
    mkdir -p "$(dirname "$keystore")"
    "$keytool" -genkeypair -v -keystore "$keystore" -storepass android \
        -alias androiddebugkey -keypass android -keyalg RSA -keysize 2048 \
        -validity 10000 -dname 'CN=Android Debug,O=Android,C=US'
fi
out_path="$output"
case "$out_path" in /*) ;; *) out_path="$root/$out_path" ;; esac
mkdir -p "$(dirname "$out_path")"
"$apksigner" sign --ks "$keystore" --ks-pass pass:android --key-pass pass:android --out "$out_path" "$aligned"
"$apksigner" verify --verbose "$out_path"
echo "APK: $out_path"
