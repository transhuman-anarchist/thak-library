# Contributing to Thak Library

Thanks for wanting to help. Bug reports, fixes and ideas are all welcome.

## Reporting a problem

Open an issue with:

- Windows version, REAPER version and language (English or Italian);
- what you did, what you expected, what happened;
- the exact text of any error (the app shows bridge errors in a red banner; REAPER's ReaScript
  console may show more).

Please don't attach projects or files containing material you can't share.

## Making a change

1. Fork, then create a branch from `main`.
2. Set up the build machine once (`tools\prepara.ps1`, see the README).
3. Keep the change focused on one thing.
4. Before opening a pull request, run:

   ```
   npm run typecheck
   npm test
   cd src-tauri && cargo test
   ```

5. Describe what changed and how you tried it in REAPER.

## Rules the code follows

- **No REAPER extensions** in the bridge. `node tools/check-no-extensions.mjs` checks it.
- **Read-only on REAPER's configuration**: never write `reaper.ini`, `reaper-*plugins*.ini` or
  the user's `.RPP` projects.
- **Every action in REAPER can be undone with Ctrl+Z**: one undo block with a readable name.
- **Offline**: no network calls outside the local network features the user turns on.
- **Bridge answers use GUIDs**, never track or FX indices.
- The interface and code comments are in Italian; keep new UI text in Italian.

## Design

Dark "blood and iron" palette, 45° cut corners instead of rounded ones, gothic titles never in
upper case, raised buttons with two flat bands. The tokens are at the top of `src/styles/app.css`
and in `skin/palette.json`.

## Licence

By contributing you agree that your contribution is released under the MIT licence of the project.
