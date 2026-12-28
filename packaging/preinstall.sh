#!/bin/sh
# deb passes "install" or "upgrade", rpm passes the number of versions installed.
# Tells postinstall.sh this is not an upgrade. It cannot tell by itself, because
# dpkg also gives it an old version when reinstalling after a removal.
set -e
[ -d /run/systemd/system ] || exit 0
case "$1" in
    install | 1) : > /run/framework-glow.install ;;
esac
