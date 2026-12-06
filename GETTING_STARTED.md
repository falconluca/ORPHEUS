# Build and run from a fresh checkout

This repository contains source code, synthetic test fixtures and documentation. Generate game-derived runtime files locally from your own compatible installation. A copied private runtime, saved profile, relay DLL or prebuilt local release is not required in the repository.

## Requirements

- Windows x64 for the original-client bridge and WPF launcher.
- Git and Python 3.12 or newer.
- Rust 1.85 or newer, x64 MSVC Build Tools and the Windows SDK.
- x64 .NET 8 SDK and .NET 6 runtime for the pinned extraction tools. Add the .NET 10 SDK for the optional WPF launcher.
- Your own Overwatch 1 retail **1.74.0.0.104319** installation for actual gameplay.
- Network access on the first setup to obtain the pinned open-source tools and language dependencies. The setup does not download the game.

Make `git`, `python`, `cargo` and `dotnet` available on `PATH` before running the setup commands.

Portable Rust library and synthetic tests can run without the game. Windows is required for local extraction and original-client launch.

## 1. Test and compile the native server

Open a developer terminal in the repository root:

```powershell
cargo test --locked --workspace
cargo check --locked --workspace --all-targets --features inspector,lua-debug
cargo build --locked --release --bin orpheus_server --features inspector,lua-mods
```

The native executable is generated at `target/release/orpheus_server.exe`. Rebuild after changing or pulling source code; do not assume an existing executable matches a new checkout.

## 2. Prepare private runtime data

Use the installation directory containing `.build.info` and `data/casc/data`:

```powershell
python scripts/runtime.py build "C:\Games\Overwatch"
python scripts/runtime.py check --complete
```

By default the pack is published under `%LOCALAPPDATA%/ORPHEUS/runtime-104319`. The builder obtains pinned public tools and extracts/generates the required local data, including map collision, hero graphs, schemas, codecs, catalogs and signing material. See [the runtime guide](data/README.md) for custom output/input directories and provenance.

Keep the game, runtime, extraction cache and saved accounts outside the checkout. They are not source files to upload.

## 3. Start a local session

```powershell
& '.\Play ORPHEUS.bat' -GameExe "C:\Games\Overwatch"
```

The existing setup script builds missing server/relay outputs, checks the runtime, and launches the original client. **Play All Heroes.bat** is an equivalent entry point; select the desired hero in the Practice Range.

For a server without launching the game:

```powershell
& '.\Start ORPHEUS Server.bat'
```

If a batch filename contains spaces, invoke it as `& '.\Start ORPHEUS Server.bat'` in PowerShell. Arguments such as `-RuntimeDir`, `-DataDir`, `-GameExe`, `-ServerOnly` and `-PreflightOnly` are forwarded to `scripts/setup_and_play.ps1`.

Check setup without launching the game:

```powershell
& '.\Play ORPHEUS.bat' -RuntimeDir "$env:LOCALAPPDATA\ORPHEUS\runtime-104319" -PreflightOnly
```

## 4. Optional clean WPF launcher

The WPF launcher uses the included Python source for its client bridge. Prepare that environment, compile the relay, then publish the launcher:

```powershell
python -m venv ORPHEUS-main/.venv
ORPHEUS-main/.venv/Scripts/python.exe -m pip install -e ORPHEUS-main
```

From an **x64 Native Tools Command Prompt for Visual Studio**, run:

```bat
relay\build.bat
```

Publish from PowerShell:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/publish_launcher.ps1
& '.\target\launcher-publish\ORPHEUS Launcher.exe'
```

In **Settings**, verify these paths:

| Field | Typical value |
| --- | --- |
| Overwatch executable | `C:\Games\Overwatch\_retail_\Overwatch.exe` |
| ORPHEUS server | `<repository>/target/release/orpheus_server.exe` |
| Runtime data | `%LOCALAPPDATA%/ORPHEUS/runtime-104319` |
| Relay library | `<repository>/relay/owwfd_relay.dll` |
| Python executable | `<repository>/ORPHEUS-main/.venv/Scripts/python.exe` |
| Server state | `%LOCALAPPDATA%/ORPHEUS/state` |

Use **Verify files**, then **Play**. Keep `LICENSE`, `CREDITS.md` and the generated `licenses/dotnet/` notices with a distributed launcher build. The Python tree is a reference and optional launch bridge; Rust remains authoritative for gameplay.

## Acceptance and troubleshooting

The README's release checks describe recorded development snapshots. Public synthetic test success does not establish complete hero-kit or original-client visual/audio acceptance. Prepared integration tests additionally require the matching local runtime. See [known limitations](README.md#known-limitations), [STATE](docs/STATE.md), and [the regression guide](docs/HERO_REGRESSION_TESTING.md).

If the hero selector stalls, verify the complete generated graph pack using `python scripts/runtime.py check --complete`; do not replace it with a partial catalog or an unrelated build. If settings point to another checkout, select the freshly built files in **Settings**.
