# PS2Online

Private online servers for PlayStation 2 games, in one program: DNS, the DNAS gateway, the patch server and the Medius
servers (MUIS, MAS, MLS, NAT, DME). SOCOM: U.S. Navy SEALs, SOCOM II and SOCOM: Combined Assault play online on them, from
real consoles on the network and from emulators.

No game files or console dumps are in this repository.

## Using it

```powershell
ps2-online.exe [--settings <file.json>] [--bind <ip>] [--server-ip <ip>] [--control-port <port>] [--port-file <path>]
```

It runs until Ctrl+C, or until its standard input closes (the program that started it ended). `--help` explains each
option. Accounts and rankings are kept in `%LOCALAPPDATA%`, unless the settings name another `dataDirectory`.

- A **real PS2**: set the network's DNS server to this PC's address. Windows Firewall has to let `ps2-online.exe` in.
- **Ps2Emulator**: `ps2 ... --network --online-server 127.0.0.1`.
- **Code Designer Studio** starts it by itself, and shows its state, its log and its packets.

## The code

- `crates/online`: the servers, their settings, accounts and log. Tests play a client against them on free ports.
- `crates/online-server`: the program, `ps2-online`: its command line, and the control channel (`proto/ps2debug.proto`,
  gRPC on the loopback interface) with the servers' state, their log and a capture of their own traffic.

```powershell
cargo build --release
cargo fmt --all --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace
```

GitHub runs the checks on every pull request. The servers' history before this repository is Ps2Emulator's, whose
`crates/online` and `crates/online-server` they were.
