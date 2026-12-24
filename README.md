# PS2Online

Private online servers for PlayStation 2 games, in one program: DNS, the DNAS gateway, the patch server and the Medius
servers (MUIS, MAS, MLS, NAT, DME). SOCOM: U.S. Navy SEALs, SOCOM II and SOCOM: Combined Assault play online on them, from
real consoles on the network and from emulators.

No game files or console dumps are in this repository.

## Using it

`PS2Online.exe` is the servers in a window: start and stop them, see how each is doing and who is online, their log, and
their settings. The first time it starts it copies the servers' settings from Code Designer Studio, when that has some.
It keeps its own in `%APPDATA%\PS2Online\settings.json`. `ps2-online.exe` has to be beside it, or named in its settings.

`ps2-online.exe` is the servers alone, with no window:

```powershell
ps2-online.exe [--settings <file.json>] [--bind <ip>] [--server-ip <ip>] [--control-port <port>] [--port-file <path>]
```

It runs until Ctrl+C, or until its standard input closes (the program that started it ended). `--help` explains each
option. Accounts and rankings are kept in `%LOCALAPPDATA%`, unless the settings name another `dataDirectory`.

- A **real PS2**: set the network's DNS server to this PC's address. Windows Firewall has to let `ps2-online.exe` in.
- **Ps2Emulator**: `ps2 ... --network --online-server 127.0.0.1`.
- **Code Designer Studio** has the same page in a tab, starts the servers by itself, and shows their packets.

One copy of the servers runs on a PC at a time: a second one finds the ports taken and says so.

## The code

- `crates/online`: the servers, their settings, accounts and log. Tests play a client against them on free ports.
- `crates/online-server`: the program, `ps2-online`: its command line, and the control channel (`proto/ps2debug.proto`,
  gRPC on the loopback interface) with the servers' state, their log and a capture of their own traffic.
- `crates/app`: `PS2Online`, the window (GPUI), and the library Code Designer Studio builds in. `contrib/online` starts
  the program above and draws its page; the rest is the window around it, as MapEditor has it. `extension.json` is what
  Studio reads as the extension's pack, and the list of the servers' settings.

```powershell
cargo build --release
cargo fmt --all --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace
```

GitHub runs the checks on every pull request. The servers' history before this repository is Ps2Emulator's, whose
`crates/online` and `crates/online-server` they were.
