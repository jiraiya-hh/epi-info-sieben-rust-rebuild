#!/bin/sh
# Build the app on this Mac, for its own chip only: sh packaging/macos/build-here.sh
# The app comes to target/mac. Quit the installed one before opening it.
set -e
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release -p launcher -p epi-cli
rm -rf "target/mac/Epi Info Sieben.app"
sh packaging/macos/make-apps.sh target/release target/mac "$version"
echo "Ready: $PWD/target/mac/Epi Info Sieben.app"
