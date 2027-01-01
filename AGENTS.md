# Working on Coral with an AI agent

Read [SPEC.md](SPEC.md) for the decisions and [CONTRIBUTING.md](CONTRIBUTING.md)
for the layout. This file is about how the maintainer works.

## Machine

- NixOS with the Fish shell and a CachyOS kernel.
- The project is in `~/Projects/Applications/Coral`.
- Downloads land in `~/Downloads`.
- Tools come from Nix. `unzip` is not installed, so use `nix-shell -p unzip`.
  The project's `shell.nix` has Rust, labwc and foot.

## Rules

- **Work from the maintainer's current files.** GitHub can be behind the machine,
  and extracting a zip overwrites without asking. Before changing anything, ask
  whether there is unpushed work, and if so ask for a zip of the project.
- **Never run tests, type checks, builds, Clippy, formatting or headless
  sessions.** The maintainer runs them. This also overrides the command in
  CONTRIBUTING.md. Say what was not run or checked.
- Commit only as described below.

## Code

- **No comments, ever.** No `//`, `///`, `//!` or `/* */` in Rust, and no `#`
  comments in TOML or Nix. Make names and structure say it instead.

## Style

- Nest at most three levels. Return early on the unhappy case and drop the
  `else`. Extract loop bodies and large branches into named functions.
- No single-letter names or abbreviations. `x` and `y` for coordinates and the
  existing `theme` tokens stay.
- No type prefixes. Put units in a name when the type does not carry them.
- No magic numbers. Name them as constants, and name complex conditions.
- Let types carry meaning: `Option` and enums, not sentinel values.
- Abstract only when it pays for its coupling. A little repetition is better
  than a shared base or flag that joins things which may diverge.
- No `Base`, `Abstract`, `utils` or `helper` names.
- Bring older code into line as you work on it, in batches that can be built.

## Interface

- Keep it dense and consistent: little rounding and padding, sizes and spacing
  from `ui/theme.rs`. No shadows, glows or cards inside panels.
- The accent is one of `theme::Accent`, blue by default. Do not assume its hue.
- Every color is a token. Opacity is only for motion.
- Do not write keyboard shortcuts out in the interface.
- Build controls as reusable components in `ui/`.
- When feedback about a side or an element is unclear, ask before changing it.

## Delivering changes

1. Put the new and changed files in a `.zip`, with paths relative to the project
   root, so it extracts straight over the project.
2. **Attach the zip to the reply** so it can be downloaded. Creating it is not
   enough. Check that it was attached before giving commands.
3. Give each delivery a new file name, so the browser does not save it as
   `name (1).zip`.
4. A zip cannot delete or rename files. Put any `git rm` or `git mv` in the
   commands.
5. Give **one** Fish command block that does everything, never several.

## The command block

In this order: commit and push the previous delivery (only once the maintainer
has tried it and is happy), extract the new zip, then build and run. Chain the
lines with `and` so a failure stops the rest.

```fish
cd ~/Projects/Applications/Coral
and git add -A
and git commit -m "Describe the previous delivery"
and git push
and nix-shell -p unzip --run 'unzip -o ~/Downloads/coral-example.zip'
and nix-shell --run "cargo fmt && cargo build && labwc -s \"sh -c 'foot & foot --app-id=notes & cargo run'\""
```

Leave out the three `git` lines when there is nothing to commit.

The last line opens labwc in a window with two terminals and Coral. `foot`
warnings about a missing configuration are harmless.
