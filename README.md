# framework_glow

Shows battery level and fingerprint prompts on the Framework Laptop 13 power
button LED. Linux only. Unofficial, and not affiliated with Framework.

**Status:** early Python prototype. A Rust version with a config file, `.deb`
packages and Nix support is planned.

## What the light means

| Situation | Light |
|---|---|
| Battery 90% and up | White |
| Battery 50-89% | Green |
| Battery 20-49% | Yellow |
| Battery below 20% | Red |
| Waiting for a fingerprint | White wink |
| Fingerprint matched | Green |
| No match, timeout or cancelled | Three red flashes |
| Charger plugged in | Battery colour blinks once, then stays on |
| Battery drops below 20% | Three red pulses, then steady red |
| Asleep or lid closed | Firmware default |

## Requirements

- A Framework Laptop 13 whose power LED appears at
  `/sys/class/leds/chromeos:multicolor:power` (`leds_cros_ec` kernel driver).
  Developed on the 12th gen Intel model; other models are untested.
- systemd, UPower, and Python 3 with PyGObject (`python3-gi` on Debian and Ubuntu)
- `fprintd` for the fingerprint feedback

Battery and charger names are currently fixed to `BAT1` and `ACAD`. Edit the
top of `pwr_led.py` if yours differ.

## Install

```
sudo ./install.sh
```

## Uninstall

```
sudo ./install.sh uninstall
```

This removes the service and returns the LED to its default behaviour.

## Development

```
python3 -m unittest            # tests
./pwr_led.py --dry-run         # print LED changes without making them
sudo ./colour_test.sh          # step through the LED colours
sudo ./animation_test.sh       # preview animations
```

Stop the service before using the two preview scripts:
`sudo systemctl stop pwr-led`.

## Licence

[MIT](LICENSE)
