#!/usr/bin/env bash
set -euo pipefail

cargo build \
    --locked \
    --release \
    --bin rustdesk-host \
    --no-default-features \
    --features host-only,use_dasp,linux-pkg-config

install -Dm755 /output/release/rustdesk-host /output/package/rustdesk-host
