#!/usr/bin/env bash
set -euo pipefail

project_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
engine="${CONTAINER_ENGINE:-podman}"
image="rustdesk-host-fedora-builder"
container="rustdesk-host-build-${RANDOM}-$$"
build_output="$project_dir/target/host-build-fedora"
cargo_home="$project_dir/target/cargo-home"
output="$project_dir/target/host-release"

if [[ "$engine" == "podman" ]]; then
    storage_root="${PODMAN_ROOT:-$project_dir/target/podman-storage}"
    run_root="${PODMAN_RUNROOT:-$project_dir/target/podman-runroot}"
    tmp_dir="${PODMAN_TMPDIR:-$project_dir/target/podman-tmp}"
    mkdir -p "$storage_root" "$run_root" "$tmp_dir"
    container_cmd=(podman --root "$storage_root" --runroot "$run_root" --tmpdir "$tmp_dir")
elif [[ "$engine" == "docker" ]]; then
    container_cmd=(docker)
else
    echo "Unsupported container engine: $engine" >&2
    exit 2
fi

mkdir -p "$build_output" "$cargo_home" "$output"
"${container_cmd[@]}" build \
    --network=host \
    --file "$project_dir/Dockerfile.host" \
    --tag "$image" \
    "$project_dir"
"${container_cmd[@]}" create \
    --name "$container" \
    --volume "$build_output:/output:Z" \
    --volume "$cargo_home:/cargo:Z" \
    "$image" >/dev/null

cleanup() {
    "${container_cmd[@]}" rm --force "$container" >/dev/null 2>&1 || true
}
trap cleanup EXIT

"${container_cmd[@]}" start --attach "$container"
install -m 0755 "$build_output/package/rustdesk-host" "$output/rustdesk-host"
install -m 0755 "$build_output/package/libsciter-gtk.so" "$output/libsciter-gtk.so"
echo "Built $output/rustdesk-host and $output/libsciter-gtk.so"
