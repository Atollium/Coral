# UI design pass

Rules for Coral's interface. A surface passes only when every rule holds. There
is no "close enough". [SPEC.md](SPEC.md) holds the design language, the tokens
and how each surface behaves, and this file does not replace it: if a design
needs a value that is not there, change the design, or change SPEC.md first and
say why.

## Verdicts

- **Blocker:** broken, misleading or unreadable. Fix before any new feature.
- **Must fix:** inconsistent with SPEC.md or the rest of the shell.
- **Cut:** anything that can be removed without losing information or a function.

## Interaction

Breaking these is a blocker.

- If it does nothing right now, it has no hover, press or focus.
- If it does something, it has all six states, each visibly different. A
  disabled control has one dimmed style, a text field keeps one fill or none,
  and the selected segment of tabs has no hover.
- The pointer and the keyboard reach the same actions.
- Focus is always visible once the keyboard is in use, and never starts on a
  control where Enter would surprise. A text field shows its caret instead of a
  ring.
- Forget, Clear all, Close all, Restart, Shut down and Log out ask first. The
  entry and the button that commits are always `danger`. No action ends with an
  ellipsis.
- Cancel sits where the click that asked was, so a double click cannot destroy
  anything. The power menu ignores clicks on its confirmation for 400 ms.
- A panel never moves a control out from under the pointer. Networks and devices
  keep their order while the pointer is over them.

## Shape and layout

- Panels are flat and float apart from the bar with one 1 px edge. No cards
  inside them, shadows, glows or gradients.
- A hairline separates groups. Spacing separates rows.
- Radius is 6 for controls, rows and tooltips, and 10 for panels.
- A panel with a switch or a way back has it in a header over a dividing line.
- Headings carry no icons. List headings are small muted captions.
- Facts are a muted name at the left and the value at the right.
- Context menus are text only, in at most three groups. The power menu has an
  icon on every row. The current choice has a check mark.
- Buttons that sit apart from a list have an outline.
- A dialog that destroys nothing ends under a hairline: Cancel at the left, a
  filled button at the right.
- No keyboard shortcuts are written out.

## Size

- Icon-only buttons are square. No exceptions.
- Click targets are 24 px or more. Controls are 24, 32 or 40 px high, and list
  rows 44, or 32 in the clipboard.
- On the bar, apps are 40 and the launcher, status icons and clock are 32.
- A highlight fits the thing it marks, not the layout cell around it.
- One icon size per role, as listed in SPEC.md.
- A panel is as big as its content needs. Empty space must separate or group
  something, or it goes.
- Dense does not mean cramped: if two groups read as one, add space.

## Spacing and alignment

- Gaps are 2, 4 and 8, unless SPEC.md names another.
- Padding is 4 in menus and the launcher, 8 in panels, and 12 at the sides of
  on-screen pop-ups.
- Less space inside a group than between groups.
- One left edge for text per panel. One right edge for controls.
- Opposite sides of a panel have equal padding.
- Being 1 px off is a defect.

## Type

- One focal point per surface, at most.
- The sizes are 12, 14 and 22. Only titles, the calendar's time and a pairing
  code are heavier than regular.
- Large text only where it is the reason the surface exists.
- No new text size without an entry in SPEC.md.
- Muted means secondary. Never mute something the person came to read.
- Digits are tabular. Changing numbers must not shift anything.
- Truncate with an ellipsis. Text never clips or overlaps.

## Color

- Surfaces and text are pure gray. Colors are EvenLab tokens from SPEC.md.
- Text is 4.5:1 or better, muted text included, in both themes.
- Focus rings, meaningful icons, control outlines and state fills are 3:1 or
  better.
- The accent marks what is on or connected, focus, the caret, the focused app,
  a menu's check mark and the one main action or today. Selection and navigation
  are gray, apart from the line on the selected tab. It is never decoration.
- `danger` is only for the uses SPEC.md lists under Red.
- State is never shown by color alone.
- All seven accents must pass, not only blue.

## Motion

- 60 ms for hover and press, 120 ms for states, 180 ms for popups and tab
  switches, 250 ms for live values, and one spinner turn in 800 ms. No other
  durations without a reason in SPEC.md.
- Only the characters that change roll, up when the value rises and down when it
  falls.
- Nothing flickers, jumps or replays its entrance when content updates.
- Reduced motion turns all of it off.
- No frames are drawn while nothing changes.

## Consistency

- The same job uses the same component from `ui/`.
- Two things that look alike behave alike.
- A one-off style in a widget is a defect. Move it into `ui/` or drop it.

## How to run the pass

1. Take one surface at a time.
2. Check it with the pointer, then with the keyboard only.
3. Check dark and light (`--light`), bar at the bottom and top (`--top`), scale 1
   and 2, and motion on and off (`--reduced-motion`).
4. Check empty, loading, failed, full and very long names.
5. Write down each failure with its verdict, then fix blockers first.

## Surfaces

- [ ] Bar and tooltips, including the running timer and stopwatch
- [ ] Taskbar: previews, menu, overflow and drag
- [ ] Launcher, its menus and power options
- [ ] Clipboard history
- [ ] Notification pop-ups and history
- [ ] Volume mixer and device lists
- [ ] Network popup and its pages
- [ ] Bluetooth popup and its pages
- [ ] Battery popup
- [ ] Calendar, timer and stopwatch
- [ ] On-screen pop-ups
