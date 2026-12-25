# TV Launcher

Fullscreen game launcher for Windows, in Rust, driven by a gamepad. A tap on the Xbox button opens
it, and it opens by itself on the displays the user chose. `tv-launcher` is a working name.

## Read first

1. `docs/superpowers/specs/2026-12-24-tv-launcher-design.md`: the approved design.
2. `docs/decisions.md`: what the user asked for, chose and rejected, and why.
3. `docs/research.md`: technical facts, with sources and what is still unverified.
4. `docs/windows-checks.md`: what to test on the Windows PC before coding, with fallbacks.
5. `docs/mockups/prototype.html`: every screen, interactive. Open it in a browser.

## Status

Approved on 2026-12-24, revised on 2026-12-25. There is no code yet and nothing has been tested on
Windows. Next, in order:

1. Run `docs/windows-checks.md` with the user, one check at a time, and fill in its results table.
   Several need them: turning the TV off, changing the controller connection, opening games. Tell
   them exactly what to do.
2. Update the design with what the results change. If one changes behavior, ask the user.
3. Write the implementation plan in `docs/superpowers/plans/`, then the code.

## Working with the user

- **Chat:** reply in Portuguese, short and objective. Everything in the repository is in English;
  Portuguese and Spanish are only languages of the launcher itself.
- **Ask** when there are several valid options; do not assume.
- **Scope:** do what was asked. List other ideas at the end; add nothing on your own. The product
  must stay simple, clean and limited to what they need.
- **Design changes:** show three visual options before refining one.
- **Tests:** run the tests for what changed, and the full suite once at the end.
- **Git:** Conventional Commits, subject up to 50 characters, body lines up to 72. Never push,
  merge or delete a branch unless asked. Commit with the personal GitHub noreply email.

## Code

- Lines up to 100 characters. Documentation comments on non-trivial public items.
- User-facing text goes through translation from the first screen: English, Portuguese and
  Spanish, following the system language by default.
- Never commit secrets or cover art files. The screenshots in `docs/images` are the exception.
