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

### NixOS

Add the flake input and module to your configuration:

```nix
{
  inputs.framework-glow.url = "github:darts/framework_glow";

  outputs = { nixpkgs, framework-glow, ... }: {
    nixosConfigurations.my-laptop = nixpkgs.lib.nixosSystem {
      modules = [
        ./configuration.nix
        framework-glow.nixosModules.default
        {
          services.framework-glow = {
            enable = true;
            # Optional. Same names as framework-glow.toml.
            settings.levels = { red = 0; yellow = 25; green = 60; white = 95; };
          };
        }
      ];
    };
  };
}
```

Bad settings fail the rebuild. Set `enable = false` to remove it.

### Other distros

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

On NixOS, use `services.framework-glow.settings` instead.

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
mise run nix-check         # test the NixOS module in a VM (needs Nix and KVM)
cargo run -- --dry-run     # print LED changes without making them
sudo ./colour_test.sh      # step through the LED colours (stop the service first)
```

## Licence

[MIT](LICENSE)
