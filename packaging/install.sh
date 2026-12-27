#!/usr/bin/env bash
# Usage: sudo ./install.sh BINARY
#        sudo ./install.sh uninstall
set -euo pipefail

BIN=/usr/local/bin/framework-glow
UNIT=/etc/systemd/system/framework-glow.service
CONFIG=/etc/framework-glow.toml

[[ $# -eq 1 ]] || { sed -n '2,3s/^# //p' "$0" >&2; exit 2; }
[[ $EUID -eq 0 ]] || { echo "Needs root: sudo $0 $1" >&2; exit 1; }

if [[ $1 == uninstall ]]; then
    systemctl disable --now framework-glow.service || true
    rm -f "$BIN" "$UNIT"
    systemctl daemon-reload
    echo "Removed. The LED is back to its default behaviour."
    [[ ! -e $CONFIG ]] || echo "Your settings are still in $CONFIG."
    exit
fi

[[ -f $1 ]] || { echo "No such file: $1" >&2; exit 1; }
binary=$(realpath "$1")
cd "$(dirname "$(realpath "$0")")"
# Next to this script in a release archive, one level up in the repository.
config=framework-glow.toml
[[ -f $config ]] || config=../framework-glow.toml

# The Python prototype would fight over the LED.
if [[ -e /etc/systemd/system/pwr-led.service ]]; then
    echo "Removing the Python prototype (pwr-led)."
    systemctl disable --now pwr-led.service || true
    rm -f /usr/local/bin/pwr-led /etc/systemd/system/pwr-led.service
fi

install -m 755 "$binary" "$BIN"
sed "s|/usr/bin/|/usr/local/bin/|" framework-glow.service > "$UNIT"
chmod 644 "$UNIT"
[[ -e $CONFIG ]] || install -m 644 "$config" "$CONFIG"
systemctl daemon-reload
systemctl enable framework-glow.service
systemctl restart framework-glow.service
systemctl --no-pager status framework-glow.service
