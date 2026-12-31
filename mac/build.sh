#!/usr/bin/env bash
# Build and package for macOS (64-bit only). Usage: mac/build.sh <target> <release|debug>
set -euo pipefail
cd "$(dirname "$0")/.."
target=$1 profile=$2
flag=""; suffix="-debug"
[ "$profile" = release ] && { flag="--release"; suffix=""; }
arch=x64; [[ $target == aarch64-* ]] && arch=arm64
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"
cargo build $flag --manifest-path common/Cargo.toml --target "$target"
tar -czf "gitpush-studio-macos-$arch$suffix.tar.gz" -C "common/target/$target/$profile" gitpush-studio
