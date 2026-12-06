"""Import .003 bodies created by authored Pet and CreateEntity states.

The 104319 client does not predict pets. It draws a pet from its create and the
pet's own StateScript graph, which the server sends on the pet's id. A pet whose
definition is absent from the runtime pack has neither its graph nor its body.
"""

import re

from runtime_graph_closure import dependency_issue, import_graph_dependencies

PET_CLASSES = ("STUStatescriptStatePet", "STUStatescriptStateCreateEntity", "STU_B6E3C77D")
GUID = re.compile(r"0x0400[0-9A-Fa-f]{12}")


def pet_definitions(graphs):
    definitions = set()
    for graph in graphs:
        for node in graph.get("nodes", ()):
            if node["class"] not in PET_CLASSES:
                continue
            asset = node["fields"].get("m_entityDefinition") or {}
            guid = asset.get("m_entityDef")
            if asset.get("$") == "STU_8556841E" and isinstance(guid, str) and GUID.fullmatch(guid):
                definitions.add("0x" + guid[2:].upper())
    return definitions


def pet_issue(bundle):
    """Return the first pet definition or graph the pack cannot start, or None."""
    entities = bundle.get("entities", {})
    edges = bundle.get("pet_graph_dependencies", {})
    if not isinstance(entities, dict) or not isinstance(edges, dict):
        return "Invalid pet body or graph dependency table."
    roots = set()
    for guid in sorted(pet_definitions(bundle.get("graphs", []))):
        record = entities.get(guid) or bundle.get("bodies", {}).get(guid)
        if not isinstance(record, dict) or not isinstance(record.get("graphs"), list):
            return f"Missing pet body {guid}."
        roots.update(ref for ref in record.get("graph_refs", ()) if type(ref) is int)
        roots.update(b["graph"] for b in record["graphs"] if type(b.get("graph")) is int)
    loaded = {graph["index"] for graph in bundle.get("graphs", [])}
    return dependency_issue(roots, edges, loaded, "pet")


def import_pet_entities(bundle, xml, enums, extractor):
    """Add missing pet bodies and their graph closure. Returns the added graph indexes."""
    known = {graph["index"] for graph in bundle["graphs"]}
    entities = bundle.setdefault("entities", {})
    bodies = bundle.get("bodies", {})
    edges = dict(bundle.get("pet_graph_dependencies", {}))
    added = []
    imported = set()
    wanted = pet_definitions(bundle["graphs"])
    while wanted:
        guid = min(wanted)
        wanted.remove(guid)
        imported.add(guid)
        record = bodies.get(guid) or entities.get(guid)
        if not isinstance(record, dict) or "graphs" not in record:
            index = int(guid, 16) & 0xFFFFFFFFFFFF
            path = xml / "003" / f"{index:012X}.003.xml"
            if not path.is_file():
                raise ValueError(f"Missing pet definition {path.name}")
            record, roots = extractor.body_record(path, enums, None, f"entity {index:04X}", include_ai_weapons=True)
            record["graph_refs"] = sorted(roots)
            record["target_tags"] = extractor.target_tags(extractor.StuXml(path, enums))
            entities[guid] = {**record, **entities.get(guid, {})}
        # Existing bodies also need their dependency edges validated. They may
        # have been imported through a different entry point before this pass.
        pending = set(record.get("graph_refs", ()))
        pending.update(b["graph"] for b in record["graphs"] if b.get("graph") is not None)
        rows = import_graph_dependencies(pending, xml / "01B", enums, extractor, known, edges,
                                         existing_missing=bundle.get("missing", ()))
        added.extend(rows)
        wanted.update(pet_definitions(rows) - imported)
    bundle["graphs"] = sorted([*bundle["graphs"], *added], key=lambda graph: graph["index"])
    recovered = {graph["index"] for graph in added}
    bundle["missing"] = sorted(set(bundle.get("missing", [])) - recovered)
    bundle["pet_graph_dependencies"] = edges
    return recovered
