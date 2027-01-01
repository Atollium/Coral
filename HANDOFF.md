# Handoff

Written 2027-01-01. Read AGENTS.md first, then SPEC.md.

## Current state

The design was refactored: fewer color tokens, flat panels, no shadows or glows,
narrower panels, smaller status buttons and calendar, outlined and filled buttons,
and launcher empty states. SPEC.md describes it.

Nothing here was built, formatted or tested by the agent. Contrast was calculated
in a separate script.

## To check on screen

- Every surface in dark and light.
- Panel heights: long Bluetooth details and notification history.
- Long names in the launcher, notifications and device lists.
- Status buttons at the bar's edge, and the muted microphone and unread marks on them.

## Not done

- Forget and Clear all keep stacked buttons, so a double click cannot land on the
  destructive one.
- The surface checklist in DESIGN_PASS.md is unticked.

## Decisions from the maintainer

- Floating panels, not panels joined to the bar.
- A visual identity comes from shape, layout and components, not only color.
- No shadows or glows. Modern, clean and functional, without oversized padding.
