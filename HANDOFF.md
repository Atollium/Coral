# Handoff

Written 2027-01-01. Read AGENTS.md first, then SPEC.md.

## Current state

A second design pass: colors are EvenLab again, surfaces are pure gray, accent
and red are kept for where they matter, and several flows changed (see SPEC.md).

Nothing here was built, formatted or tested by the agent. Contrast was calculated
in a separate script.

## To check on screen

- Every surface in dark and light, and hover against selected on the bar.
- Wi-Fi: click a saved network, open its details with the arrow, and move through
  a scrolled list with the keyboard.
- Launcher: the empty Pinned tab, and Escape with and without a search.
- Fact rows with long values in network and Bluetooth details.
- The accent line on mixer and launcher tabs, and the larger chevrons.
- Tab switching in the mixer and the launcher.
- Network speeds in the tooltip and details: spinner, fade in and roll of changed characters only.
- Section headings moving with their rows when a panel changes height.
- Destructive actions red at rest, including the close button on window previews.
- Volume mixer tabs: the segments fade in place, and the old page fades out before the new one fades in.
- Bluetooth details: the Trusted switch under the state line.
- The password field when the keyboard moves to Connect.

## Not done

- Forget and Clear all keep stacked buttons, so a double click cannot land on the
  destructive one.
- Right-click on the network and Bluetooth icons still switches them off at once.
- The surface checklist in DESIGN_PASS.md is unticked.

## Decisions from the maintainer

- Floating panels, not panels joined to the bar.
- A visual identity comes from shape, layout and components, not only color.
- No shadows or glows. Modern, clean and functional, without oversized padding.
- Neutral gray surfaces, accent only where it matters, EvenLab colors.
