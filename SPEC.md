# Coral

By Atollium.

A minimal, fast Wayland desktop shell written in Rust, developed on NixOS.
It is a shell only, not a compositor or window manager.

## Principles

- **Rust only.** No Python, C or Lua in Coral or its chosen libraries. Nix is used for packaging. The compositor and system services are outside this rule.
- **Few dependencies.** Each new crate needs a clear reason.
- **Idle means idle.** No polling, and no measurable CPU use when nothing changes.
- **Excellent UI/UX.** Consistent, immediate and fully usable from the keyboard.
- **Easy to build with.** Reusable components that need no manual styling.

## Compatibility

- Targets Wayland compositors that support layer-shell (GNOME does not).
- labwc is used for testing.
- Features a compositor lacks are hidden (for example, minimize on niri).
- Some compositors may need their own protocol support (for example, KWin's window list).

## Bar

- Top or bottom (default: bottom), about 48 px, attached to the screen edge.
- One per monitor, each showing all open windows.

Widgets: Launcher, Taskbar, Clipboard, Timer, Notifications, Internet, Bluetooth, Output volume, Input volume, Clock, Minimize all.

### Behavior

- **Taskbar (Windows 11 style):** click to focus, click the focused app to minimize. Windows of one app share an icon. A short line means running; a longer accent line means focused.
- **Pinned apps:** right-click to pin or unpin. Stored in a state file, separate from the config.
- **Launcher:** apps only.
- **Clipboard:** text and images, 50 items, memory only.
- **Notifications:** pop-ups at the corner nearest the bell, history list, Do Not Disturb.
- **Shortcuts:** bound in the compositor to commands such as `coral launcher`.

## Interactions

- **Tooltips:** on icon-only controls, after a short delay.
- **Mouse:** left-click opens, right-click shows more options, scroll over volume adjusts it.
- **Timer:** one countdown and one stopwatch. The countdown ends with a notification and no sound.
- **Reduced motion:** a config option turns animations off.

## Also in version 1

- **Battery widget:** hidden on machines without a battery.
- **Volume and brightness pop-ups:** shown when media keys change them.
- **Clock:** 24-hour with date by default; 12-hour is a config option.

## Design system

| Token | Values |
|---|---|
| Spacing | 4, 8, 12, 16, 24 |
| Radius | 6, 10, full |
| Text size | 12, 14, 18 |
| Color | `bg`, `surface`, `hover`, `text`, `muted`, `accent`, `danger` |
| Motion | 120 ms hover, 180 ms popups |

- **Color:** Evenlab, ported to Rust and tested against the original's output. Keep its MIT notice.
- **Theme:** dark (default) and light.
- **Accent:** pink (#F26D8E, Evenlab 0.63 0.31 11), changeable. Dark text on it; a deeper shade for accent text and lines in light mode.
- **Fonts:** Geist Sans (default) and Geist Mono, bundled with their license.
- **Icons:** Phosphor. Regular by default, Fill for active. Embed only those used.

## Interaction states

**Rule:** everything interactable has all six states.

| | Idle | Hovered | Pressed |
|---|---|---|---|
| **Inactive** | Idle | Idle + Hovered | Idle + Pressed |
| **Active** | Active | Active + Hovered | Active + Pressed |

- **Active** means on, open, selected or focused, depending on the component (toggle on, popup open, focused app).
- States are built into the shared components and color tokens, so widgets never define them.
- Each of the six must be visibly distinct, in dark and light themes.
- Hover, press and active changes use the 120 ms transition.
- A keyboard focus ring is drawn on top of any state.

**Disabled** is the one exception: a single dimmed style with no hover or press response.

## Components

`row`, `column`, `icon`, `label`, `button`, `slider`, `toggle`, `list`, `text_input`, `popup`

Each handles its own styling, hover, focus and keyboard input.

```rust
// Proposed API
button(row![icon(Icon::SpeakerHigh), label("40%")])
    .on_click(Msg::ToggleVolume)
    .on_scroll(Msg::VolumeBy)
```

## Stack

| Need | Choice |
|---|---|
| Wayland and layer-shell | `smithay-client-toolkit` (without its `xkbcommon` feature) |
| Window list and clipboard protocols | `wayland-protocols-wlr` |
| Keyboard | `kbvm` |
| Event loop | `calloop` |
| Drawing | `tiny-skia` |
| Text | `cosmic-text` for shaping and fallback, `swash` with the Clearstem crate |
| Icons | `resvg` |
| Network, Bluetooth, notifications | `zbus` |
| Volume | `pulseaudio` crate |
| Time | `jiff` |
| Config | TOML, parsed with `toml` |

## Text rendering

- Use the pure-Rust Clearstem crate (`rust/clearstem/` in `aurora-silicon/clearstem`, MIT) for all text: stem darkening and linear-light blending.
- Rasterize with `swash` (its `swash` feature), pinned to a specific commit, and keep text in one module.
- Do not use its FreeType, Cairo or GTK patches.
- Mode: `coretext`.
- Cache glyphs so idle and redraw costs stay low.
- Emoji and complex scripts need shaping and font fallback (for example, `cosmic-text`).

## Performance rules

- One event loop that sleeps until an event arrives.
- Clock wakes once a minute; per-second updates only while a countdown is visible.
- Redraw only changed areas; request frames only while animating.
- Create popups on open and destroy them on close.
- Cache rasterized icons per size and scale.
- Check idle wakeups with `powertop` after each feature.

## Config

One optional TOML file, reloaded on change. Coral works without it and never rewrites it.

## Not in version 1

System tray, lock screen, wallpaper, settings window, launcher file search and calculator.

## License

MIT

## Build order

1. Project structure, Nix shell, color tokens, empty bar
2. Component kit
3. Taskbar
4. Clock and minimize all
5. Launcher
6. Volume, internet, Bluetooth
7. Timer, clipboard, notifications
