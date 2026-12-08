# This fork

`DivXor/herdr-app` is a private fork of
[herdrdev/herdr-app](https://github.com/herdrdev/herdr-app) (`upstream`) for
internal distribution where nothing may leave the machine. The fork's one
rule, kept true across every upstream pull:

**The app itself never contacts a server** — no telemetry, no feedback
uploads, no update checks, no downloads, no self-updates. The only network
the app touches is what a person explicitly runs (the core installer /
`hc update`) and what installed mods — trusted, user-installed code — ask
for.

Upstream's license is Apache-2.0; the Herdr name belongs to its maintainers.
Keep builds internal; do not publish them under the Herdr name.

## What the fork strips

All of this is removed and must stay removed:

- `src/telemetry.rs`, `src/feedback.rs`, `defaults/frame/feedback/`, and
  `defaults/frame/settings/shield.svg`; the privacy section of settings, the
  macOS menu item, and the `app.feedback` / `app.check_updates` commands.
- The telemetry/feedback mod API: `telemetry()` and `feedback*` gone from
  `defaults/herdr.d.ts` and its copies `api/herdr.d.ts` / `api/released/`.
- App self-updates: the `app.update` command; in `src/update.rs` every
  release-server contact, update download, staged `.new` install, and
  auto-apply on start or quit. What remains there is core state for the
  settings screen, the user-invoked `hc update` (`app.update_core`), and the
  app-restart helper. The mod API keeps `updates()` shape with
  `app.ready` always null and `checks`/`checking` always false.
- Update-notes media downloads (`src/update_notes.rs` reads only the
  bundled `CHANGELOG.md`; it never fetches).

## What stays (do not strip by accident)

- The user-invoked core installer/updater in `src/core_bin.rs`,
  `src/setup.rs`, `src/wsl.rs`: `releases.herdr.dev/core/...`, redirectable
  with `HERDR_RELEASES_URL`. It runs only when a person starts it.
- herdr-shell's mod capabilities (fetch, websockets, images over HTTP) and
  URL handling in `src/links.rs`: mod code is trusted and only acts for an
  installed mod; links open what the person clicks.
- Prose that says the above are absent (`defaults/AGENTS.md`,
  `src/SKILL.md`, `README.md`, `docs/`), the unrelated word use in
  `defaults/mods/sheet-side/agents.js`, and release-notes tooling in
  `scripts/`.

## Pulling upstream updates

Remotes: `origin` is this fork, `upstream` is herdrdev/herdr-app. The strip
lives in commits on top of upstream's line; a pull is a merge that keeps it:

```
git fetch upstream
git merge upstream/master        # on master, when the user asks for the pull
```

Resolving, keep the fork's rule:

- If upstream modified a file the fork deleted (`src/telemetry.rs`,
  `src/feedback.rs`, `defaults/frame/feedback/`, the update machinery in
  `src/update.rs`), keep the deletion — read upstream's new code and strip
  its pieces from the surviving callers too. Upstream grows update
  machinery over time (it added automatic / notify-only / off update modes
  after this fork's strip); a setting that says "off" is not enough — the
  fork carries no update code at all.
- Strip new upstream telemetry the same way: the module, its settings UI,
  commands, mod API (`defaults/herdr.d.ts`, copied to `api/herdr.d.ts` and
  `api/released/herdr.d.ts`), and doc mentions, in the same merge.
- After resolving, keep the three `herdr.d.ts` copies identical.

A clean merge is not proof — upstream can add a phone-home in a file this
fork never touched. After every pull, verify the strip:

```
rg -n -i 'telemetry|feedback' src defaults api docs
rg -n 'releases\.herdr\.dev|curl |https?://' src --glob '!vendor'
git diff upstream/master --stat
```

Expected after a correct pull:

- `telemetry`/`feedback` hits: only prose saying they are absent (docs
  above), `defaults/mods/sheet-side/agents.js`, and this file.
- URL/curl hits: only `src/setup.rs`, `src/core_bin.rs`, `src/wsl.rs` (the
  user-invoked core installer), the notes-media URLs parsed in
  `src/update_notes.rs` (they map to already-local cache files; nothing is
  fetched), and test fixtures (`src/links.rs`, `src/mods.rs`, `src/vt.rs`).
- The diff against upstream/master: only the stripped areas and docs.

Then build and run the tests (see the main `AGENTS.md`) and push `master`
to `origin`. If upstream renamed or moved a stripped area, update this
file in the same pull.