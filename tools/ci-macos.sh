#!/usr/bin/env bash
# macOS CI checks that need the screen: screenshots of the gallery and of the
# GPUI fork's astryx_* examples (each window captured alone with screencapture),
# and the fork's Metal renderer tests. Screenshots and logs go to
# target/screenshots, which the workflow uploads. `safari` checks the LAM ASM
# example's web build in Safari (tools/safari-check.mjs); its pictures and
# reports go to target/safari.
#
# usage: tools/ci-macos.sh gallery|fork|safari
set -uo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(dirname "$here")"
shots="$root/target/screenshots"
mkdir -p "$shots"
status=0

window_id_tool="$root/target/mac-window-id"
if [ ! -x "$window_id_tool" ]; then
    swiftc -O "$here/mac-window-id.swift" -o "$window_id_tool" || exit 1
fi

# How long a window is given to draw once it is on screen (its fonts, pictures, a
# scroll, the first frames of an animation) before it is captured.
settle=3

# capture <name> <seconds at most> <command...>: runs the command, waits for its
# window (looked for every half second, up to the given seconds), lets it draw for
# `settle` seconds, then captures it and quits it. (It waited the whole time before:
# 17 captures of 20 s and 11 of 15 s in every macOS run.)
capture() {
    local name="$1" wait="$2"
    shift 2
    echo "PROGRESS: capturing $name"
    "$@" >"$shots/$name.log" 2>&1 &
    local pid=$!
    local id=""
    for _ in $(seq 1 $((wait * 2))); do
        sleep 0.5
        kill -0 "$pid" 2>/dev/null || break
        id="$("$window_id_tool" "$pid")" && break
        id=""
    done
    if [ -n "$id" ]; then
        sleep "$settle"
        kill -0 "$pid" 2>/dev/null || id=""
    fi
    if [ -n "$id" ]; then
        screencapture -x -o -l "$id" "$shots/$name.png" || status=1
    else
        echo "::error::$name has no window (it exited or never opened one); see $name.log"
        tail -n 40 "$shots/$name.log"
        status=1
    fi
    kill "$pid" 2>/dev/null
    wait "$pid" 2>/dev/null
}

gallery() {
    local exe="$root/target/debug/rustryx-gallery"
    # Text in the system font, Kbd's Apple symbols, the controls, the fields
    # (spelling marks), dates, overlays, and the offscreen layers (Effects, Motion).
    for page in Tokens Text Content Buttons Inputs Dates Overlays Effects Motion; do
        capture "gallery-$page-light" 20 env GALLERY_PAGE="$page" GALLERY_MODE=light "$exe"
    done
    for page in Tokens Effects; do
        capture "gallery-$page-dark" 20 env GALLERY_PAGE="$page" GALLERY_MODE=dark "$exe"
    done
    # Lower on the Effects page: gradients and the edge-fade masks (offscreen layers).
    for scroll in 900 1500; do
        capture "gallery-Effects-$scroll" 20 \
            env GALLERY_PAGE=Effects GALLERY_MODE=light GALLERY_SCROLL="$scroll" "$exe"
    done
    # The default theme's stacks start with -apple-system: the system font.
    capture "gallery-Text-default-theme" 20 \
        env GALLERY_THEME=default GALLERY_PAGE=Text GALLERY_MODE=light "$exe"
    # Backdrop filters on Metal (fork patches R2 and R35): ChatLayout's blurred dock over
    # the messages, and the lab TabBar's blur(16px) saturate(180%) capsule.
    capture "gallery-Chat-light" 20 env GALLERY_PAGE=Chat GALLERY_MODE=light "$exe"
    capture "gallery-Lab-TabBar" 20 \
        env GALLERY_PAGE=Lab GALLERY_SECTION=TabBar GALLERY_MODE=light "$exe"
}

fork() {
    local manifest src
    manifest="$(cd "$root" && cargo metadata --format-version 1 |
        jq -r '.packages[] | select(.name == "gpui") | .manifest_path')"
    src="$(dirname "$(dirname "$(dirname "$manifest")")")"
    echo "GPUI fork checkout: $src"
    export CARGO_TARGET_DIR="$root/target/fork"
    # The Metal renderer's tests (offscreen layers among them) and the native
    # pickers' value conversions.
    (cd "$src" && cargo test -p gpui_apple --lib) || status=1
    # Backdrop blurs (patch R2) drawn headless by Metal, off the main thread.
    (cd "$src" && cargo test -p gpui_platform --features test-support --lib \
        backdrop_blur_headless_tests) || status=1
    (cd "$src" && cargo test -p gpui_macos --lib native_picker) || status=1
    local examples="$CARGO_TARGET_DIR/debug/examples"
    for example in astryx_layers astryx_transforms astryx_native_picker astryx_inline \
        astryx_layout_glide astryx_scrolling astryx_sticky; do
        if (cd "$src" && cargo build -p gpui --example "$example"); then
            capture "$example" 15 "$examples/$example"
        else
            status=1
        fi
    done
    # Each native picker open, then the layers drawn directly (the fallback).
    for kind in date time datetime; do
        capture "astryx_native_picker-$kind" 15 \
            env ASTRYX_NATIVE_PICKER_OPEN="$kind" "$examples/astryx_native_picker"
    done
    capture "astryx_layers-fallback" 15 \
        env GPUI_DISABLE_OFFSCREEN_LAYERS=1 "$examples/astryx_layers"
}

# The LAM ASM example's web build in Safari (fork patch R59: text the page shapes
# and draws): its pages, mixed scripts typed into the search box, and a selection
# copied. A debug build (one module that falls back to WebGL2, not split) unless
# SAFARI_RELEASE=1, which builds as the site ships (split, both modules; slower).
safari() {
    local out="$root/target/safari"
    mkdir -p "$out"
    # wasm-bindgen's CLI must match Cargo.lock's wasm-bindgen.
    if ! wasm-bindgen --version 2>/dev/null | grep -q " 0.2.130"; then
        cargo install wasm-bindgen-cli --version 0.2.130 --locked || return 1
    fi
    local release=()
    if [ "${SAFARI_RELEASE:-0}" = 1 ]; then release=(--release); fi
    # (The odd expansion keeps an empty array safe under `set -u` in macOS's bash 3.2.)
    (cd "$root" && cargo xtask web --app lam-asm ${release[@]+"${release[@]}"} --no-serve) || return 1
    # Safari's driver works once it is enabled, which takes an administrator.
    sudo safaridriver --enable || return 1
    local dist="$root/target/web/lam-asm"
    local ready="performance.getEntriesByName('rustryx:interactive').length"
    local check=(node "$here/safari-check.mjs" --serve "$dist" --wait-for "$ready" --timeout 240000)
    echo "PROGRESS: Safari, the example's pages"
    "${check[@]}" --path "?signed-in" --path "?signed-in#/mt-stats" \
        --path "?signed-in#/mt-stats/FTMO-01/history" --path "?signed-in#/console" \
        --out-dir "$out/pages" --json "$out/pages.json" || status=1
    echo "PROGRESS: Safari, mixed scripts in the search box"
    "${check[@]}" --path "?signed-in#/mt-stats" --out-dir "$out/mixed" \
        --json "$out/mixed.json" --steps '[{"click":[1100,24],"wait":800},{"type":"שלום עולם مرحبا بالعالم 你好世界 😀👍🏽🇬🇧","wait":800},{"shot":"mixed-typed.png"}]' || status=1
    echo "PROGRESS: Safari, a selection copied"
    "${check[@]}" --path "?signed-in#/mt-stats" --out-dir "$out/selection" \
        --json "$out/selection.json" --steps '[{"drag":[286,110,540,110],"wait":400},{"shot":"selected.png"},{"key":"c","meta":true,"wait":500},{"eval":"window.__checkClipboard"}]' || status=1
}

case "${1:-}" in
gallery) gallery ;;
fork) fork ;;
safari) safari || status=1 ;;
*)
    echo "usage: tools/ci-macos.sh gallery|fork|safari" >&2
    exit 2
    ;;
esac
exit "$status"
