# PS2Online

Private online servers for PS2 games (Rust): a program that runs alone, and that Code Designer Studio and Ps2Emulator
use. See README.md for the layout.

## Rules for AI assistants

- **Commit identity:** the git author and committer of every commit are `TylerDev888 <212452325+TylerDev888@users.noreply.github.com>`.
  Claude/AI must not appear anywhere in the repository's history: not as author or committer, not in `Co-Authored-By`
  trailers, commit messages or PR descriptions. Set `git config user.name TylerDev888`, `git config user.email
  212452325+TylerDev888@users.noreply.github.com` and `git config commit.gpgsign false` before committing, and check with
  `git log -1 --format='%an <%ae> / %cn <%ce>'`.
- Before a commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo test --workspace`. Every commit builds and passes on its own.
- **Studio depends on what the program promises:** its options, the port file, stopping when standard input closes, the
  settings' names and `proto/ps2debug.proto` (fields are only ever added). Change one and Studio changes with it.
- **PS2Online runs alone and inside Studio.** What the servers' page needs of its window goes through
  `crates/app/src/platform/host.rs`; in Studio it is a tab, never a window of its own. A setting is added in
  `crates/app/extension.json`, which Studio has a copy of.
- In `crates/app`: `workbench/` and `platform/` own no feature (those are in `contrib/`), and it looks like VS Code.
- The control channel and the debug API stay on loopback.
- Never commit game files, console dumps or players' accounts.
