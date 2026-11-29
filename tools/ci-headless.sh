#!/usr/bin/env bash
# CI's headless check of the gallery on every OS (M17): the gallery draws scenes with
# no window, on the platform's real renderer (DirectX, Metal, or wgpu on Linux) and a
# virtual clock, reads its accessibility tree and runs a script that clicks by
# accessible name. Pictures and trees go to target/headless, which the workflow
# uploads as `headless-<os>`. Any run that fails (no renderer, a panic, a missing
# element) fails the step.
#
# usage: tools/ci-headless.sh  (after `cargo build -p rustryx-gallery`)
set -uo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(dirname "$here")"
out="$root/target/headless"
mkdir -p "$out"
exe="$root/target/debug/rustryx-gallery"
status=0

# run <name> <args...>: one headless run, its log kept beside its picture.
run() {
    local name="$1"
    shift
    echo "PROGRESS: $name"
    if ! "$exe" "$@" >"$out/$name.log" 2>&1; then
        echo "::error::headless run $name failed; see its log"
        tail -n 40 "$out/$name.log"
        status=1
    fi
}

# Text, controls and layers; the dark and right-to-left variants; forced colors; and the
# backdrop blurs (fork patch R2) of the chat dock and the lab TabBar.
run buttons --snap "$out/buttons.png" --scene Buttons
run text-dark --snap "$out/text-dark.png" --scene Text --mode dark
run effects --snap "$out/effects.png" --scene Effects --scroll 900
run overlays-rtl --snap "$out/overlays-rtl.png" --scene Overlays --dir rtl
run inputs-night-sky --snap "$out/inputs-night-sky.png" --scene Inputs --forced-colors night-sky
run chat-dark --snap "$out/chat-dark.png" --scene Chat --mode dark
run tabbar --snap "$out/tabbar.png" --scene Lab/TabBar
# The element tree and the accessibility tree, and a click by accessible name before the
# picture.
run buttons-tree --tree "$out/buttons-tree.json" --a11y "$out/buttons-a11y.json" --scene Buttons
cat >"$out/dark.json" <<'JSON'
[{"t": 0.1, "type": "click", "target": "Dark"}, {"t": 0.5, "type": "mark", "name": "dark"}]
JSON
run script-dark --script "$out/dark.json" --snap "$out/script-dark.png" --at mark:dark --scene Buttons

for picture in buttons text-dark effects overlays-rtl inputs-night-sky chat-dark tabbar script-dark; do
    if [ ! -s "$out/$picture.png" ]; then
        echo "::error::no picture for $picture"
        status=1
    fi
done
for tree in buttons-tree buttons-a11y; do
    if [ ! -s "$out/$tree.json" ]; then
        echo "::error::no $tree.json"
        status=1
    fi
done
exit "$status"
