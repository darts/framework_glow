#!/usr/bin/env bash
# Steps through the power button LED colours, then returns the LED to its
# default (firmware controlled) behaviour. Nothing persists after it exits.
# Usage: sudo ./colour_test.sh
set -euo pipefail

LED="/sys/class/leds/chromeos:multicolor:power"

[[ -d $LED ]] || { echo "LED not found: $LED" >&2; exit 1; }
[[ -t 0 ]] || { echo "Run this in an interactive terminal." >&2; exit 1; }
[[ $EUID -eq 0 ]] || { echo "Needs root: sudo $0" >&2; exit 1; }

read -ra CHANNELS < "$LED/multi_index"

restore() {
    if echo chromeos-auto > "$LED/trigger"; then
        printf '\nDefault LED behaviour restored.\n'
    else
        printf '\nRestore failed. Run: echo chromeos-auto | sudo tee "%s/trigger"\n' "$LED" >&2
    fi
}

# The firmware shows one colour at a time, so only one channel is ever set.
show() {
    local want=$1 c values=()
    for c in "${CHANNELS[@]}"; do
        if [[ $c == "$want" ]]; then values+=(100); else values+=(0); fi
    done
    echo "${values[*]}" > "$LED/multi_intensity"
    echo 100 > "$LED/brightness"
}

off() { echo 0 > "$LED/brightness"; }

pulse() { show "$1"; sleep "$2"; off; sleep "$3"; }

next() { read -rp "    Press Enter to continue... "; }

trap restore EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
echo none > "$LED/trigger"

echo "1) Single colours: note what you actually see"
for colour in white green yellow amber red blue; do
    note=""
    [[ $colour == blue ]] && note=" (expected: off)"
    show "$colour"
    echo "  $colour$note"
    next
done

echo "2) Similar colours: yellow, amber, red, 2 seconds each, twice"
for _ in 1 2; do
    for colour in yellow amber red; do
        echo "  $colour"
        show "$colour"
        sleep 2
    done
done
next

echo "3) Fingerprint pattern: 2 fast pulses, 1 slow, three times"
for colour in green amber; do
    echo "  $colour"
    for _ in 1 2 3; do
        pulse "$colour" 0.15 0.15
        pulse "$colour" 0.15 0.3
        pulse "$colour" 0.7 0.4
    done
    next
done
