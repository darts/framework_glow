#!/bin/sh
# deb passes "remove" or "upgrade", rpm passes the number of versions left.
set -e
[ -d /run/systemd/system ] || exit 0
case "$1" in
    remove | 0) systemctl disable --now framework-glow.service || true ;;
esac
