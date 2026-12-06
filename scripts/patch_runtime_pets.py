"""Write a copy of a prepared 104319 runtime pack with its missing pet bodies imported.

Usage:
  python scripts/patch_runtime_pets.py --runtime PACK --xml XML --owlib OWLIB --python-reference ORPHEUS-main --output NEW_PACK

The source pack is not modified. Large unchanged files are hard-linked when possible.
"""

import argparse
import gzip
import hashlib
import json
import os
import shutil
import sys
import tempfile
from pathlib import Path

GRAPH = Path("data") / "game_graphs_174.json.gz"


def copy_pack(source: Path, target: Path, graph: bytes) -> None:
    manifest_path = Path("manifest.json")
    for path in source.rglob("*"):
        destination = target / path.relative_to(source)
        if path.is_dir():
            destination.mkdir(parents=True, exist_ok=True)
            continue
        destination.parent.mkdir(parents=True, exist_ok=True)
        if path.relative_to(source) in (GRAPH, manifest_path):
            continue
        try:
            os.link(path, destination)
        except OSError:
            shutil.copy2(path, destination)
    (target / GRAPH).write_bytes(graph)
    if (source / manifest_path).is_file():
        manifest = json.loads((source / manifest_path).read_bytes())
        manifest["sha256"][GRAPH.as_posix()] = hashlib.sha256(graph).hexdigest()
        (target / manifest_path).write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("runtime", "xml", "owlib", "python-reference", "output"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    if args.output.exists():
        parser.error("Choose a new output directory")
    sys.path[:0] = [str(Path(__file__).parent), str(args.python_reference / "tools"), str(args.python_reference / "src")]
    import extract_game_graphs
    from runtime_pets import import_pet_entities, pet_definitions, pet_issue
    from runtime_validation import verify_manifest

    has_manifest = (args.runtime / "manifest.json").is_file()
    if has_manifest:
        verify_manifest(args.runtime)
    bundle = json.loads(gzip.decompress((args.runtime / GRAPH).read_bytes()))
    before = {guid for guid in pet_definitions(bundle["graphs"])
              if guid not in bundle.get("entities", {}) and guid not in bundle.get("bodies", {})}
    enums = extract_game_graphs.EnumTables(args.owlib / "TankLib" / "STU" / "Types")
    added = import_pet_entities(bundle, args.xml, enums, extract_game_graphs)
    issue = pet_issue(bundle)
    if issue:
        parser.error(issue)
    payload = gzip.compress(json.dumps(bundle, ensure_ascii=False, separators=(",", ":")).encode(), mtime=0)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=args.output.parent) as scratch:
        staged = Path(scratch) / "pack"
        copy_pack(args.runtime, staged, payload)
        if has_manifest:
            verify_manifest(staged)
        staged.rename(args.output)
    print(f"Imported {len(before)} pet bodies: {', '.join(sorted(before))}")
    print(f"Added {len(added)} StateScript graphs: {', '.join(f'{i:04X}' for i in sorted(added))}")


if __name__ == "__main__":
    main()
