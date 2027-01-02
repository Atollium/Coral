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

## Design language

Flat, dense and quiet. A surface earns attention only through what it does.

- A visual identity comes from shape, layout and components, not only color.
- Panels float apart from the bar, with one 1 px edge. No shadows, glows, gradients or shine.
- Panels are flat: no cards inside them. A hairline separates groups, spacing separates rows.
- One filled accent control per surface, for its main action or today. On switches and sliders are filled too.
- Open, current and selected things are a step of gray, never a tint. A connected network or device also has an accent icon. Buttons that sit apart from a list have an outline.
- Status icons, the launcher and the clock on the bar are 32; apps are 40.
- Headings carry no icons. List headings are small muted captions.
- Tabs in a row are a segmented control, text only: the selected one is a raised segment with no hover, which fades between tabs. The selected side tab is a step of gray. A short 2 px line in the accent color slides to the selected tab in 120 ms, under a row tab and at the left of a side tab.
- Facts are a muted name at the left and the value at the right.
- Context menus are text only, in at most three groups. No action ends with an ellipsis. The power menu keeps an icon on every row.
- The current choice in a menu has a check mark.
- Icons are muted. Accent is only for what is on or connected, the main action, focus, the caret, the focused app's capsule and a menu's check mark. Never navigation, headings or decoration, except the line under or beside the selected tab.
- A destructive action is always red, both the one that asks first and the button that commits it. A disabled one is dimmed.
- A dialog that destroys nothing ends under a hairline: Cancel at the left, a filled button at the right.
- Switches are 32 by 20: outlined when off, filled when on. Sliders have a thin track and a round handle.

## Bar

- Top or bottom (default: bottom), about 48 px, attached to the screen edge.
- One per monitor, each showing all open windows.

Widgets, from the left by default: Launcher, Notifications, Clipboard, Taskbar, Volume (output and input), Internet, Bluetooth, Battery, Clock, Minimize all. Every widget but the taskbar can go on either side, in any order.

### Behavior

- **Taskbar:** Windows 11 style, see [Taskbar](#taskbar).
- **Pinned apps:** right-click to pin or unpin. Stored in a state file, separate from the config.
- **Launcher:** apps only. Category tabs at the side, switched with Tab and Shift+Tab, which also reach the foot row. Type to search all apps; arrows, Page Up and Page Down move; Enter starts. Escape clears the search, then closes; a click outside closes. Right-click pins to the taskbar. A foot row has the user name, a settings button and power options; options that end the session ask first, with Cancel focused. No shortcut hints are written in the interface.
- **Clipboard:** text and images, 50 items, memory only.
- **Notifications:** pop-ups at the corner nearest the bell, history list, Do Not Disturb.
- **Shortcuts:** bound in the compositor to commands such as `coral launcher`.

## Taskbar

Modelled on Windows 11. It is finished when everything below works.

### Buttons

- App icons, centered on the bar. The launcher starts at the left.
- Windows of one app share a button.
- Focused app: quiet highlight and an accent capsule. Running: a gray dot.
- Pinned apps come first and stay when closed, with no line. Clicking one starts it.
- When buttons no longer fit, they shrink, then the rest go into an overflow popup.

### Mouse

- **Left-click, one window:** focus it, or minimize it if it is focused.
- **Left-click, several windows:** open the previews to pick one.
- **Left-click, pinned and closed:** start the app.
- **Middle-click or Shift+click:** start a new window.
- **Right-click:** menu with New window, Pin or Unpin, Move left or right, and Close window or Close all (asks first).
- **Drag:** reorder. The order of pinned apps is saved.

### Hover popup and window previews

- Resting on a button for 400 ms opens a popup above it (below, for a top bar).
- One card per window, padded 8: icon, title, close button and a live thumbnail. The thumbnail has a 1 px outline, which holds its place until the picture arrives.
- Clicking a card focuses that window. Middle-click closes it.
- Resting on a card shows that window alone, where the compositor allows it.
- Moving to another button switches the popup without the delay. It closes shortly after the pointer leaves both the button and the popup.
- A pinned app with no windows shows only its name.
- Thumbnails update only while the popup is open.

### Animations

| What | Motion |
|---|---|
| Hover and press | 60 ms fade |
| On, open and selected | 120 ms fade |
| Indicator line | 120 ms change of length and color |
| Tooltip text changes | 120 ms change of width |
| App opens or closes | 180 ms: icon scales and fades, neighbors slide to re-center |
| Click | the fill darkens while held; nothing moves |
| Drag | other icons slide out of the way |
| Tab switch | 180 ms: the new page fades in and slides 16 px, from the side of its tab in a row and always from below beside side tabs |
| Graph | A smooth line over a shaded area, scrolling left one sample a second |
| Live value | 250 ms: a spinner fades into the first value; later each changed character rolls a few pixels with a very brief fade, up when the value rises and down when it falls. Tooltip percentages roll too |
| Popup, menu and launcher | 180 ms fade and 4 px slide, in and out |
| Minimize and restore | the compositor is told where the button is, so its animation can aim there |

The reduced motion option turns all of these off. No frames are requested when nothing moves.

### Keyboard

- Compositor shortcuts run commands such as `coral taskbar focus` and `coral taskbar activate 3`.
- Arrows move along the whole bar: launcher, notifications, clipboard, apps, widgets, clock and minimize. Home and End jump to its ends. Enter activates, the menu key does what a right-click does, Escape leaves.
- The focused button shows its tooltip at once; Escape hides it first.
- Popups opened from the keyboard start on a control that changes nothing, and closing one returns to the bar.
- Sliders take Left and Right, Page Up and Page Down, Home and End.

### What previews need

- `ext-image-copy-capture-v1` with `ext-foreign-toplevel-image-capture-source` (labwc 0.20 and later, partial support).
- These list windows separately from the window management protocol, so the two lists are matched by app id and title.
- Without them, cards show the icon and title only.

## Internet

Uses NetworkManager over the system D-Bus. It is finished when everything below works.

- **Icon:** right of volume. Wi-Fi strength over a dim full-strength icon, wired, connecting or not connected. Red when there is no internet or a sign-in is needed. Hidden without NetworkManager.
- **Tooltip:** the connection's name, what is wrong with it, and the download and upload speed, sampled once a second only while it is open. A spinner stands in until the first speed is measured, and a speed that cannot be read says Unknown.
- **Signal:** each network in the list shows its strength over the same dim full-strength icon, connected or not.
- **Click:** a popup, kept 8 px from the screen edge, with a Wi-Fi toggle and the networks in range: the current one first and marked, then saved ones, then the strongest. Five show at a time; scroll for more.
- **Connecting:** a click connects to a saved or open network. A new secured one asks for its password in the popup, hidden as it is typed. A failure is shown there.
- **Details:** opened by a click on the connected network or the chevron of a saved one. They show security and addresses, then signal, download and upload grouped together, each with a graph of the last minute (signal only for Wi-Fi), with Connect or Disconnect, and Forget in red (asks first).
- **Right-click:** turns Wi-Fi on or off.
- **Keyboard:** arrows move, Enter chooses, Escape goes back, then closes.
- **Not in version 1:** VPN, static addresses, hidden and enterprise networks.

## Bluetooth

Uses BlueZ over the system D-Bus. It is finished when everything below works.

- **Icon:** right of Internet. Off, on or connected. Hidden without BlueZ or an adapter.
- **Tooltip:** connected devices, with battery level where reported.
- **Click:** a popup, kept 8 px from the screen edge, with a Bluetooth toggle and devices: connected first and marked, then paired, then nearby, each by name. Five show at a time; scroll for more.
- **Discovery:** only while the popup is open, paused while pairing or connecting.
- **Connecting:** a click connects a paired device, or pairs, trusts and connects a new one. A code to confirm or type is shown in the popup, and a PIN is entered there. A failure is shown there. Closing the popup cancels a pairing.
- **Details:** opened by a click on a connected device or the chevron of a paired one. State and battery, then type, address, services and signal where known, then Connect or Disconnect, Send file, Rename and Forget (asks first), and a Trusted switch at the bottom.
- **Incoming pairing:** while the popup is open this machine can be found, and another device's request is confirmed there.
- **Adapters:** with more than one, a row switches which one the toggle, list and icon follow.
- **Right-click:** turns Bluetooth on or off.
- **Keyboard:** arrows move, Enter chooses, Escape goes back, then closes. Escape while pairing cancels it.
- **Sending files:** from the details of a paired device that takes them. The system file chooser picks the file, or without one the popup lists the home folder. Progress and Cancel are shown there.
- **Receiving files:** while the popup is open, a paired device's file is asked about and saved to Downloads.

## Notifications

Coral is the desktop's notification server (`org.freedesktop.Notifications`). It is finished when everything below works.

- **Icon:** a bell right of the launcher, with a dot for unread and a slash while Do Not Disturb is on. Always shown. When Coral cannot be the notification server, its tooltip and panel say they are unavailable.
- **Pop-ups:** at most three, newest first, at the corner nearest the bell. A bar drains over 5 s and the pop-up goes when it is empty; hovering one pauses its bar, which fades to gray. Critical ones, and those that ask never to expire, stay until closed. Critical ones carry a red mark, in pop-ups and history.
- **Content:** app icon, title, up to two lines of plain body text, a close button and up to three action buttons. No inline images or reply fields.
- **Click:** runs the default action if there is one, and removes the notification.
- **History:** the bell opens the last 50, five at a time, with the time each arrived, its action buttons and Clear all (asks first). Memory only. Ones marked transient are left out.
- **Activation:** an action passes the app a token so it can come forward.
- **Keyboard:** `coral notifications` opens or closes the history. Arrows move, Enter chooses, Escape closes.
- **Do Not Disturb:** a switch in the history and a right-click on the bell. Only critical pop-ups show; everything is still recorded.

## Clipboard

- **Icon:** a clipboard right of the bell. Hidden when the compositor has no `wlr-data-control`.
- **History:** the last 50 copied texts and PNG images, newest first, five at a time. Text over 64 KiB, images over 16 MiB and anything a password manager marks as secret are left out. Images share 64 MiB, and the oldest go first. A copy offered as both is kept as text. Memory only.
- **Images:** a row shows a small outlined preview and the size in pixels.
- **Rows:** 32 high, the same as Clear all.
- **Closing apps:** when the clipboard empties, Coral offers the last copy again if it is in the history. Secret, removed and cleared copies stay gone.
- **Choosing:** a click copies the entry again, which moves it to the top, and closes the popup. Each entry has a remove button, and Clear all asks first.
- **Keyboard:** `coral clipboard` opens or closes it. Arrows move, Enter chooses, Escape goes back, then closes.

## Battery

Uses UPower over the system D-Bus.

- **Icon:** right of Bluetooth: low, medium, high or charging. Red at 20% or less. Hidden without a battery or UPower.
- **Tooltip:** the charge, and the time left or until full where UPower reports it.
- **Click:** a popup with the status, time left or to full, energy, health and charge cycles where reported, then the charge and power draw, each with a graph of the last 12 hours from UPower's history.

## On-screen pop-ups

- **Where:** centered, 8 px from the bar, over everything. It takes no clicks or focus.
- **Behavior:** one of each kind (volume, brightness, device, clipboard, timer), at most three. A new kind appears nearest the bar and the others glide away from it; a repeat updates its own in place. At the limit, the one due to leave soonest goes. Each leaves after 1.5 s, the timer's after 10 s.
- **Volume:** output and microphone level or mute, drawn as icon, bar and value. Red when muted. Not shown while the mixer or the volume tooltip is open.
- **Motion:** a pop-up makes way for another in 180 ms. The bar glides to its new value and the changed characters roll, both in 250 ms.
- **Device:** the new default output or input by name.
- **Brightness:** the first backlight's level, drawn like volume, whenever it changes. Read from sysfs and woken by the kernel, not polled.
- **Clipboard:** "Copied" after choosing an entry from the history.
- **Timer:** "Timer finished" in red, until 10 s pass or the countdown is reset, restarted or extended.
- **Size:** 40 high and as wide as its content, at most 240.

## Calendar

- **Click the clock:** a popup with the time including seconds in large text, which rolls as it changes, and one month under a dividing line.
- **Month:** starts on Monday, always six weeks. Today is filled with the accent, in its deeper shade in light mode, and days of other months are smaller and muted. Days are display only.
- **Moving:** the arrows or scrolling change the month, and the days fade and slide in from that side. Reopening returns to this month.
- **Timer and stopwatch:** two rows under a dividing line below the month, one countdown and one stopwatch. The countdown shows hours, minutes and seconds, up to 99:59:59. Typing more than a box holds sets it to its most. Clicking one of them selects it for typing, with an accent outline; Up and Down step it and Left and Right move. Scrolling over one steps it before it starts. Minus and plus change a minute at any time; while it runs they change what is left, and plus on a finished countdown runs it again for that minute. Minus never takes it to zero, and plus dims when what is left is 99:59:59. Enter starts it. Play on a finished countdown repeats it, and Reset returns to the length that was set. Reset fades in once there is something to reset and fades out after. The stopwatch stops at 99:59:59.99. The stopwatch shows hundredths in the popup, in the same three columns, and seconds on the bar. Its digits roll as the countdown's do, all but the hundredths. Past an hour its columns are hours, minutes and seconds. Both keep counting through suspend and ignore changes to the system clock. Neither is kept across restarts.
- **On the bar:** the clock keeps room for the widest time, so changing the format moves nothing. While a countdown or stopwatch is started, it grows to the left with their times, the two stacked and aligned at the right, 12 from the time and date. It grows and shrinks in 180 ms and changing digits roll, as do the clock and date. A paused one is muted.
- **Finishing:** the countdown ends with an on-screen pop-up and no sound. It stays at zero, red on the bar and in the calendar, until reset, repeated or extended.
- **Commands:** `coral timer 10m` (also `90s`, `1h30m`, or a bare number of minutes) starts a countdown, replacing any other. `coral timer toggle`, `coral timer reset`, `coral stopwatch toggle` and `coral stopwatch reset` act as the buttons do.
- **Keyboard:** `coral calendar` opens or closes it. Page Up and Page Down change the month, Home returns to today, Escape closes.
- **Idle:** it updates once a second only while open, or while the countdown or stopwatch runs.

## Interactions

- **Tooltips:** on icon-only controls, after a short delay. As wide as their content. When that changes while one is open, the width glides over 120 ms.
- **Headers:** a panel with a switch or a way back has it as a header, with a dividing line under it. The clipboard has its name there. The launcher and volume have none.
- **Empty states:** an empty launcher list says why, and how to pin when nothing is pinned.
- **Mouse:** left-click opens, right-click shows more options, scroll over volume adjusts it and unmutes, right-click on it mutes.
- **Reduced motion:** a config option turns animations off.
- **Confirming:** Cancel sits where the click that asked was, so Forget and Clear all stack their buttons and a double click cannot land on the destructive one, and the power menu ignores clicks on its confirmation for 400 ms.
- **Lists under the pointer:** networks and devices keep their order while the pointer is over them.

## Also in version 1

- **Battery widget:** see [Battery](#battery).
- **Muted microphone:** marked on the volume icon.
- **Brightness pop-up:** shown when media keys change it.
- **Clock:** 24-hour with date by default; 12-hour is a config option.

## Design system

| Token | Values |
|---|---|
| Spacing | 2, 4, 8 |
| Radius | 6 controls, rows and tooltips; 10 panels |
| Control height | 24, 32, 40; buttons and menu rows are 32; list rows are 44 (32 in the clipboard), 2 apart |
| Padding | 4 in menus and the launcher; 8 in panels; 12 at the sides of on-screen pop-ups |
| Panel width | 320; 296 for the calendar |
| Stroke | 1 lines, 2 focus and tab lines, 4 marks |
| Shadows and glows | none |
| Icon size | 12 marks, 16 chevrons and beside text, 18 alone, 20 app icons in popups, 24 on the bar and beside two lines |
| Text styles | 14 and 12, each as `text` or `muted`, in regular; 14 medium for titles; 22 medium for the calendar’s time and a pairing code. Digits are tabular |
| Motion | 60 ms hover and press, 120 ms states, 180 ms popups and tab switches, 250 ms live values, one spinner turn in 800 ms; movement eases with cubic-bezier(.205, .06, .05, .965), switches with (.59, .01, .1, 1) |

### Color

Colors are EvenLab lightness, chroma and hue, converted in `ui/color.rs`. EvenLab lightness is CIE L*, so one lightness gives the same contrast at every hue. Surfaces and text are pure gray, with no chroma.

| Role | Dark | Light | Use |
|---|---|---|---|
| `bg` | 0.11 | 0.955 | the bar, text fields and segmented tracks |
| `surface` | 0.15 | 1.0 | panels, menus and tooltips |
| `hover`, `pressed` | 0.21, 0.27 | 0.92, 0.84 | pointer states |
| `selected`, `selected_hover`, `selected_pressed` | 0.25, 0.29, 0.31 | 0.875, 0.855, 0.82 | open, current or selected things |
| `thumb` | 0.26 | 1.0 | the selected segment of tabs |
| `divider`, `border` | 0.23, 0.28 | 0.905, 0.855 | lines inside a panel; the edge of panels and outlined buttons |
| `outline` | 0.52 | 0.57 | the edge of a control that is off, and the scrollbar |
| `faint` | 0.50 | 0.62 | disabled controls |
| `muted`, `text` | 0.76, 0.94 | 0.35, 0.16 | secondary and primary words |
| `accent`, `accent_hover`, `accent_pressed`, `on_accent` | 0.76 | 0.42 | the main action, switches, sliders, focus and marks |
| `danger` | 0.75 | 0.355 | destructive, failed or needing attention |
| `selection` | mixed | mixed | selected text |

- **Solid colors:** every state and text color is a token. Opacity is only for motion.
- **Contrast:** text, muted and danger are 4.5:1 or better on every ground, accent marks and control outlines 3:1, for all accents in both themes. A test in `ui/theme.rs` holds this.
- **Red:** `danger` marks ending the session, Forget, Clear all and closing windows (always), errors, a missing internet connection, battery at 20% or less, muted audio, critical notifications and the unread dot.
- **Readable:** errors, facts, questions and codes use `text` or `danger`. `muted` is for secondary lines, fact names and empty states.
- **Theme:** dark (default) and light.
- **Accent:** seven, blue by default. Changeable once there are settings. Dark uses a light shade with dark text; light uses a deep shade with white text.

| Accent | Chroma | Hue |
|---|---|---|
| Red | 0.258 | 30.6 |
| Orange | 0.244 | 52.4 |
| Yellow | 0.239 | 80.0 |
| Green | 0.250 | 152.2 |
| Blue (default) | 0.261 | 255.1 |
| Purple | 0.268 | 292.2 |
| Pink | 0.247 | 358.3 |

- **Fonts:** Hanken Grotesk (default) and Geist Mono, bundled with their license.
- **Icons:** MingCute. Line by default, Fill for active. Embed only those used.

## Interaction states

**Rule:** everything interactable has all six states.

| | Idle | Hovered | Pressed |
|---|---|---|---|
| **Inactive** | Idle | Idle + Hovered | Idle + Pressed |
| **Active** | Active | Active + Hovered | Active + Pressed |

- **Active** means on, open, selected or focused, depending on the component (toggle on, popup open, focused app).
- States are built into the shared components and color tokens, so widgets never define them.
- Each of the six must be visibly distinct, in dark and light themes.
- Hover and press answer in 60 ms, active changes in 120 ms.
- A keyboard focus ring is drawn on top of any state. A text field shows its caret instead.

**Exceptions:** disabled is a single dimmed style with no hover or press response. A text field keeps one fill, or none as the header of a panel, so selected text stays visible.

The selected row of a list shows only once the arrows are in use (with its line) or while searching.

## Components

`row`, `column`, `icon`, `label`, `button`, `spinner`, `slider`, `toggle`, `list`, `tabs`, `text_input`, `popup`, `footer`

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
| Time | `jiff`, and `rustix` for the boot clock |
| Config | TOML, parsed with `toml` |

## Text rendering

- Use the pure-Rust Clearstem crate (`rust/clearstem/` in `aurora-silicon/clearstem`, MIT) for all text: stem darkening and linear-light blending.
- Rasterize with `swash` (its `swash` feature), pinned to a specific commit, and keep text in one module.
- Do not use its FreeType, Cairo or GTK patches.
- Mode: `coretext`.
- Stem darkening is off for light text and at half strength for dark text. Full strength looked too heavy.
- Cache glyphs so idle and redraw costs stay low.
- Emoji and complex scripts need shaping and font fallback (for example, `cosmic-text`).

## Performance rules

- One event loop that sleeps until an event arrives.
- Clock wakes once a minute; per-second updates only while the calendar is open or a countdown or stopwatch runs.
- Redraw only changed areas; request frames only while animating.
- Create popups on open and destroy them on close.
- Cache rasterized icons per size and scale.
- Check idle wakeups with `powertop` after each feature.

## Config

One optional TOML file, reloaded on change. Coral works without it and rewrites it only when a setting is changed in the settings window, which drops comments.

## Settings

A 560 by 500 window opened from the launcher's foot row or `coral settings`, with categories at the side. Each setting sits in an outlined box with an example of what it does. Appearance has the theme, accent swatches and reduced motion; Bar has the position, clock format and date; About has the version, license, credits and a reset, which asks first. A change saves at once. Theme and accent colors fade in 250 ms. A bar moving to the other edge slides off and back in over 500 ms. Arrows and Tab move, Page Up and Page Down switch category, Enter chooses, Escape closes.

## Not in version 1

System tray, lock screen, wallpaper, launcher file search and calculator.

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
