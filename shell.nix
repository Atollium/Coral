{ pkgs ? import <nixpkgs> {} }:

pkgs.mkShell {
  packages = with pkgs; [ cargo rustc rustfmt clippy labwc foot libnotify dbus xdg-utils ];
  XLOCALEDIR = "${pkgs.libx11}/share/X11/locale";
}
