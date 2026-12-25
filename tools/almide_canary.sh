#!/usr/bin/env bash
# Builds and tests the framework with an Almide release other than the one
# pinned in .almide-version, to learn before moving the pin whether that
# release breaks anything (.github/workflows/almide-canary.yml runs it daily
# with the latest release).
#   tools/almide_canary.sh <x.y.z | latest>
# Runs every step, prints PASS / FAIL for each, and exits 1 if any failed.
# With GITHUB_OUTPUT set, writes version=<x.y.z> and failed=<step names>.
set -uo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ver="${1:?usage: tools/almide_canary.sh <x.y.z | latest>}"
if [ "$ver" = latest ]; then
  ver="$(curl -fsSL https://api.github.com/repos/almide/almide/releases/latest \
    | python3 -c 'import json, sys; print(json.load(sys.stdin)["tag_name"].lstrip("v"))')" || {
    echo "tools/almide_canary.sh: could not read the latest Almide release" >&2; exit 2; }
fi
ver="${ver#v}"
export ALMIDE_VERSION="$ver"
echo "Almide $ver (pinned: $(tr -d '[:space:]' < "$root/.almide-version"))"
[ -n "${GITHUB_OUTPUT:-}" ] && echo "version=$ver" >> "$GITHUB_OUTPUT"

almide="$root/tools/almide"
failed=()
step() { # step <name> <dir> <command…>
  local name="$1" dir="$2"; shift 2
  echo "::group::$name"
  if (cd "$root/$dir" && "$@"); then ok=1; else ok=0; fi
  echo "::endgroup::"
  if [ $ok = 1 ]; then echo "PASS $name"; else echo "FAIL $name"; failed+=("$name"); fi
}

step "layout"     almide_ui "$almide" test src/layout_test.almd
step "bidi"       textshape "$almide" test tests/bidi_test.almd
step "linebreak"  textshape "$almide" test tests/linebreak_test.almd
step "color"      almide_ui bash -c "'$almide' test src/color_test.almd --target wasm && '$almide' test src/color_test.almd"
step "arabic"     textshape "$almide" test tests/arabic_test.almd --target wasm
step "indic"      textshape "$almide" test tests/indic_test.almd --target wasm
step "font"       fontkit "$almide" test tests/font_test.almd
step "playground units" apps/playground bash -c "'$almide' test src/deflate_test.almd && '$almide' test src/zip_test.almd"
step "cli check"  cli "$almide" check
step "guide examples" . python3 tools/check_doc_examples.py
for app in "$root"/apps/*/; do
  app="$(basename "$app")"
  step "wasm check $app" "apps/$app" "$almide" check --target wasm src/main.almd
done
for app in todo gallery; do
  step "web build $app" . env ALMIDE_UI_APP="apps/$app" tools/build_web.sh
done
step "native build playground" . tools/build_native.sh -o "$root/out/canary/playground"

if [ ${#failed[@]} -gt 0 ]; then
  [ -n "${GITHUB_OUTPUT:-}" ] && echo "failed=$(IFS=,; echo "${failed[*]}")" >> "$GITHUB_OUTPUT"
  echo "Almide $ver: ${#failed[@]} step(s) failed: $(IFS=,; echo "${failed[*]}")"
  exit 1
fi
echo "Almide $ver: every step passed"
