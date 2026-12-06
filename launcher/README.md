# ORPHEUS Launcher

The Windows x64 launcher is written in C# and WPF. **Play** verifies the configured files, starts the local Rust server when needed, and runs the existing client bridge for retail build `1.74.0.0.104319`. **Start server** starts the server without opening the game.

The interface uses a plain background and text hierarchy. Tracer artwork and the Overwatch icon are no longer embedded or loaded. The game installation is not modified by this visual cleanup.

## Source distribution

Build `ORPHEUS Launcher.exe` using the publication command below. Machine-bound shortcuts and saved profiles are not distributed. On first use, open **Settings** and select the compatible game, compiled server, prepared runtime, relay, Python environment and state directory.

Defaults point to `target/release/orpheus_server.exe`, `%LOCALAPPDATA%/ORPHEUS/runtime-104319`, and `%LOCALAPPDATA%/ORPHEUS/state`. The optional bridge environment is `ORPHEUS-main/.venv/Scripts/python.exe`. See [the fresh-checkout guide](../GETTING_STARTED.md) for setup.

## Settings and server identity

**Settings** edits the game executable, native server, runtime, relay DLL, Python executable, and server-state directory. **Verify files** checks the client's SHA-256, imports the existing launch bridge, and verifies the server runtime. **Logs** opens the selected profile's log directory.

The Home view and actions reload saved settings. A server/runtime/state change is checked before an owned server is stopped. Active games block replacement, and a launcher session never stops a server it does not own. The legacy ambient-chat preference is retained without passing an unsupported native command-line argument.

Managed server logs record actual PID, executable, SHA-256, runtime, and stdout. The executable path is queried from the process handle, avoiding an early module-list lookup that could permanently log an unavailable path/hash during fast startup. The requested executable remains a separate diagnostic field.

Default settings live under `%LOCALAPPDATA%/ORPHEUS/launcher/`. Named profiles use `profiles/<profile>/settings.json` and their own log directories. Existing state paths remain separate from launcher presentation.

## Build and packaging

Use the **.NET 10 SDK** from the repository root:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/publish_launcher.ps1
```

For an explicitly selected SDK or output directory:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/publish_launcher.ps1 `
    -Dotnet 'C:\path\to\dotnet.exe' -OutputDirectory target/launcher-publish
```

The publish output includes:

```text
ORPHEUS Launcher.exe
LICENSE
CREDITS.md
licenses/
  dotnet/
    LICENSE.txt
    ThirdPartyNotices.txt
```

Keep the project copyright/license text and accompanying dependency notices with distributed builds. The upstream project [LICENSE](../LICENSE) and [credits](../CREDITS.md) are preserved. The optional locally installed Big Noodle font is not embedded; its own license applies if separately redistributed.

## Verification

Run a preflight without opening the game:

```powershell
& '.\target\launcher-publish\ORPHEUS Launcher.exe' --check '.\target\launcher-preflight.txt'
```

A profile can be checked with `--profile '<profile>' --check '<report>'`. The process exits with zero only when the configured files pass verification.

The [existing headless regression harness](../scripts/tools/launcher_regression/README.md) exercises settings reload, replacement, invalid inputs, active-game guards, process ownership and actual log identity using isolated native-server copies. The visual refresh was also rendered offscreen at normal and minimum window sizes. Neither check establishes original-client gameplay acceptance.
