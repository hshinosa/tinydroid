#!/bin/bash
# macos.sh <out.tar.xz>: the program for Intel Macs, built on Linux, with the image. NOBODY HAS RUN IT ON A MAC YET. For whoever wants to be the first; everybody else takes tools/mac.sh.
# Zig brings what the linker has to know about macOS: pip install --require-hashes -r tools/dev/zig.txt, and rustup target add x86_64-apple-darwin
set -e
O=$(realpath -m "${1:?where to?}"); cd "$(dirname "$0")/../.."; [ -f image/system/framework/tinydroid.dex ] || bash tools/dev/java.sh
MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-11.0} cargo zigbuild --profile quick -p tinydroid --target x86_64-apple-darwin
T=$(mktemp -d); trap 'rm -rf $T' EXIT; D=$T/tinydroid-macos-x86_64; mkdir -p $D
cp target/x86_64-apple-darwin/quick/tinydroid README.md LICENSE NOTICE $D/; cp -a image $D/
tar -C $T --owner=0 --group=0 --numeric-owner -cf - tinydroid-macos-x86_64 | xz -T0 -3 > "$O"; ls -la "$O"
