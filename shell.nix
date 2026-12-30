{ pkgs ? import <nixpkgs> {} }:

pkgs.mkShell {
  packages = with pkgs; [ cargo rustc rustfmt clippy labwc foot ];
}
