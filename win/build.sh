#!/usr/bin/env bash
# Build and package for Windows. Usage: win/build.sh <target> <release|debug>
set -euo pipefail
cd "$(dirname "$0")/.."
target=$1 profile=$2
flag=""; suffix="-debug"
[ "$profile" = release ] && { flag="--release"; suffix=""; }
arch=x64; [[ $target == i686-* ]] && arch=x86
cargo build $flag --manifest-path common/Cargo.toml --target "$target"
7z a "gitpush-studio-windows-$arch$suffix.zip" "./common/target/$target/$profile/gitpush-studio.exe"
