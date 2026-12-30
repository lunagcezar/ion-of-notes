#!/usr/bin/env bash
# Package the Linux client and server binaries (spec 0673; transactional
# staging and manifest identity in specs 0685/0686; emits manifest.json and
# SHA256SUMS via scripts/package_manifest.py).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
profile="release"
out_dir=""
skip_build=0
docker_server=0
tested_sha256=""
while [ $# -gt 0 ]; do
    case "$1" in
        --profile|-Profile) profile="$2"; shift 2 ;;
        --output-dir|-OutputDir) out_dir="$2"; shift 2 ;;
        --skip-build|-SkipBuild) skip_build=1; shift ;;
        --docker-server|-DockerServer) docker_server=1; shift ;;
        --tested-sha256|-TestedSha256) tested_sha256="$2"; shift 2 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
case "$profile" in release|debug) ;; *) echo "invalid --profile: $profile" >&2; exit 2 ;; esac
if [ -z "$out_dir" ]; then out_dir="dist/linux-x86_64"; fi
case "$out_dir" in /*) ;; *) out_dir="$root/$out_dir" ;; esac
cd "$root"
triple="$(rustc -vV | sed -n 's/^host: //p')"
profile_dir="$profile"
cargo_flags=()
if [ "$profile" = release ]; then cargo_flags+=(--release); fi
features="native-tray,postgres,redis"
if [ "$skip_build" -eq 0 ]; then
    echo "== build Linux client ($profile) =="
    cargo build --locked "${cargo_flags[@]}" --bin ion-of-notes
    echo "== build Linux server ($profile) =="
    cargo build --locked "${cargo_flags[@]}" --no-default-features --features "$features" --bin ion-of-notes-server
fi
client="$root/target/$profile_dir/ion-of-notes"
server="$root/target/$profile_dir/ion-of-notes-server"
[ -x "$client" ] || { echo "missing client binary: $client" >&2; exit 1; }
if [ "$docker_server" -eq 0 ]; then
    [ -x "$server" ] || { echo "missing server binary: $server" >&2; exit 1; }
fi
stage_dir="${out_dir}.stage.$$"
cleanup() { rm -rf -- "$stage_dir" 2>/dev/null || true; }
trap cleanup EXIT
mkdir -p "$stage_dir/bin" "$stage_dir/share/ion-of-notes/vendor" "$stage_dir/share/licenses/ion-of-notes"
cp "$client" "$stage_dir/bin/ion-of-notes"
cp "$root/LICENSE" "$stage_dir/share/licenses/ion-of-notes/LICENSE"
cp "$root/THIRD_PARTY_NOTICES.md" "$stage_dir/share/licenses/ion-of-notes/THIRD_PARTY_NOTICES.md"
cp -R "$root/vendor/dictionaries" "$stage_dir/share/ion-of-notes/vendor/dictionaries"
if [ "$docker_server" -eq 0 ]; then
    cp "$server" "$stage_dir/bin/ion-of-notes-server"
else
    image="ion-of-notes-server:package-${profile}"
    docker build --build-arg ION_SERVER_FEATURES=external -t "$image" .
    docker save -o "$stage_dir/ion-of-notes-server-docker.tar" "$image"
    printf '%s\n' "$image" > "$stage_dir/ion-of-notes-server-docker.txt"
fi
version="$(python3 -c 'import re; print(re.search(r"^version = \"([^\"]+)\"", open("Cargo.toml").read(), re.M).group(1))')"
if [ -z "$tested_sha256" ]; then tested_sha256="${ION_OF_NOTES_TESTED_SHA256:-}"; fi
server_mode="native"; [ "$docker_server" -eq 0 ] || server_mode="docker"
python3 scripts/package_manifest.py write --root "$root" --out "$stage_dir" \
    --platform linux --version "$version" --profile "$profile" --target "$triple" \
    --features "$features" --server-mode "$server_mode" \
    --tested-sha256 "$tested_sha256"
archive_dir="${ION_OF_NOTES_DIST_DIR:-$root/dist}"
archive="$archive_dir/ion-of-notes-${version}-${triple}-${profile}.tar.gz"
archive_tmp="${archive}.tmp.$$"
mkdir -p "$archive_dir"
tar -czf "$archive_tmp" -C "$stage_dir" .
python3 scripts/package_manifest.py verify --out "$stage_dir" --archive "$archive_tmp"
python3 scripts/package_publish.py --package "$stage_dir" --archive-temp "$archive_tmp" --output-dir "$out_dir" --archive "$archive"
trap - EXIT
echo "package directory: $out_dir"
echo "archive: $archive"
