# Source package validation

Prepared on December 6, 2026 for Overwatch 1 retail **1.74.0.0.104319**.

These checks ran against this exported source tree. Build outputs and test logs were kept outside the package. No original game client was started for this packaging task.

| Check | Result |
| --- | --- |
| Rust 1.85.0, `cargo test --locked --workspace` | 1,352 passed, 0 failed, 344 ignored |
| `cargo check --locked --workspace --all-targets --features inspector,lua-debug` | Passed |
| Release WPF build, .NET SDK 10.0.404 | Passed; zero warnings and errors |
| `python -B -m unittest discover -s scripts/tests` | 118 passed, 15 skipped, 133 total |
| Rust sources, synthetic fixtures, workspace manifests, license and credits | 915 files byte-identical to the working source tree |
| Local links and images in the main setup/readme documents | 33 targets checked |
| Source audit | Passed; common credential signatures and excluded artifact types checked |
| Audit rejection controls | Compiled-data extensions, unreviewed JSONL, credentials and capture paths rejected |
| Git staging readiness | All package files stageable; Git metadata and build outputs remain outside this folder |

The exporter also completed a separate source-package smoke run. Its portable document/launcher preparation was applied twice to confirm that repeated preparation does not duplicate the ignore rules or fail on the updated headings.

Ignored or skipped tests were not executed. Prepared runtime tests, fresh runtime extraction, in-game rendering, audio and complete hero-kit acceptance are separate checks; no new gameplay acceptance is claimed here.

Use [GETTING_STARTED.md](GETTING_STARTED.md) to build and generate a private runtime from your own compatible installation. Use [GITHUB_UPLOAD.md](GITHUB_UPLOAD.md) to publish the source. [SOURCE_MANIFEST.json](SOURCE_MANIFEST.json) records the SHA-256 and size of every package file except the manifest itself. It is an inventory, not a cryptographic signature from the upstream project.
