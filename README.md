# Coral

A minimal, fast Wayland desktop shell for Linux, written in Rust. By Atollium.

Early development: it draws a bar on each monitor with a launcher button.
The button opens a popup with placeholder entries. The taskbar shows the
icons of open apps in the center: click one to focus it, and click the focused one to minimize it.
See [SPEC.md](SPEC.md) for the plan.

## Run

    nix-shell --run 'labwc -s "cargo run"'

From a desktop session, this opens labwc in a window with the bar inside.
To try the taskbar with some windows open:

    nix-shell --run "labwc -s \"sh -c 'foot & foot --app-id=notes & cargo run'\""

In the popup:

- Tab or Down moves to the next entry, Shift+Tab or Up to the previous one.
- Enter or Space chooses it.
- Escape, or a click elsewhere, closes the popup.

Choosing an entry only closes the popup for now.

Options go after `cargo run --`:

- `--top` puts the bar at the top.
- `--light` uses the light theme.
- `--demo` shows sample text on the launcher button (temporary).

For example: `nix-shell --run 'labwc -s "cargo run -- --top --light"'`

## To do

Text:

- [x] Font shaping
- [x] Kerning
- [x] Font fallback and emoji
- [x] Bundle Geist Mono

Components:

- [x] Six interaction states, `icon`, `label`, `button`, `row`, `column`
- [x] Hover, press and active transitions
- [x] `popup`, keyboard input and focus ring
- [ ] `list`, `slider`, `toggle`, `text_input`

Taskbar ([what finished means](SPEC.md#taskbar)):

- [x] Window list, click to focus and minimize
- [x] App icons, centered, Windows 11 style
- [ ] Animations: open and close, re-centering, indicator line, click
- [ ] Hover popup with window titles and close buttons
- [ ] Live window previews
- [ ] Right-click menu and pinned apps
- [ ] Starting new windows (middle-click, Shift+click)
- [ ] Drag to reorder
- [ ] Overflow when buttons do not fit
- [ ] Keyboard control and `coral` commands

Widgets:

- [ ] Clock and minimize all
- [ ] Launcher
- [ ] Volume, internet and Bluetooth
- [ ] Timer, clipboard and notifications
- [ ] Battery, and volume and brightness pop-ups

Also:

- [ ] Config file, reloaded on change

## Credits

- [Evenlab](https://meetevenlab.vercel.app) color space ([license](licenses/Evenlab.txt))
- [Phosphor](https://phosphoricons.com) icons ([license](licenses/Phosphor.txt))
- [Geist](https://vercel.com/font) fonts ([Sans license](licenses/Geist.txt), [Mono license](licenses/GeistMono.txt))
- [Clearstem](https://github.com/aurora-silicon/clearstem) text rendering ([license](licenses/Clearstem.txt))
