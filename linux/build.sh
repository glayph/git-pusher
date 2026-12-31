#!/usr/bin/env bash
# Build and package for Linux. Usage: linux/build.sh <target> <release|debug>
# System libraries are listed in linux/deps.txt. The 32-bit build runs in a container.
set -euo pipefail
cd "$(dirname "$0")/.."
target=$1 profile=$2
flag=""; suffix="-debug"
[ "$profile" = release ] && { flag="--release"; suffix=""; }
if [[ $target == i686-* ]]; then
  arch=x86
  docker run --rm --security-opt seccomp=unconfined --platform linux/386 -v "$PWD":/src -w /src i386/rust:bookworm bash -c "
    set -e
    apt-get update -q
    apt-get install -y -q --no-install-recommends $(cat linux/deps.txt)
    cargo build $flag --manifest-path common/Cargo.toml --target $target"
else
  arch=x64
  cargo build $flag --manifest-path common/Cargo.toml --target "$target"
fi
tar -czf "gitpush-studio-linux-$arch$suffix.tar.gz" -C "common/target/$target/$profile" gitpush-studio
