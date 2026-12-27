#!/usr/bin/env bash
# Usage: sudo ./install.sh [uninstall]
set -euo pipefail
cd "$(dirname "$0")"
[[ $EUID -eq 0 ]] || { echo "Needs root: sudo $0" >&2; exit 1; }

if [[ ${1:-} == uninstall ]]; then
    systemctl disable --now pwr-led.service || true
    rm -f /usr/local/bin/pwr-led /etc/systemd/system/pwr-led.service
    systemctl daemon-reload
    echo "Removed. The LED is back to its default behaviour."
    exit
fi

install -m 755 pwr_led.py /usr/local/bin/pwr-led
install -m 644 pwr-led.service /etc/systemd/system/pwr-led.service
systemctl daemon-reload
systemctl enable pwr-led.service
systemctl restart pwr-led.service
systemctl --no-pager status pwr-led.service
