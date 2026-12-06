"""Bindings for the 104319 projectiles that continue as room effects, and their visuals."""


SCRIPTED_ARROWS = {0x0149, 0x020D, 0x034F}
SCENE_PETS = {0x090B, 0x0932, 0x02BA}


def scene_entities(graphs):
    wanted = {f"0x040000000000{value:04X}" for value in SCRIPTED_ARROWS | SCENE_PETS}
    result = set()
    for graph in graphs:
        pending = [node.get("fields", {}) for node in graph.get("nodes", ())]
        while pending:
            value = pending.pop()
            if isinstance(value, dict):
                if value.get("$") == "STU_8556841E" and value.get("m_entityDef") in wanted:
                    result.add(value["m_entityDef"])
                pending.extend(value.values())
            elif isinstance(value, list):
                pending.extend(value)
    return result


def field_profiles(bundle):
    definitions = bundle.get("persistent_projectiles", {})
    graphs = {graph["index"]: graph for graph in bundle.get("graphs", ())}
    result = {}

    def fields(graph, kind):
        return [n["fields"] for n in graphs[graph]["nodes"] if n["class"] == kind]

    def number(config):
        if "m_value" in config:
            return config["m_value"]
        expr = config["m_expression"]
        if expr["m_opcodes"] == [6, 0, 0] and len(expr["m_D99EF254"]) == 1:
            return expr["m_D99EF254"][0]
        raise ValueError("Expected a literal projectile field configuration.")

    def assigned(graph, var):
        return number(next(f["m_value"] for f in fields(graph, "STUStatescriptActionSetVar")
                           if f["m_out_Var"].get("m_identifier") == var))

    for item in sorted(SCRIPTED_ARROWS):
        guid = f"0x040000000000{item:04X}"
        if guid not in definitions:
            continue
        [source] = [b["graph"] for b in definitions[guid]["graphs"] if b.get("graph")]
        if item != 0x034F:
            [query] = fields(source, "STUStatescriptStateTrackTargets")
            [status] = fields(source, "STU_431F3FCC")
            duration = next(f["m_timeout"]["m_identifier"] for f in fields(source, "STUStatescriptStateWait")
                            if f["m_timeout"].get("$") == "STUConfigVarDynamic")
            result[guid] = dict(kind="reveal", duration=assigned(source, duration),
                                radius=assigned(source, query["m_8862A75D"]["m_identifier"]),
                                effect=int(status["m_A76A8CF6"]["m_A76A8CF6"], 16))
            continue
        [spawn] = fields(source, "STU_B6E3C77D")
        [play] = fields(source, "STUStatescriptActionPlayScript")
        travel = int(play["m_script"]["m_graph"], 16) & 0xffffffff
        tracks = fields(travel, "STUStatescriptStateTrackTargets")
        outer = [t for t in tracks if t["m_radius"]["$"] == "STUConfigVarDynamic"]
        [status] = {f["m_A76A8CF6"]["m_A76A8CF6"] for f in fields(travel, "STU_431F3FCC")}
        if status != "0x04A0000000000040":
            raise ValueError("Unrecognized traveling damage status.")
        hits = [number(f["m_modifyHealth"]["m_amount"]) for f in fields(0x118, "STUStatescriptStateModifyHealth")]
        [core] = [f["m_value"]["m_expression"] for f in fields(0x118, "STUStatescriptActionSetVar")
                  if f["m_value"].get("m_expression", {}).get("m_opcodes") == [8, 0, 6, 0, 25, 0]]
        [gate] = [f["m_condition"]["m_expression"]["m_D99EF254"][0] for f in fields(0x118, "STUStatescriptStateBooleanSwitch")
                  if f["m_condition"].get("m_expression", {}).get("m_opcodes") == [14, 0, 8, 0, 24, 8, 1, 55, 6, 0, 36, 0]]
        result[guid] = dict(kind="travel", entity=int(spawn["m_entityDefinition"]["m_entityDef"], 16),
                            graph=travel, duration=assigned(travel, 215), speed=assigned(travel, 681),
                            radius=assigned(travel, outer[0]["m_radius"]["m_identifier"]),
                            segments=len(outer), spacing=assigned(travel, 479),
                            core_scale=core["m_D99EF254"][0], forward_gate=gate,
                            core_damage=max(map(abs, hits)), outer_damage=min(map(abs, hits)))
    return result
