{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.services.framework-glow;
  toml = pkgs.formats.toml { };
  exe = lib.getExe cfg.package;

  # Bad settings fail the rebuild instead of the running service.
  settingsFile = pkgs.runCommand "framework-glow.toml" { } ''
    cp ${toml.generate "framework-glow.toml" cfg.settings} $out
    ${exe} --check --config $out
  '';
in
{
  options.services.framework-glow = {
    enable = lib.mkEnableOption "battery and fingerprint feedback on the Framework power button LED";

    package = lib.mkOption {
      type = lib.types.package;
      description = "The framework-glow package to use.";
    };

    settings = lib.mkOption {
      inherit (toml) type;
      default = { };
      example = {
        levels = {
          red = 0;
          yellow = 25;
          green = 60;
        };
        animations.battery_low = [ ];
      };
      description = ''
        Settings, as described in `framework-glow.toml` in the repository.
        Anything left out keeps its default. If you set `levels`, list every
        colour you want to use.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];
    systemd.packages = [ cfg.package ];
    systemd.services.framework-glow = {
      wantedBy = [ "multi-user.target" ];
      # The empty entry clears the command from the packaged unit.
      serviceConfig.ExecStart = [
        ""
        "${exe} --config ${settingsFile}"
      ];
    };
  };
}
