# UI design pass

Rules for Coral's interface. A surface passes only when every rule holds. There
is no "close enough". [SPEC.md](SPEC.md) holds the tokens: if a design needs a
value that is not there, change the design, or change SPEC.md first and say why.

## Verdicts

- **Blocker:** broken, misleading or unreadable. Fix before any new feature.
- **Must fix:** inconsistent with the rest of the shell.
- **Cut:** anything that can be removed without losing information or a function.

## Interaction

Breaking these is a blocker.

- If it does nothing right now, it has no hover, press or focus.
- If it does something, it has all six states, each visibly different.
- The pointer and the keyboard reach the same actions.
- Focus is always visible once the keyboard is in use, and never starts on a
  control where Enter would surprise.
- Destructive actions ask first. The entry and the button that commits are always
  `danger`. No action ends with an ellipsis.
- A panel never moves a control out from under the pointer.

## Size

- Icon-only buttons are square. No exceptions.
- Click targets are 24 px or more. Controls are 24, 32 or 40 px high.
- A highlight fits the thing it marks, not the layout cell around it.
- One icon size per role, as listed in SPEC.md.
- A panel is as big as its content needs. Empty space must separate or group
  something, or it goes.
- Dense does not mean cramped: if two groups read as one, add space.

## Spacing and alignment

- Only token gaps: 2, 4 and 8.
- Less space inside a group than between groups.
- One left edge for text per panel. One right edge for controls.
- Opposite sides of a panel have equal padding.
- Being 1 px off is a defect.

## Type

- One focal point per surface, at most.
- Large text only where it is the reason the surface exists, and then only one
  step larger than it needs to be to lead.
- No new text size without an entry in SPEC.md.
- Muted means secondary. Never mute something the person came to read.
- Changing numbers must not shift anything.
- Truncate with an ellipsis. Text never clips or overlaps.

## Color

- Surfaces and text are pure gray. Colors are EvenLab.
- Text is 4.5:1 or better, muted text included, in both themes.
- Focus rings, meaningful icons and state fills are 3:1 or better.
- The accent marks what is on or connected, focus and the one main action.
  Selection and navigation are gray, apart from the line on the selected tab.
  It is never decoration.
- State is never shown by color alone.
- All seven accents must pass, not only blue.

## Motion

- 60 ms for hover and press, 120 ms for states, 180 ms for popups, tab switches
  and live values. No other durations without a reason in SPEC.md.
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
3. Check dark and light, bar at the bottom and top, scale 1 and 2.
4. Check empty, loading, failed, full and very long names.
5. Write down each failure with its verdict, then fix blockers first.

## Surfaces

- [ ] Bar and tooltips
- [ ] Taskbar: previews, menu, overflow and drag
- [ ] Launcher and its menus
- [ ] Notification pop-ups and history
- [ ] Volume mixer and device lists
- [ ] Network popup and its pages
- [ ] Bluetooth popup and its pages
- [ ] Clock popup
