{ pkgs ? import <nixpkgs> {} }:

pkgs.mkShell {
  packages = with pkgs; [ cargo rustc rustfmt clippy labwc foot ];
  XLOCALEDIR = "${pkgs.xorg.libX11}/share/X11/locale";
}
