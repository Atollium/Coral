{ pkgs ? import <nixpkgs> {} }:

pkgs.mkShell {
  packages = with pkgs; [ cargo rustc rustfmt clippy labwc foot libnotify dbus ];
  XLOCALEDIR = "${pkgs.libx11}/share/X11/locale";
}
