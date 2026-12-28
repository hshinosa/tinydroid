#!/bin/bash
# debug.sh: debugging the Java code of an app under development, over the real adb (tests/debug.py says what is tried). P=<profile> SYS=<image> ADB=<client>
cd "$(dirname "$0")/.."; unset JAVA_TOOL_OPTIONS _JAVA_OPTIONS
exec python3 -B tests/debug.py target/${P:-debug}/tinydroid ${SYS:-image} "$@"
