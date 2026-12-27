# framework_glow

Shows battery level and fingerprint prompts on the Framework Laptop 13 power
button LED. Linux only. Unofficial, and not affiliated with Framework.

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
- x86_64 Linux with systemd
- `fprintd` for the fingerprint feedback

## Install

With [mise](https://mise.jdx.dev) and a C compiler installed:

```
mise trust && mise install
mise run install
```

To remove it, keeping your settings file:

```
mise run uninstall
```

## Settings

Colours, thresholds and animations are in `/etc/framework-glow.toml`. After
editing:

```
framework-glow --check
sudo systemctl restart framework-glow
```

## Development

```
mise run test
mise run lint
mise run build
cargo run -- --dry-run     # print LED changes without making them
sudo ./colour_test.sh      # step through the LED colours (stop the service first)
```

## Licence

[MIT](LICENSE)
