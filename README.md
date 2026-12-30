# Coral

A minimal, fast Wayland desktop shell for Linux, written in Rust. By Atollium.

Early development: it currently draws an empty bar on each monitor.
See [SPEC.md](SPEC.md) for the plan.

## Run

    nix-shell --run 'labwc -s "cargo run"'

From a desktop session, this opens labwc in a window with the bar inside.
Use `labwc -s "cargo run -- --top"` for a top bar.
