#!/usr/bin/env bash
set -euo pipefail

python3 res/inline-sciter.py
cargo build \
    --locked \
    --release \
    --bin rustdesk-host \
    --no-default-features \
    --features host-only,inline,use_dasp,linux-pkg-config

install -Dm755 /output/release/rustdesk-host /output/package/rustdesk-host
curl --fail --location \
    https://github.com/c-smile/sciter-sdk/raw/master/bin.lnx/x64/libsciter-gtk.so \
    --output /output/package/libsciter-gtk.so
