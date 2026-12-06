"""Add Reinhardt's captured-target graph from private 104319 exports to a local graph pack."""

import argparse
import gzip
import json
from pathlib import Path
import sys
import xml.etree.ElementTree as ET


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("python-reference", "owlib", "base-graphs", "effect-xml", "graph-xml", "output"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    sys.path.insert(0, str(args.python_reference / "tools"))
    from extract_game_graphs import EnumTables, GraphXml

    effect = ET.parse(args.effect_xml).getroot()
    field_name = "{https://yretenai.com/dragonml/v1}name"
    links = [ref.get("GUID") for ref in effect if ref.get(field_name) == "m_5A4051BC"]
    if effect.tag != "STU_76F2C784" or links != ["000000000083.01B"]:
        parser.error("Expected effect 001A with a single reference to graph 0083")
    if args.graph_xml.name.upper() != "000000000083.01B.XML":
        parser.error("Expected the original 0083 graph export")
    enums = EnumTables(args.owlib / "TankLib" / "STU" / "Types")
    graph = GraphXml(args.graph_xml, enums)
    record = graph.record(0x83)
    nodes = {node["pos"]: node for node in record["nodes"]}
    binding = nodes.get(1, {})
    fields = binding.get("fields", {})
    if (record["unknown_nodes"] or graph.problems or binding.get("class") != "STU_72DDE005"
            or fields.get("m_888BCD8B", {}).get("m_bone") != "0x088000000000006C"
            or fields.get("m_3E3E203A", {}).get("m_identifier") != 27):
        parser.error("The captured-target graph or its source bone does not match build 104319")
    with gzip.open(args.base_graphs, "rt", encoding="utf-8") as reader:
        pack = json.load(reader)
    records = {entry["index"]: entry for entry in pack["graphs"]}
    owner = next((n for n in records[0x7D]["nodes"] if n and n["pos"] == 36), None)
    if (not owner or owner["class"] != "STU_431F3FCC"
            or owner["fields"]["m_A76A8CF6"]["m_A76A8CF6"] != "0x04A000000000001A"):
        parser.error("The source Charge graph does not reference effect 001A")
    if 0x83 in records and records[0x83] != record:
        parser.error("The base pack contains a different 0083 graph")
    if graph.graph_refs() - (records.keys() | {0x83}):
        parser.error("The pack is missing graphs referenced by 0083")
    if 0x83 not in records:
        pack["graphs"].append(record)
        pack["graphs"].sort(key=lambda entry: entry["index"])
    compressed = gzip.compress(json.dumps(pack, separators=(",", ":"), ensure_ascii=False).encode(), mtime=0)
    with args.output.open("xb") as output:
        output.write(compressed)


if __name__ == "__main__":
    main()
