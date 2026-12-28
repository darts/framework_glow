#!/bin/sh
set -e
[ -d /run/systemd/system ] || exit 0
systemctl daemon-reload
if [ -e /run/framework-glow.install ]; then
    rm -f /run/framework-glow.install
    systemctl enable framework-glow.service
    # A laptop without the LED should not make the install fail.
    systemctl restart framework-glow.service || true
else
    # On upgrade, leave it off if the user turned it off.
    systemctl try-restart framework-glow.service || true
fi
