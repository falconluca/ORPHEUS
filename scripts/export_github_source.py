"""Create a source-only GitHub export without local runtime or account data."""
from __future__ import annotations

import argparse
import ast
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import uuid

ROOT = Path(__file__).resolve().parents[1]
ROOT_FILES = (
    ".editorconfig", ".gitattributes", ".gitignore", "AGENTS.md", "Cargo.toml",
    "Cargo.lock", "CHANGELOG.md", "CONTRIBUTING.md", "CREDITS.md", "LICENSE",
    "README.md", "README.zh-CN.md", "README-LOCAL-CHANGES.md",
)
SOURCE_DIRS = (".cargo", ".github", "docs", "fixtures", "launcher", "relay", "rust", "scripts")
REFERENCE_DIRS = ("src", "tools", "scripts", "relay")
SKIP_DIRS = {".git", ".venv", "venv", "__pycache__", ".pytest_cache", ".ruff_cache", "obj", "target", "logs", "log", "backups"}
TEXT_SUFFIXES = {".rs", ".toml", ".py", ".pyi", ".cs", ".csproj", ".cpp", ".h", ".hpp",
    ".xaml", ".json", ".jsonl", ".lua", ".css", ".js", ".mjs", ".html", ".md", ".txt",
    ".proto", ".ps1", ".sh", ".cmd", ".bat", ".xml", ".yml", ".yaml", ".props", ".targets", ".svg"}
DENIED_SUFFIXES = {".exe", ".dll", ".obj", ".lib", ".exp", ".pdb", ".pfx", ".p12", ".pem",
    ".key", ".pcap", ".pcapng", ".owinput", ".dmp", ".mdmp", ".dump", ".col", ".gz", ".lnk",
    ".zip", ".7z", ".rar", ".pyc", ".pyo", ".i64", ".idb", ".id0", ".id1", ".bin", ".pb"}
PUBLIC_JSONL = {"rust/crates/golden-trace/tests/fixtures/reference.jsonl"}
SECRET_PATTERNS = {
    "private-key-block": re.compile(r"-----BEGIN(?: [A-Z]+)* PRIVATE KEY-----\s+[A-Za-z0-9+/=\r\n]{80,}"),
    "github-token": re.compile(r"\b(?:gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{40,})\b"),
    "api-secret": re.compile(r"\bsk-(?:proj-|svcacct-)?[A-Za-z0-9_-]{40,}\b"),
    "aws-access-id": re.compile(r"\bAKIA[A-Z0-9]{16}\b"),
}
USER_PATH = re.compile(r"([A-Za-z]:[\\/]+Users[\\/]+)([^\\/\r\n\"<>]+)", re.I)
EXAMPLE_USERS = {"user", "username", "youruser", "yourusername", "youruserhere", "public", "example"}


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def write_manifest(folder: Path) -> None:
    records = [{"path": path.relative_to(folder).as_posix(), "bytes": path.stat().st_size,
        "sha256": digest(path)} for path in sorted(folder.rglob("*"))
        if path.is_file() and path.name != "SOURCE_MANIFEST.json"]
    write(folder / "SOURCE_MANIFEST.json", json.dumps({"schema_version": 1,
        "algorithm": "sha256", "scope": "all package files except SOURCE_MANIFEST.json",
        "files": records}, indent=2) + "\n")


def write(path: Path, data: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + ".tmp")
    with temporary.open("w", encoding="utf-8", newline="\n") as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())
    os.replace(temporary, path)


def source_files() -> list[Path]:
    result = [ROOT / name for name in ROOT_FILES if (ROOT / name).is_file()]
    result.append(ROOT / "data/README.md")
    folders = [ROOT / name for name in SOURCE_DIRS]
    folders += [ROOT / "ORPHEUS-main" / name for name in REFERENCE_DIRS]
    for folder in folders:
        if not folder.is_dir():
            continue
        for path in folder.rglob("*"):
            parts = path.relative_to(ROOT).parts
            if any(part in SKIP_DIRS or part.endswith(".egg-info") for part in parts):
                continue
            if "bin" in parts and path.suffix != ".rs":
                continue
            if path.is_symlink():
                raise RuntimeError(f"Source symlink needs explicit review: {path.relative_to(ROOT)}")
            if not path.is_file() or path.suffix.lower() in DENIED_SUFFIXES:
                continue
            is_source = path.suffix.lower() in TEXT_SUFFIXES or path.name in {"LICENSE", ".editorconfig", ".gitattributes", ".gitignore"}
            is_art = path.parent == ROOT / "docs/assets" and path.name in {"scene-inspector.png", "scene-inspector.gif"}
            if is_source or is_art:
                result.append(path)
    for name in ("LICENSE", "CREDITS.md", "pyproject.toml"):
        path = ROOT / "ORPHEUS-main" / name
        if path.is_file():
            result.append(path)
    return sorted(set(result))


def redact_document_paths(text: str) -> str:
    def replace(match):
        user = re.sub(r"\s+", "", match[2]).casefold()
        return match[0] if user in EXAMPLE_USERS else match[1] + "<USER>"
    return USER_PATH.sub(replace, text)


def portable_files(folder: Path) -> None:
    ignore = folder / ".gitignore"
    ignore_text = ignore.read_text(encoding="utf-8-sig")
    if "# Source-export safeguards" not in ignore_text:
        write(ignore, ignore_text + """
# Source-export safeguards
**/obj/
/launcher/bin/
/scripts/tools/**/bin/
**/*.egg-info/
.pytest_cache/
.ruff_cache/
*.lnk
*.owinput
*.col
*.rays.col
/map-scripts/
/asset-dumps/
/orpheus-runtime-*/
/orpheus-rust-runtime-*/
/data/*
!/data/README.md
/ORPHEUS-main/data/
/ORPHEUS-main/target/
""")
    for name, extra in {
        "Play ORPHEUS.bat": "",
        "Play All Heroes.bat": "",
        "Start ORPHEUS Server.bat": "-ServerOnly ",
        "Start ORPHEUS Server with Bots.bat": "-ServerOnly ",
    }.items():
        write(folder / name, '@echo off\nsetlocal\ncall "%~dp0scripts\\PLAY_ORPHEUS.cmd" ' + extra + '%*\nexit /b %ERRORLEVEL%\n')

    settings = folder / "launcher/LauncherSettings.cs"
    text = settings.read_text(encoding="utf-8-sig")
    replacements = {
        'Path.Combine(documents, "OW CLIENTS", "overwatch 1 last patch", "_retail_", "Overwatch.exe")':
            'Path.Combine(documents, "Overwatch", "_retail_", "Overwatch.exe")',
        'Path.Combine(root, "target", "hero-ai", "release", "orpheus_server.exe")':
            'Path.Combine(root, "target", "release", "orpheus_server.exe")',
        'Path.Combine(LocalRoot, "runtime-104319-hero-ai-ready")': 'Path.Combine(LocalRoot, "runtime-104319")',
        'Path.Combine(LocalRoot, "rust-local-state")': 'Path.Combine(LocalRoot, "state")',
    }
    for before, after in replacements.items():
        text = text.replace(before, after)
    write(settings, text)

    readme = folder / "README.md"
    text = readme.read_text(encoding="utf-8-sig")
    start = text.index("## Start playing")
    end = text.index("## What's new\n", start)
    text = text[:start] + """## Start playing

This is a **source distribution**. For a fresh checkout, compile the executables and prepare the private runtime locally; neither the original game nor a generated runtime is bundled.

Install Git, Python 3.12+, Rust 1.85+ with the x64 MSVC Build Tools/Windows SDK, and the x64 .NET 8 SDK plus .NET 6 runtime for extraction. Add the .NET 10 SDK for the optional WPF launcher. Use your own compatible Overwatch 1 `1.74.0.0.104319` installation.

```powershell
cargo test --locked --workspace
cargo build --locked --release --bin orpheus_server --features inspector,lua-mods
python scripts/runtime.py build "C:\\Games\\Overwatch"
python scripts/runtime.py check --complete
& '.\\Play ORPHEUS.bat' -GameExe "C:\\Games\\Overwatch"
```

The first runtime build obtains pinned open-source extraction tools and generates the required catalogs, collision, graph data and signing material locally. Keep the game, generated pack, caches and account state out of Git. It does not download the game.

**Play All Heroes.bat** uses the same native setup. **Start ORPHEUS Server.bat** and **Start ORPHEUS Server with Bots.bat** use server-only mode; bots depend on the selected game mode. Supply `-RuntimeDir` for a custom prepared pack. Machine-bound `.lnk` shortcuts and local release directories are intentionally not included.

The optional clean WPF launcher can be built with `scripts/publish_launcher.ps1`. Its Python client bridge is provided as source under `ORPHEUS-main/`; set up that environment and the relay as described in [GETTING_STARTED.md](GETTING_STARTED.md), then choose installation paths in **Settings**.

See [GETTING_STARTED.md](GETTING_STARTED.md) for complete setup and [GITHUB_UPLOAD.md](GITHUB_UPLOAD.md) for publication instructions. The recorded release hashes and historical results below are development evidence, not prebuilt artifacts supplied by this export.

""" + text[end:]
    text = text.replace("and the local session report at `target/relatorio-herois-104319.md`", "and the public behavior contracts")
    text = text.replace(
        "These are the recorded gameplay-build results, not a new gameplay release for the launcher cleanup. The latest package includes `BUILD.json` and source/documentation snapshots.",
        "These hashes describe the recorded gameplay build. This source export supplies `SOURCE_PACKAGE.json` and a per-file SHA-256 inventory in `SOURCE_MANIFEST.json`; executables must be compiled locally.")
    write(readme, text)

    guide = folder / "launcher/README.md"
    text = guide.read_text(encoding="utf-8-sig")
    start = text.index("## Entry points\n") if "## Entry points\n" in text else text.index("## Source distribution\n")
    end = text.index("## Settings and server identity\n", start)
    text = text[:start] + """## Source distribution

Build `ORPHEUS Launcher.exe` using the publication command below. Machine-bound shortcuts and saved profiles are not distributed. On first use, open **Settings** and select the compatible game, compiled server, prepared runtime, relay, Python environment and state directory.

Defaults point to `target/release/orpheus_server.exe`, `%LOCALAPPDATA%/ORPHEUS/runtime-104319`, and `%LOCALAPPDATA%/ORPHEUS/state`. The optional bridge environment is `ORPHEUS-main/.venv/Scripts/python.exe`. See [the fresh-checkout guide](../GETTING_STARTED.md) for setup.

""" + text[end:]
    write(guide, text)
    write(folder / "ORPHEUS-main/README.md", """# Python reference and optional client bridge

This directory retains the MIT-licensed Python source used by the optional WPF client bridge and independent native readers. Rust remains authoritative for gameplay. No virtual environment, client, runtime, account data or captured traffic is included.

```powershell
python -m venv ORPHEUS-main/.venv
ORPHEUS-main/.venv/Scripts/python.exe -m pip install -e ORPHEUS-main
```

Original notices are preserved in [LICENSE](LICENSE); contributor and research credits are listed in [the project credits](../CREDITS.md). Runtime extraction also fetches its separately pinned public tools as documented in [the runtime guide](../data/README.md).
""")
    graph_data = folder / "docs/assets/verification-history.json"
    value = json.loads(graph_data.read_text(encoding="utf-8"))
    value["source"] = "docs/STATE.md"
    write(graph_data, json.dumps(value, indent=2) + "\n")


def audit(folder: Path) -> dict:
    findings = []
    files = sorted(path for path in folder.rglob("*")
        if ".git" not in path.relative_to(folder).parts and path.is_file())
    for path in files:
        rel = path.relative_to(folder).as_posix()
        if path.is_symlink():
            findings.append((rel, "unreviewed-symlink"))
            continue
        if path.suffix.lower() in DENIED_SUFFIXES or path.name in {"credentials.json", "secrets.json", "profile.json"}:
            findings.append((rel, "excluded-file-type"))
        if path.suffix.lower() == ".jsonl" and rel not in PUBLIC_JSONL:
            findings.append((rel, "unreviewed-jsonl"))
        if path.name.startswith(".env") and path.name != ".env.example":
            findings.append((rel, "environment-file"))
        if any(part in {"map-scripts", "asset-dumps", "captures", "profiles", "secrets"} for part in path.relative_to(folder).parts):
            findings.append((rel, "excluded-directory"))
        if rel.startswith("data/") and rel != "data/README.md":
            findings.append((rel, "private-runtime-data"))
        if path.suffix.lower() not in TEXT_SUFFIXES and path.name not in ROOT_FILES:
            continue
        text = path.read_text(encoding="utf-8-sig")
        for label, pattern in SECRET_PATTERNS.items():
            if pattern.search(text):
                findings.append((rel, label))
        if path.suffix == ".py":
            ast.parse(text, filename=rel)
        if path.suffix in {".json", ".jsonl"}:
            if path.suffix == ".json":
                json.loads(text)
            else:
                for line in text.splitlines():
                    if line.strip():
                        json.loads(line)
    if findings:
        raise RuntimeError("Export audit failed: " + repr(findings))
    return {"file_count": len(files), "bytes": sum(path.stat().st_size for path in files),
        "secret_signature_findings": 0, "excluded_artifact_findings": 0}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "target/ORPHEUS-GitHub")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    if args.audit:
        print(json.dumps(audit(args.audit.resolve()), indent=2))
        return
    destination = args.output.resolve()
    if not destination.is_relative_to(ROOT / "target") or destination == ROOT / "target":
        raise RuntimeError("Create the export in a new directory under target/.")
    if destination.exists():
        raise FileExistsError("Refusing to overwrite an existing export: " + str(destination))
    selected = source_files()
    before = {str(path.relative_to(ROOT)): digest(path) for path in selected}
    # Keep a failed staging tree for diagnosis instead of recursively removing paths.
    # Inherit workspace permissions: mkdtemp's private Windows ACL prevents the
    # workspace owner from reading a package generated by a sandbox account.
    (ROOT / "target").mkdir(parents=True, exist_ok=True)
    stage = ROOT / "target" / (".github-source-" + uuid.uuid4().hex)
    stage.mkdir()
    for path in selected:
        out = stage / path.relative_to(ROOT)
        out.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(path, out)
        if path.suffix in {".md", ".txt"} and path.name not in {"LICENSE", "CREDITS.md"}:
            text = out.read_text(encoding="utf-8-sig")
            cleaned = redact_document_paths(text)
            if cleaned != text:
                write(out, cleaned)
    portable_files(stage)
    templates = ROOT / "scripts/github_export"
    for name in ("GETTING_STARTED.md", "GITHUB_UPLOAD.md"):
        shutil.copy2(templates / name, stage / name)
    assert before == {str(path.relative_to(ROOT)): digest(path) for path in selected}, "Source changed during export"
    assert (stage / "LICENSE").read_bytes() == (ROOT / "LICENSE").read_bytes()
    assert (stage / "CREDITS.md").read_bytes() == (ROOT / "CREDITS.md").read_bytes()
    report = audit(stage)
    write(stage / "SOURCE_PACKAGE.json", json.dumps({"schema_version": 1, "target_build": "1.74.0.0.104319",
        "kind": "source-only", "runtime": "generated locally using scripts/runtime.py",
        "portability_changes": ["source-based launch entry points", "fresh-checkout launcher defaults", "installation documentation"],
        "not_included": ["game assets and map-script dumps", "generated runtime and keys", "account state", "logs and raw captures", "build outputs and local shortcuts"],
        "audit_scope": "source files before adding SOURCE_PACKAGE.json", "audit": report}, indent=2) + "\n")
    write_manifest(stage)
    destination.parent.mkdir(parents=True, exist_ok=True)
    os.replace(stage, destination)
    print(json.dumps({"folder": str(destination), **audit(destination)}, indent=2))


if __name__ == "__main__":
    main()
