#!/usr/bin/env bash
# Android eframe/egui build preflight (spec-361, parity with PowerShell).
set -euo pipefail
sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Android/Sdk}}"
if [ ! -d "$sdk" ]; then
    echo "Android SDK not found. Set ANDROID_SDK_ROOT or install Android Studio command-line tools (docs/operations/android-build.md)." >&2
    exit 1
fi
echo "Android SDK: $sdk"
ndk="${ANDROID_NDK_HOME:-}"
if [ -z "$ndk" ] && [ -d "$sdk/ndk" ]; then
    ndk="$(find "$sdk/ndk" -mindepth 1 -maxdepth 1 -type d | sort | tail -n 1)"
fi
if [ -z "$ndk" ] || [ ! -d "$ndk/toolchains" ]; then
    echo "Android NDK is not installed under $sdk/ndk. Install 'NDK (Side by side)' with sdkmanager, set ANDROID_NDK_HOME, then retry." >&2
    echo "Required Rust target: aarch64-linux-android (rustup target add aarch64-linux-android)"
    echo "Candidate build tools to evaluate: cargo-apk (with Android Gradle project) or xbuild/cargo-ndk."
    exit 2
fi
echo "Android NDK: $ndk"
echo "Preflight OK. Build a signed tablet APK with: bash scripts/bash/build-android.sh --abi arm64-v8a|x86_64|both"
echo "Emulator/device runtime smoke still needs an installed system image/AVD; see docs/operations/android-build.md and ADR-022."
