#!/bin/bash
# strict.sh [glh]: does OpenGL as macOS has it (4.1, without anything old) draw what OpenGL ES draws? Every comparison of the harness with Mesa's driver, once with OpenGL ES and once with a
# context like that, and both have to say the same. Without the path of a harness it is built. O=<folder>: keep what they said there
cd "$(dirname "$0")/../.."; O=${O:-$(mktemp -d)}; mkdir -p "$O"; G=$1
[ -n "$G" ] || { (cd tools/gl/harness && cargo build --release) || exit 1; G=${CARGO_TARGET_DIR:-tools/gl/harness/target}/release/glh; }
r=0
for t in scenes es3 exprs shared; do
  WAY=card "$G" $t > "$O/$t.es" 2>&1; a=$?
  WAY=card TINYDROID_GL=core,errors MESA_GL_VERSION_OVERRIDE=4.1 MESA_GLSL_VERSION_OVERRIDE=410 "$G" $t > "$O/$t.core" 2>&1; b=$?
  # (only what it found: the drivers have their own words for a shader that is wrong; and the last bit of a colour does not count)
  for w in es core; do grep -E "^FAIL| differ|panick" "$O/$t.$w" | sed 's/; sum .*//; s/, at most [01]$//' > "$O/$t.$w.txt"; done
  if [ $a = $b ] && [ -s "$O/$t.es.txt" ] && cmp -s "$O/$t.es.txt" "$O/$t.core.txt"; then echo "ok: $t, $(grep -c . "$O/$t.core.txt") lines"; else r=1; echo "FAILED: $t ($a, $b)"; diff "$O/$t.es.txt" "$O/$t.core.txt" | head -20; fi
done
exit $r
