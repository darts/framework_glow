# Runs the service in a VM. Fake LED and power supply directories are mounted
# over the real ones in /sys.
module:
{
  name = "framework-glow";

  nodes.machine =
    { lib, ... }:
    {
      imports = [ module ];
      services.framework-glow = {
        enable = true;
        # Differs from the default, which would show green at 55%.
        settings.levels = {
          red = 0;
          yellow = 20;
          green = 60;
        };
      };
      boot.kernelModules = [ "led-class" ]; # creates /sys/class/leds
      # The test starts it once the fake hardware is in place.
      systemd.services.framework-glow.wantedBy = lib.mkForce [ ];
    };

  testScript = ''
    led = "/fake/leds/chromeos:multicolor:power"
    battery = "/fake/power/BAT0"

    machine.wait_for_unit("multi-user.target")
    machine.succeed(
        f"mkdir -p {led} {battery} /fake/power/AC",
        f"echo red green blue yellow white amber > {led}/multi_index",
        f"echo Battery > {battery}/type",
        f"echo 55 > {battery}/capacity",
        f"echo Discharging > {battery}/status",
        "echo Mains > /fake/power/AC/type",
        "echo 0 > /fake/power/AC/online",
        "mount --bind /fake/leds /sys/class/leds",
        "mount --bind /fake/power /sys/class/power_supply",
    )

    machine.succeed("systemctl start framework-glow")

    with subtest("uses the configured levels"):
        machine.wait_until_succeeds(f"grep -x '0 0 0 100 0 0' {led}/multi_intensity", timeout=15)
        machine.succeed(f"grep -x none {led}/trigger")

    with subtest("follows the battery"):
        machine.succeed(f"echo 10 > {battery}/capacity")
        machine.wait_until_succeeds(f"grep -x '100 0 0 0 0 0' {led}/multi_intensity", timeout=30)

    with subtest("can delay sleep"):
        machine.succeed("systemd-inhibit --list | grep framework-glow")

    with subtest("hands the LED back after stopping or crashing"):
        machine.succeed("systemctl stop framework-glow")
        machine.succeed(f"grep -x chromeos-auto {led}/trigger")
        machine.succeed("systemctl start framework-glow")
        machine.wait_until_succeeds(f"grep -x none {led}/trigger", timeout=15)
        machine.succeed("systemctl kill -s KILL framework-glow")
        machine.wait_until_succeeds(f"grep -x chromeos-auto {led}/trigger", timeout=4)
        machine.wait_until_succeeds(f"grep -x none {led}/trigger", timeout=15)
  '';
}
