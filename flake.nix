{
  description = "Battery level and fingerprint prompts on the Framework Laptop 13 power button LED";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";

  outputs =
    { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
    in
    {
      packages.${system}.default = pkgs.callPackage ./nix/package.nix { };

      nixosModules.default = {
        imports = [ ./nix/module.nix ];
        services.framework-glow.package = pkgs.lib.mkDefault self.packages.${system}.default;
      };

      checks.${system} = {
        package = self.packages.${system}.default;
        nixos = pkgs.testers.runNixOSTest (import ./nix/test.nix self.nixosModules.default);
      };
    };
}
