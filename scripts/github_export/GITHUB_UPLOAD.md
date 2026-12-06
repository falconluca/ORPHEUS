# Upload this source folder to GitHub

Use the **contents of this folder** as the repository root. `Cargo.toml`, `README.md`, `LICENSE`, `rust/`, `scripts/` and `.github/` belong at the top level.

This is a source export, not a copy of the original Git history. The original license and contributor credits are preserved. Do not add local clients, generated runtimes, profiles, signing material, captures, caches or compiled outputs.

## Create your repository

Create an empty repository on GitHub, then run the following from this folder. Replace the example remote with your own repository URL:

```powershell
git init -b rust
git add .
git status --short
git commit
git remote add origin https://github.com/YOUR-ACCOUNT/YOUR-REPOSITORY.git
git push -u origin rust
```

Review `git status` before committing. No upload or remote configuration is performed by the source exporter. If contributing to the upstream project, use a topic branch and a pull request targeting `rust`, following [AGENTS.md](AGENTS.md) and [CONTRIBUTING.md](CONTRIBUTING.md).

## Check the folder again

The exporter can audit a prepared source folder without running the game:

```powershell
python -B scripts/export_github_source.py --audit .
cargo test --locked --workspace
```

The audit checks excluded artifact types, common credential signatures, Python syntax and JSON structure. It complements review; it is not a guarantee that arbitrary future files are safe to publish.

Keep [LICENSE](LICENSE) and [CREDITS.md](CREDITS.md). Read [GETTING_STARTED.md](GETTING_STARTED.md) for the fresh-checkout build and local runtime-generation steps.
