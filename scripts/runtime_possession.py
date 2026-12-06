"""Prepare character bodies created for possession or summoned as independent actors."""

import json
import re

from runtime_graph_closure import dependency_issue, import_graph_dependencies


def _dynamic_variable(config):
    """Return an exact graph-local/shared variable identity, without guessing through expressions."""
    if not isinstance(config, dict) or config.get("$") != "STUConfigVarDynamic":
        return None
    identifier = config.get("m_identifier")
    scope = config.get("m_60DB8F99", 0)
    if type(identifier) is not int or identifier <= 0 or scope not in (False, True, 0, 1):
        return None
    return bool(scope), identifier


def possessable_definitions(graphs):
    definitions = set()
    for graph in graphs:
        nodes = graph.get("nodes", ())
        # Some authored bodies are created as ordinary pets, then possessed by
        # a separate state. Follow the explicit output->target variable edge;
        # a controller association on CreateEntity alone also occurs on shields.
        targets = {
            target for node in nodes if node.get("class") == "STU_CA861E44"
            if (target := _dynamic_variable(node.get("fields", {}).get("m_C98661CF"))) is not None
        }
        for node in nodes:
            if node["class"] not in ("STU_B6E3C77D", "STUStatescriptStatePet"):
                continue
            fields = node["fields"]
            flags = [fields.get(key) for key in ("m_E5312022", "m_B36D0FDD")]
            declared = any(flag and (flag.get("$") not in ("STUConfigVarBool", "STUConfigVarInt")
                                       or flag.get("m_value") == 1) for flag in flags)
            output = _dynamic_variable(fields.get("m_B3019338"))
            if not declared and (output is None or output not in targets):
                continue
            asset = fields.get("m_entityDefinition") or {}
            guid = asset.get("m_entityDef")
            if asset.get("$") == "STU_8556841E" and isinstance(guid, str) and re.fullmatch(r"0x0400[0-9A-Fa-f]{12}", guid):
                definitions.add("0x" + guid[2:].upper())
    return definitions


def possession_issue(bundle, mover_path):
    wanted = possessable_definitions(bundle.get("graphs", []))
    if not wanted:
        return None
    movers = json.loads(mover_path.read_text(encoding="utf-8")) if mover_path.is_file() else {}
    roots = set()
    entities = bundle.get("entities", {})
    edges = bundle.get("possessable_graph_dependencies", {})
    if not all(isinstance(table, dict) for table in (entities, movers, edges)):
        return "Invalid possessable body, mover or graph dependency table."
    for guid in sorted(wanted):
        record = entities.get(guid)
        if not isinstance(record, dict) or not isinstance(record.get("graph_refs"), list) or not record["graph_refs"]:
            return f"Missing possessable body or its StateScript bindings for {guid}."
        if record.get("character_mover") is not True:
            return f"Missing authored character-mover capability for possessable body {guid}."
        if any(type(ref) is not int or ref <= 0 for ref in record["graph_refs"]):
            return f"Invalid StateScript root for possessable body {guid}."
        if not isinstance(movers.get(guid), dict) or not movers[guid].get("stand_height"):
            return f"Missing character mover for possessable body {guid}."
        roots.update(record["graph_refs"])
    loaded = {graph["index"] for graph in bundle["graphs"]}
    return dependency_issue(roots, edges, loaded, "possessable body")


def import_possessable_bodies(bundle, xml, enums, extractor, mover_extractor, movers):
    known = {g["index"] for g in bundle["graphs"]}
    entities = bundle.setdefault("entities", {})
    edges = {}
    imported = set()
    added = []
    wanted = possessable_definitions(bundle["graphs"])
    while wanted:
        guid = wanted.pop()
        imported.add(guid)
        index = int(guid, 16) & 0xffffffffffff
        path = xml / "003" / f"{index:012X}.003.xml"
        record, roots = extractor.body_record(path, enums, None, f"entity {index:04X}", include_ai_weapons=True)
        record["graph_refs"] = sorted(roots)
        entities[guid] = {**entities.get(guid, {}), **record}
        mover = mover_extractor.mover_of(path.read_text(encoding="utf-8"))
        if mover is None:
            raise ValueError(f"Missing character mover in {path.name}")
        entities[guid]["character_mover"] = True
        movers[guid] = {"name": record["name"], **mover}
        rows = import_graph_dependencies(roots, xml / "01B", enums, extractor, known, edges,
                                         existing_missing=bundle.get("missing", ()))
        added.extend(rows)
        wanted.update(possessable_definitions(rows) - imported)
    bundle["graphs"] = sorted([*bundle["graphs"], *added], key=lambda graph: graph["index"])
    recovered = {graph["index"] for graph in added}
    bundle["missing"] = sorted(set(bundle.get("missing", [])) - recovered)
    bundle["possessable_graph_dependencies"] = edges
    return recovered
