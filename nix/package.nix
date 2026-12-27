{ lib, rustPlatform }:

let
  cargo = lib.importTOML ../Cargo.toml;
in
rustPlatform.buildRustPackage {
  pname = cargo.package.name;
  inherit (cargo.package) version;

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.lock
      ../Cargo.toml
      ../framework-glow.toml
      ../packaging/framework-glow.service
      ../src
    ];
  };
  cargoLock.lockFile = ../Cargo.lock;

  postInstall = ''
    install -Dm644 packaging/framework-glow.service -t $out/lib/systemd/system
    substituteInPlace $out/lib/systemd/system/framework-glow.service \
      --replace-fail /usr/bin/ $out/bin/
  '';

  meta = {
    inherit (cargo.package) description;
    homepage = cargo.package.repository;
    license = lib.licenses.mit;
    mainProgram = cargo.package.name;
    platforms = [ "x86_64-linux" ];
  };
}
