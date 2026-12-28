#!/bin/bash
# macos.sh <out.tar.xz>: Tinydroid.app for Intel Macs, built on Linux, with the image. Nobody signs it here: codesign --force -s - Tinydroid.app does that on a Mac (docs/building.md).
# Zig brings what the linker has to know about macOS: pip install --require-hashes -r tools/dev/zig.txt, and rustup target add x86_64-apple-darwin
# IMAGE=- leaves the image out, for a Mac that has it already. FOR=tests: a program that is built sooner and has the options for tests (tests/macos.sh).
set -e
O=$(realpath -m "${1:?where to?}"); mkdir -p "$(dirname "$O")"; cd "$(dirname "$0")/../.."; [ -f image/system/framework/tinydroid.dex ] || bash tools/dev/java.sh
P=release; W="--release --no-default-features"; [ "$FOR" != tests ] || { P=quick; W="--profile quick"; }
MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-11.0} cargo zigbuild $W -p tinydroid --target x86_64-apple-darwin
T=$(mktemp -d); trap 'rm -rf $T' EXIT; D=$T/tinydroid-macos-x86_64; mkdir -p $D
python3 host/mac/bundle.py target/x86_64-apple-darwin/$P/tinydroid "${IMAGE:-image}" $D/Tinydroid.app; cp README.md LICENSE NOTICE $D/
# where a terminal, tools/mac.sh and tests/macos.sh look for them
ln -s Tinydroid.app/Contents/MacOS/tinydroid Tinydroid.app/Contents/Resources/image $D/
tar -C $T --owner=0 --group=0 --numeric-owner -cf - tinydroid-macos-x86_64 | xz -T0 -3 > "$O"; ls -la "$O"
