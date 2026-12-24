# TV Launcher

Fullscreen game launcher for Windows, in Rust, driven by a gamepad. It opens by itself when the PC
is on the TV and never shows on the desk monitor. `tv-launcher` is a working name.

## Read first

1. `docs/superpowers/specs/2026-12-24-tv-launcher-design.md`: the approved design.
2. `docs/decisions.md`: what the user asked for, chose and rejected, and why.
3. `docs/research.md`: technical facts, with sources and what is still unverified.
4. `docs/mockups/prototype.html`: every screen, interactive. Open it in a browser.

## Status

Approved on 2026-12-24. There is no code yet and nothing has been tested on Windows. Next, in order:

1. Run the design's "Tests on the real PC" with small throwaway programs, one at a time. Several
   need the user: turning the TV off, changing the controller connection, opening games. Tell them
   exactly what to do.
2. Record the results in the design. If one changes behavior, ask the user.
3. Write the implementation plan in `docs/superpowers/plans/`, then the code.

## Working with the user

- **Chat:** reply in Portuguese, short and objective. Everything in the repository is in English;
  Portuguese is only a language of the launcher itself.
- **Ask** when there are several valid options; do not assume.
- **Scope:** do what was asked. List other ideas at the end; add nothing on your own. The product
  must stay simple, clean and limited to what they need.
- **Design changes:** show three visual options before refining one.
- **Tests:** run the tests for what changed, and the full suite once at the end.
- **Git:** Conventional Commits, subject up to 50 characters, body lines up to 72. Never push,
  merge or delete a branch unless asked. Commit with the personal GitHub noreply email.

## Code

- Lines up to 100 characters. Documentation comments on non-trivial public items.
- User-facing text goes through translation from the first screen: English by default, Portuguese
  as the other language.
- Never commit secrets or cover art files. The screenshots in `docs/images` are the exception.
