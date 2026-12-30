# Contributing to Coral

Read [SPEC.md](SPEC.md) first. It holds the decisions and rules.

## Layout

    src/
      main.rs      startup and event loop
      app.rs       shared state and Wayland event handlers
      bar.rs       the bar surface and drawing
      ui/          design system: colors, tokens, then components
      widgets/     (planned) one file per bar widget
      services/    (planned) system access: volume, network, Bluetooth
    licenses/      licenses of ported and bundled work

## Where things go

- Widgets use `ui` components. They never pick colors or sizes themselves.
- Widgets get system data from `services`, and never talk to D-Bus directly.
- Create a folder when its first file is needed. One crate until there is a reason to split.

## Before sending a change

    nix-shell --run 'cargo fmt && cargo clippy && cargo test'
