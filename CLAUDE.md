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
- The control channel and the debug API stay on loopback.
- Never commit game files, console dumps or players' accounts.
