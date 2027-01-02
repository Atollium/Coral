# Contributing to Coral

Read [SPEC.md](SPEC.md) first. It holds the decisions and rules.

## Layout

    src/
      main.rs      startup and event loop
      config.rs    the config file
      transition.rs theme and bar position animations
      app.rs       shared state and Wayland event handlers
      bar.rs       the bar surface and drawing
      popup.rs     popup surfaces; popup/ holds what goes in them
      overlay.rs   the launcher's surfaces
      control.rs   actions across the bar and popups
      keyboard.rs  key handling
      ime.rs       input methods
      ipc.rs       the `coral` commands
      ui/          design system: colors, tokens, motion and components
      widgets/     one file per bar widget, with a folder for its parts
      services/    system access: apps and windows, network, Bluetooth, volume,
                   notifications and the session
    licenses/      licenses of ported and bundled work

## Where things go

- Widgets use `ui` components. Colors and shared sizes come from `ui/theme.rs`.
- Widgets get system data from `services`, and never talk to D-Bus directly.
- Create a folder when its first file is needed. One crate until there is a reason to split.

## Before sending a change

    nix-shell --run 'cargo fmt && cargo clippy && cargo test'
