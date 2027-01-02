{ pkgs ? import <nixpkgs> {} }:

pkgs.rustPlatform.buildRustPackage {
  pname = "coral";
  version = (pkgs.lib.importTOML ./Cargo.toml).package.version;
  # Leaves out build output, which is large.
  src = pkgs.lib.cleanSourceWith {
    src = pkgs.lib.cleanSource ./.;
    filter = path: type: !(type == "directory" && baseNameOf path == "target");
  };

  cargoLock = {
    lockFile = ./Cargo.lock;
    # Clearstem comes from git.
    allowBuiltinFetchGit = true;
  };
  # Tests run during development, not while installing.
  doCheck = false;

  nativeBuildInputs = [ pkgs.makeWrapper ];
  postInstall = ''
    wrapProgram $out/bin/coral \
      --set-default XLOCALEDIR ${pkgs.libx11}/share/X11/locale \
      --suffix PATH : ${pkgs.xdg-utils}/bin
    install -Dm644 -t $out/share/licenses/coral \
      LICENSE licenses/* assets/fonts/HankenGrotesk-OFL.txt
  '';

  meta = {
    description = "A minimal, fast Wayland desktop shell for Linux";
    homepage = "https://github.com/Atollium/Coral";
    license = pkgs.lib.licenses.mit;
    mainProgram = "coral";
    platforms = pkgs.lib.platforms.linux;
  };
}
