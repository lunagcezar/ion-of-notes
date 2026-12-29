#!/usr/bin/env bash
# Package the Linux client and server binaries (spec 0673).
# Produces a self-contained directory plus an archive with both main binaries,
# licenses, shared dictionaries, SHA256SUMS and manifest.json.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
profile="release"
out_dir=""
skip_build=0
docker_server=0
while [ $# -gt 0 ]; do
    case "$1" in
        --profile|-Profile) profile="$2"; shift 2 ;;
        --output-dir|-OutputDir) out_dir="$2"; shift 2 ;;
        --skip-build|-SkipBuild) skip_build=1; shift ;;
        --docker-server|-DockerServer) docker_server=1; shift ;;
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
if [ "$skip_build" -eq 0 ]; then
    echo "== build Linux client ($profile) =="
    cargo build --locked "${cargo_flags[@]}" --bin ion-of-notes
    echo "== build Linux server ($profile) =="
    cargo build --locked "${cargo_flags[@]}" --no-default-features --features native-tray,postgres,redis --bin ion-of-notes-server
fi
client="$root/target/$profile_dir/ion-of-notes"
server="$root/target/$profile_dir/ion-of-notes-server"
[ -x "$client" ] || { echo "missing client binary: $client" >&2; exit 1; }
if [ "$docker_server" -eq 0 ]; then
    [ -x "$server" ] || { echo "missing server binary: $server" >&2; exit 1; }
fi
rm -rf -- "$out_dir"
mkdir -p "$out_dir/bin" "$out_dir/share/ion-of-notes/vendor" "$out_dir/share/licenses/ion-of-notes"
cp "$client" "$out_dir/bin/ion-of-notes"
cp "$root/LICENSE" "$out_dir/share/licenses/ion-of-notes/LICENSE"
cp "$root/THIRD_PARTY_NOTICES.md" "$out_dir/share/licenses/ion-of-notes/THIRD_PARTY_NOTICES.md"
cp -R "$root/vendor/dictionaries" "$out_dir/share/ion-of-notes/vendor/dictionaries"
if [ "$docker_server" -eq 0 ]; then
    cp "$server" "$out_dir/bin/ion-of-notes-server"
else
    image="ion-of-notes-server:package-${profile}"
    docker build --build-arg ION_SERVER_FEATURES=external -t "$image" .
    docker save -o "$out_dir/ion-of-notes-server-docker.tar" "$image"
    printf '%s\n' "$image" > "$out_dir/ion-of-notes-server-docker.txt"
fi
version="$(python3 -c 'import re; print(re.search(r"^version = \"([^\"]+)\"", open("Cargo.toml").read(), re.M).group(1))')"
python3 - "$out_dir" "$version" "$triple" "$profile" "$docker_server" <<'PY'
import datetime, hashlib, json, os, sys
from pathlib import Path
out, version, triple, profile, docker = Path(sys.argv[1]), sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5] == "1"
artifacts = []
for path in sorted(out.rglob("*")):
    if not path.is_file() or path.name in {"manifest.json", "SHA256SUMS"}:
        continue
    rel = path.relative_to(out).as_posix()
    kind = "client" if rel.endswith("bin/ion-of-notes") else ("server" if rel.endswith("bin/ion-of-notes-server") else ("server-docker" if rel.endswith(".tar") else "support"))
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    artifacts.append({"name": path.name, "path": rel, "kind": kind, "size_bytes": path.stat().st_size, "sha256": digest})
manifest = {
    "platform": "linux",
    "target": triple,
    "profile": profile,
    "version": version,
    "generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "server_mode": "docker" if docker else "native",
    "artifacts": artifacts,
}
(out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
lines = []
for path in sorted(out.rglob("*")):
    if path.is_file() and path.name not in {"SHA256SUMS"}:
        lines.append(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.relative_to(out).as_posix()}")
(out / "SHA256SUMS").write_text("\n".join(lines) + "\n")
PY
archive="$root/dist/ion-of-notes-${version}-${triple}-${profile}.tar.gz"
mkdir -p "$(dirname "$archive")"
tar -czf "$archive" -C "$out_dir" .
echo "package directory: $out_dir"
echo "archive: $archive"
