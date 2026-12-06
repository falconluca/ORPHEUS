# Launcher server replacement regression

Headless Windows / .NET 10 harness. Links the production LaunchSession,
LauncherSettings, and LocalPorts sources, without WPF, Python, the game client,
or CASC access.

Run from the repository root using the workspace's .NET 10 SDK.

~~~powershell
& "$env:LOCALAPPDATA/ORPHEUS/launcher-toolchain/dotnet-10-x64/dotnet.exe" run --project scripts/tools/launcher_regression/LauncherRegression.csproj --configuration Release -- "target/herois-104319-962b8b2a6f/release/orpheus_server.exe" "target/herois-104319-962b8b2a6f/runtime" "target/launcher-regression"
~~~

The executable is copied to two distinct paths inside a unique workspace run
directory. The harness starts A, verifies that changing only the server executable
path replaces A with B, then verifies state and legacy AmbientChat preference
reconciliation. AmbientChat is preserved in profile data; the native CLI has no
ambient-chat option and is started with its own existing chat behavior. The
harness also verifies external profile replacement and malformed JSON rejection
using a separate settings file inside its workspace directory. It
rejects invalid replacements before stopping the old server, preserves an owned
server while a headless native-process surrogate is detected as the game, and
checks that Play reports the pending update before client verification. No actual
game is started.

Logs must identify each server's PID, actual executable path, SHA-256 and runtime,
and include native stdout. The harness also starts an external native-server
surrogate and verifies that a session that does not own it cannot replace or stop
it, including when an expected executable has a different PID.

TCP 1119, 21119 and 3724 must be free. An existing server causes failure before a
new server starts. Only harness-created processes receive an empty stdin line to
stop, including in finally; there is no process-name termination. Runtime input
is read-only. State, copied binaries, logs and result.json stay in the unique
workspace run directory for review. Nothing is written to the user's launcher
profile. A successful harness run is headless evidence, not original-client
acceptance.
