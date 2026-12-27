#!/usr/bin/env bash
# Menu for previewing power button LED animations. The LED returns to its
# default (firmware controlled) behaviour on exit.
# Usage: sudo ./animation_test.sh [green|yellow|red|white]
set -euo pipefail

LED="/sys/class/leds/chromeos:multicolor:power"
BASE=${1:-green}   # stands in for the current battery colour

case $BASE in green|yellow|red|white) ;; *) echo "Unknown colour: $BASE" >&2; exit 1 ;; esac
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

# pulse COLOUR ON_SECONDS OFF_SECONDS
pulse() { show "$1"; sleep "$2"; off; sleep "$3"; }

# --- waiting for a finger (loops) ---
short_short_long() {
    for _ in 1 2 3 4; do
        pulse "$BASE" 0.15 0.15; pulse "$BASE" 0.15 0.15; pulse "$BASE" 0.45 0.2
    done
}
heartbeat() {
    for _ in 1 2 3 4 5; do pulse "$BASE" 0.12 0.12; pulse "$BASE" 0.12 0.65; done
}
wink() {   # mostly lit, with two brief dips
    for _ in 1 2 3 4; do
        show "$BASE"; sleep 0.8; off; sleep 0.1
        show "$BASE"; sleep 0.12; off; sleep 0.1
    done
}

# --- one-off events ---
match()    { show green; sleep 0.8; }
no_match() { for _ in 1 2 3; do pulse red 0.11 0.11; done; sleep 0.2; }
plugged_in() {   # battery level, then settle on white
    pulse "$BASE" 0.25 0.15; pulse "$BASE" 1.5 0.15; show white; sleep 1
}
low_battery() { for _ in 1 2 3; do pulse red 0.3 0.2; done; show red; sleep 1; }

trap restore EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
echo none > "$LED/trigger"

while true; do
    show "$BASE"
    cat <<MENU

Battery colour: $BASE
 Waiting for a finger            One-off events
  1) short, short, long           4) fingerprint matched
  2) heartbeat                    5) fingerprint not matched
  3) wink (mostly lit)            6) charger plugged in
                                  7) battery just became low
  q) quit
MENU
    read -rp "> " choice || break
    case $choice in
        1) short_short_long ;; 2) heartbeat ;; 3) wink ;;
        4) match ;; 5) no_match ;; 6) plugged_in ;; 7) low_battery ;;
        q) break ;;
        *) echo "Pick 1-7 or q" ;;
    esac
done
