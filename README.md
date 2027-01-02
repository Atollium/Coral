# Coral

A minimal, fast Wayland desktop shell for Linux, written in Rust. By Atollium.

**Alpha.** Expect bugs, missing features and changes to the config file.

Coral draws a bar on each monitor with a launcher, open apps, notifications,
clipboard history, volume, network, Bluetooth, battery, a clock and a button
that shows the desktop. See [SPEC.md](SPEC.md) for the plan.

## Requirements

- A Wayland compositor with layer-shell, such as labwc. GNOME has none.
- No other bar or notification service running alongside it.
- The services for the widgets you want: PipeWire or PulseAudio, NetworkManager,
  BlueZ and UPower. A widget without its service is hidden.
- `foot` or a terminal named in `$TERMINAL`, for apps that run in one.

## Install

With Nix:

    nix-env -if https://github.com/Atollium/Coral/archive/refs/tags/v0.1.0-alpha.tar.gz

Without Nix, with git and a Rust toolchain:

    git clone https://github.com/Atollium/Coral
    cargo install --locked --path Coral

That installs only the program. The licenses of what it includes are in
[licenses/](licenses) and
[assets/fonts/HankenGrotesk-OFL.txt](assets/fonts/HankenGrotesk-OFL.txt).
Install `xdg-utils` too, for the links and config file in settings.

## Start it with your session

In labwc, add this line to `~/.config/labwc/autostart`:

    coral &

Log out and back in. Other compositors have their own way to start programs.

The power buttons act on the whole machine.

## Try it in a window

`shell.nix` provides everything needed to build and test:

    nix-shell --run 'labwc -s "cargo run"'

From a desktop session, this opens labwc in a window with the bar inside.
To try the taskbar with some windows open:

    nix-shell --run "labwc -s \"sh -c 'foot & foot --app-id=notes & cargo run'\""

## Known limits

- Hidden and enterprise Wi-Fi networks cannot be joined.
- Live window previews need labwc 0.20 or later.
- Some widgets are unavailable on compositors that lack what they need.

## Widgets

Open apps sit in the middle. Every other widget can go on either side, in any
order: drag rows in Settings, under Widgets. The eye hides a widget, except the
launcher, and the gear opens its settings. Widgets this machine cannot use are
listed apart.
The positions described below are the defaults.

## Taskbar

- Click an app to focus it, and click the focused one to minimize it. With
  several windows, a click shows their previews.
- Rest on an app to see its windows. Click a card to focus it, middle-click or
  the X to close it.
- Middle-click or Shift+click an app to open a new window.
- Right-click to open a new window, move, pin, unpin or close.
- A moving line under an app means it is starting. It gives up after 20 seconds.
- A second dot marks an app with more than one window.
- Drag to reorder. Pins are saved in `~/.local/state/coral/pinned`.
- Rest on a closed pinned app, or on the launcher, overflow or show desktop button,
  to see its name.

In a popup, Tab and the arrows move, Enter chooses and Escape closes.

## Volume

The speaker left of the clock shows the default output, with a small red mic on it
while the microphone is muted. Scroll over it to
change the volume in steps of 5%, up to 100%, right-click it to mute, and rest
on it to see the level.
Click it for the mixer: the output, the microphone and each app that is
playing, up to seven, on two tabs. The name of a device opens a list to choose another one, and
clicking an icon mutes. Up, Down and Tab move through it, Left and Right change the
volume, Enter mutes or chooses and Escape closes. It needs PipeWire or
PulseAudio, and is hidden without one. On plain PulseAudio, apps already
playing may stay on the old output.

## Network

The icon right of the speaker shows the connection, in red when it has no
internet, with the missing signal dimmed behind it. Rest on it to see the name
and the current speeds, with a spinner until they are measured, right-click it to turn Wi-Fi on or off, and click it for
the networks in range: saved ones first, then the strongest, five at a time with
the rest a scroll away. Click a saved or open one to connect; a new secured one
asks for its password. The connected one, or the arrow of a saved one, opens its
details and speeds, where you can connect, disconnect or forget it. Hidden and enterprise networks cannot be
joined yet. It needs NetworkManager, and is hidden without it.

## Bluetooth

The icon right of the network shows whether Bluetooth is off, on or connected.
Rest on it to see the connected devices and their battery, right-click it to
turn Bluetooth on or off, and click it for the devices: connected first, then
paired, then those nearby, five at a time with the rest a scroll away. Click a
nearby one to pair and connect it, confirming or typing a code if asked. Click a
paired one to connect. A connected one, or the arrow of a paired one, opens its
details, where you can connect, disconnect or forget it. It searches only while
the popup is open, when this machine can also be found, and closing it cancels
a pairing. Pairing started from the
other device is asked about while the popup is open. Details also show the
address and services, and let you rename the device or stop trusting it. With
several adapters, a row in the popup switches between them. Devices that take
files have Send file in their details, and a file they send is asked about
while the popup is open and saved to Downloads. Files need BlueZ's OBEX
service. It needs BlueZ and an adapter, and is hidden
without them. On NixOS, set `hardware.bluetooth.enable = true`.

## Notifications

The bell right of the launcher opens the last 50 notifications, five at a time.
A dot on it means there are unread ones. New ones pop up in the corner while a
bar drains for five seconds, or until closed when critical; resting on one
pauses it. Critical
ones have a red mark. Click
one to open it, or use its buttons. Clear all asks first. Right-click the bell, or use the switch in
the list, for Do Not Disturb, which lets only critical ones pop up. Coral cannot
show them while another notification server is running; the bell stays and says
they are unavailable.

## Battery

The icon right of Bluetooth shows the charge, in red at 20% or less. Rest on it
to see the percentage and the time left, and click it for energy, health and
graphs of the charge and power draw over the last 12 hours. It needs UPower and is hidden without a
battery. On NixOS, set `services.upower.enable = true`.

## On-screen pop-ups

Volume, brightness, mute and default device changes show a small pop-up next to the bar, as
does choosing an entry in the clipboard history.

## Clipboard

The clipboard right of the bell keeps the last 50 texts and PNG images you
copied, until Coral closes. Click one to copy it again, then paste as usual. The
X removes one, and Clear all asks first. Anything a password manager marks as
secret is skipped, as is text over 64 KiB or an image over 16 MiB. Images share
64 MiB, and the oldest go first. When the app you copied from closes, Coral
keeps the text or image pasteable. It needs a compositor with `wlr-data-control`,
and is hidden without one.

## Calendar

Click the clock for the time and a month that starts on Monday. The arrows and the wheel change the month, and reopening returns
to this one. Page Up and Page Down change it from the keyboard, Home returns to
this month, and Escape closes.

## Launcher

Click the launcher button and type to search all apps. Tabs at the side list
all apps, pinned apps or one category. Tab and Shift+Tab switch tabs and reach
the power button. Arrows and Page Up and Page Down move, Enter
starts the app. Escape clears the search, then closes, and a click outside
closes. The list also scrolls with
the wheel. Right-click an app, or press the Menu key or Shift+F10, to open or
pin it. Ctrl+P pins or unpins the selected app. Drag apps on the Pinned tab to
reorder your pins, in step with the taskbar.

The bar at the bottom shows your name
and a power button with Restart, Shut down, Suspend and, when `XDG_SESSION_ID`
is set, Log out. All but Suspend ask first. These use `systemctl` and
`loginctl`, and act on the real machine even from a nested labwc.

The search field selects with the mouse (double-click for everything) or with
Shift and the arrows, Home and End. Ctrl+A, C, X and V select, copy, cut and
paste.

Dead keys, Compose and input methods work in the search field.

## Accent colors

Red, orange, yellow, green, blue (default), purple and pink. Set one in the
config file.

## Config

Coral reads `~/.config/coral/config.toml` and applies changes as you save it.
The file and every line in it are optional. These are the defaults:

```toml
accent = "blue"
theme = "dark"
bar = "bottom"
clock = "24-hour"
launcher_tab = "all"
reduced_motion = false
hide_date = false
show_seconds = false

[widgets]
left = ["launcher", "notifications", "clipboard"]
right = ["volume", "network", "bluetooth", "battery", "clock", "desktop"]
hidden = []
```

`theme` can be `"light"`, `bar` can be `"top"`, `clock` can be `"12-hour"`
and `launcher_tab` can be `"pinned"`.
The settings window, opened from the gear in the launcher, changes the same file.
A file with a mistake is ignored and Coral prints why. Saving a change closes
any open panel.

## Commands

Bind these to keys in your compositor:

- `coral launcher`: opens or closes the launcher.
- `coral notifications`: opens or closes the notification history.
- `coral calendar`: opens or closes the calendar.
- `coral clipboard`: opens or closes the clipboard history.
- `coral settings`: opens the settings window.
- `coral timer 10m`: starts a countdown. `90s`, `1h30m` and plain minutes work too.
- `coral timer toggle` and `coral timer reset`: pause, resume, repeat or reset it.
- `coral stopwatch toggle` and `coral stopwatch reset`: the same for the stopwatch.
- `coral taskbar focus`: arrows move along the whole bar, Enter activates, Menu
  or Shift+F10 does what a right-click does, Escape leaves. Run it again to leave.
- `coral taskbar activate 3`: acts as a click on the third app.

Live previews need labwc 0.20 or later. Elsewhere the popup lists titles.

Options go after `cargo run --`:

- `--top` puts the bar at the top.
- `--light` uses the light theme.
- `--reduced-motion` turns animations off.

For example: `nix-shell --run 'labwc -s "cargo run -- --top --light"'`

## To do

Text:

- [x] Font shaping
- [x] Kerning
- [x] Font fallback and emoji

Components:

- [x] Six interaction states, `icon`, `label`, `button`, `row`, `column`
- [x] Hover, press and active transitions
- [x] `popup`, keyboard input and focus ring
- [x] `list`, `text_input`, `tabs`
- [x] `slider`
- [x] `toggle`
- [x] `spinner`

Taskbar ([what finished means](SPEC.md#taskbar)):

- [x] Window list, click to focus and minimize
- [x] App icons, centered, Windows 11 style
- [x] Animations: open and close, re-centering, indicator line, click
- [x] Hover popup with window titles and close buttons
- [x] Live window previews
- [x] Right-click menu and pinned apps
- [x] Starting new windows (middle-click, Shift+click)
- [x] Drag to reorder
- [x] Overflow when buttons do not fit
- [x] Keyboard control and `coral` commands

Widgets:

- [x] Clock, calendar and show desktop
- [x] Launcher, with category tabs and power options
- [x] Volume: output, input, devices and apps
- [x] Internet: Wi-Fi and wired
- [x] Bluetooth
- [x] Notifications
- [x] Timer and clipboard
- [x] Battery, and the brightness pop-up

Also:

- [x] Config file, reloaded on change

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for the layout, and [AGENTS.md](AGENTS.md)
when working with an AI agent.

## Credits

- [MingCute](https://www.mingcute.com) icons ([license](licenses/MingCute.txt))
- [Geist](https://vercel.com/font) font ([license](licenses/Geist.txt))
- [Hanken Grotesk](https://github.com/marcologous/hanken-grotesk) font
  ([license](assets/fonts/HankenGrotesk-OFL.txt))
- [EvenLab](https://meetevenlab.vercel.app) colors ([license](licenses/Evenlab.txt))
- [Clearstem](https://github.com/aurora-silicon/clearstem) text rendering ([license](licenses/Clearstem.txt))
