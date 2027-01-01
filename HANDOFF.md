# Handoff

Written 2027-01-01. Read AGENTS.md first, then SPEC.md.

## Current state

The restyle is in this commit: near-black surfaces with faint card borders, grouped
cards, Hanken Grotesk, MingCute icons, chip tabs, new motion timings and a new footer
for the Bluetooth pairing dialogs. The maintainer's reference is a set of screenshots,
so ask for them again before further visual work.

Nothing here was built, formatted or tested by the agent.

## To check on screen

- Tabs, hover and press: jitter was reported. Fixes went in from reading the code and
  have not been confirmed.
- Mixer tab switching, and adding or removing an app while the mixer is open.
- Slider dragging and list scrolling with the 200 and 300 ms timings.
- Light theme. The palette work was done on dark only.

## Not done

- bleh match: popup drop shadows, card shadows, button and focus glows, medium
  weight on the selected tab, bleh tab height and the light palette.

- Launcher restyle.
- Menu header and submenu arrows.
- Chip tabs split the width equally instead of fitting their text.
- The selected tab keeps the regular font weight.
- Notification pop-ups still slide vertically.
- Forget and Clear all keep stacked buttons, so a double click cannot land on the
  destructive one. A side-by-side footer would need a click delay first.
- The surface checklist in DESIGN_PASS.md is unticked.

## Decisions from the maintainer

- Floating panels, not panels joined to the bar.
- A visual identity comes from shape, layout and components, not only color.
- Buttons, tabs, toggles, menus, lists and icons should closely follow the reference.
