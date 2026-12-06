"""Prepare private 104319 Barrier Field records for the Rust packer and model-space tests."""

import argparse
import gzip
import hashlib
import json
import sys
import tempfile
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("python-reference", "owlib", "xml", "base-graphs", "owner-model", "barrier-model", "output"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    sys.path[:0] = [str(args.python_reference / "tools"), str(args.python_reference / "src")]
    from extract_game_graphs import EnumTables, StuXml, body_record, full_guid, target_tags
    from ow174.game import props

    graphs = json.loads(gzip.decompress(args.base_graphs.read_bytes()))
    indexes = {record["index"] for record in graphs["graphs"]}
    enums = EnumTables(args.owlib / "TankLib" / "STU" / "Types")
    for index, label, expected_roots in (
        (0x11A, "Reinhardt Barrier Field", {0x25B4}),
        (0x262, "Barrier Field effect", set()),
    ):
        xml = args.xml / "003" / f"{index:012X}.003.xml"
        record, roots = body_record(xml, enums, None, label)
        if roots != expected_roots or not roots <= indexes:
            parser.error(f"Unexpected or missing component graphs in {xml.name}")
        record["target_tags"] = target_tags(StuXml(xml, enums))
        key = f"0x{full_guid(xml.name.removesuffix('.xml')):016X}"
        if graphs["entities"].get(key, record) != record:
            parser.error(f"Conflicting existing entity {key}")
        graphs["entities"][key] = record

    # Pin the two source models before interpreting a shape holder or reference skeleton.
    owner = args.owner_model.read_bytes()
    barrier = args.barrier_model.read_bytes()
    if hashlib.sha256(owner).hexdigest() != "58e62434007d7a6f56545eb132f4c524ff6394fb358b6d4f32bdab4e244638c8":
        parser.error("Unexpected stock 104319 owner model")
    if hashlib.sha256(barrier).hexdigest() != "56d88e87a4e404264bbbbb2e0b2a42248abedfd4dea5358f1d96c826b0aec9fa":
        parser.error("Unexpected 104319 barrier model")
    points = props.model_hardpoints(owner)
    hardpoint = 0x0DC0000000000029
    if points.get(hardpoint, (None,))[0] != 0x8C:
        parser.error("The owner model does not bind the shield hardpoint to bone 008C")
    body = graphs["bodies"]["0x0400000000000024"]
    default_skin = {"skin": "0x0000000000000000", "hardpoints": [f"0x{k:016X}" for k in sorted(points)]}
    skins = body.setdefault("model_hardpoints", [])
    stock = [row for row in skins if int(row["skin"], 16) == 0]
    if stock and stock != [default_skin]:
        parser.error("Conflicting stock hardpoint catalog")
    if not stock:
        skins.append(default_skin)

    # This receiver uses a separate holder from a map prop or character hurt capsule.
    shapes = list(props._model_shape_descriptors(barrier))
    if len(shapes) != 1:
        parser.error("Expected one shield mesh")
    stu, _, shape, holder, _ = shapes[0]
    if (stu.hashes[shape], stu.hashes[holder]) != (props.MESH, 0x00066F4C):
        parser.error("Unexpected shield receiver geometry")
    geometry = props._shape_geometry(stu, shape, holder, 0xFFFF)
    if geometry is None or len(geometry[2]) != 98 or len(geometry[3]) != 192:
        parser.error("Mesh differs from the 104319 receiver")
    mesh = {
        "build": 104319, "model": "000000000A3C.00C", "pet": "00000000011A.003",
        "hardpoint": f"0x{hardpoint:016X}", "parent_bone": points[hardpoint][0],
        "triangles": [[*a, *b, *c] for a, b, c, _ in props.shape_triangles(geometry)],
    }
    # Complete input verification before publishing. Each invocation uses a new output directory.
    payload = gzip.compress(json.dumps(graphs, ensure_ascii=False, separators=(",", ":")).encode(), mtime=0)
    if args.output.exists():
        parser.error("Choose a new output directory")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=args.output.parent) as scratch:
        prepared = Path(scratch) / "prepared"
        prepared.mkdir()
        (prepared / "graphs-with-barrier.json.gz").write_bytes(payload)
        (prepared / "receiver-model-space.json").write_text(json.dumps(mesh, separators=(",", ":")), encoding="utf-8")
        prepared.rename(args.output)


if __name__ == "__main__":
    main()
