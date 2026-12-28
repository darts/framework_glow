#!/bin/sh
# deb passes "configure [OLD_VERSION]", rpm passes the number of versions installed.
set -e
[ -d /run/systemd/system ] || exit 0
systemctl daemon-reload
if [ "$1" = 1 ] || { [ "$1" = configure ] && [ -z "$2" ]; }; then
    systemctl enable framework-glow.service
    # A laptop without the LED should not make the install fail.
    systemctl restart framework-glow.service || true
else
    # On upgrade, leave it off if the user turned it off.
    systemctl try-restart framework-glow.service || true
fi
