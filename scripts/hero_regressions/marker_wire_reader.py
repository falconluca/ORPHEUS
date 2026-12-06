"""Read actual owner H0/H1 through the independent 104319 Python client reader.

No Rust encoder or ACK object supplies payload lengths or values. The checked-in
reference decoder cites the native readers and the runtime pins its graph/codecs.
"""
import argparse
import copy
import hashlib
import importlib
import json
import math
import os
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
REFERENCE = ROOT / "ORPHEUS-main/src"
SOURCE_PATHS = [
    "ow174/game/script/decode.py", "ow174/game/script/codecs.py",
    "ow174/game/script/graph.py", "ow174/game/script/expr.py", "ow174/game/bits.py",
]


def atomic_json(path, result):
    path = Path(path)
    before = path.read_bytes() if path.exists() else None
    descriptor, temporary = tempfile.mkstemp(prefix=path.name + ".", suffix=".tmp", dir=path.parent)
    try:
        with os.fdopen(descriptor, "wb") as stream:
            stream.write(json.dumps(result, indent=2, ensure_ascii=False).encode() + b"\n")
            stream.flush()
            os.fsync(stream.fileno())
        assert (path.read_bytes() if path.exists() else None) == before
        os.replace(temporary, path)
        with path.open("r+b") as stream:
            os.fsync(stream.fileno())
    finally:
        if os.path.exists(temporary):
            os.unlink(temporary)


def modules(runtime):
    os.environ["ORPHEUS_RUNTIME_DIR"] = str(runtime.resolve())
    os.environ["ORPHEUS_GRAPH_BUNDLE"] = str((runtime / "data/game_graphs_174.json.gz").resolve())
    sys.path.insert(0, str(REFERENCE))
    from ow174.game.script import decode, expr, graph
    from ow174.game.bits import BitReader
    return decode, expr, graph, BitReader


def typed(value, expr):
    if value is None:
        return {"type": "null"}
    if type(value) is bool:
        return {"type": "bool", "value": value}
    if type(value) is int:
        return {"type": "int", "value": value}
    if type(value) is float:
        return {"type": "float", "value": value if math.isfinite(value) else str(value)}
    if isinstance(value, expr.Asset):
        return {"type": "asset", "value": value.guid}
    if isinstance(value, expr.Entity):
        return {"type": "entity", "value": value.id}
    if isinstance(value, expr.Vec3):
        return {"type": "vector", "value": list(value)}
    if isinstance(value, expr.Handle):
        return {"type": "handle", "kind": value.kind, "instance": value.instance,
                "state": value.state, "extra": value.extra}
    if isinstance(value, str):
        return {"type": "string", "value": value}
    if isinstance(value, tuple):
        return {"type": "array", "value": [typed(item, expr) for item in value]}
    if isinstance(value, (expr.Map, expr.PairArray)):
        return {"type": "map", "value": [[typed(k, expr), typed(v, expr)] for k, v in value.items]}
    raise AssertionError(("unsupported native value", type(value), value))


def binding(value):
    return {"instance": value.instance, "state": value.state, "slot": value.slot,
            "priority": value.priority, "above": value.above,
            "dynamic": value.dynamic, "frame_cached": value.frame_cached}


def read_bounded(decode, reader_class, data, width, known, records=None):
    assert 0 <= width <= len(data) * 8
    observed = []

    class Bounded(reader_class):
        def __init__(self, source):
            super().__init__(source)
            self.size = width
            observed.append(self)

        def bits(self, count):
            if count < 0 or self.pos + count > width:
                raise EOFError(f"read {count} bits at {self.pos}, chunk ends at {width}")
            return super().bits(count)

    original = decode.BitReader
    decode.BitReader = Bounded
    try:
        frame = decode.read_chunk(data, width, known, records=records)
        assert len(observed) == 1 and observed[0].pos == width, (
            "native reader did not consume exactly the received chunk", observed[0].pos, width)
        return frame
    finally:
        decode.BitReader = original


class Receiver:
    def __init__(self, decode, expr, reader_class):
        self.decode, self.expr, self.reader_class = decode, expr, reader_class
        self.graphs, self.records, self.values, self.bindings, self.states = {}, {}, {}, {}, {}
        self.last = -1
        self.received = 0

    def apply(self, chunk):
        first, span = chunk["first"], chunk["span"]
        last = first + span
        if last <= self.last:
            return {"replay": True, "last": last}
        assert first <= self.last + 1, ("skipped baseline or chunk", first, self.last)
        raw = bytes(chunk["wire"])
        frame = read_bounded(self.decode, self.reader_class, raw, chunk["wire_width"],
                             self.graphs, self.records)
        assert (frame.first, frame.last) == (first, last)
        if frame.full:
            self.graphs.clear()
            self.records.clear()
            self.values.clear()
            self.bindings.clear()
            self.states.clear()
        for instance, update in frame.instances.items():
            if update.gone:
                self.graphs.pop(instance, None)
                self.records.pop(instance, None)
                for store in (self.values, self.bindings, self.states):
                    for key in list(store):
                        if key[0] == instance:
                            del store[key]
                continue
            if update.descriptor:
                self.graphs[instance] = update.graph
                self.records[instance] = (update.graph, update.parent)
            for variable, (value, links) in update.vars.items():
                self.values[instance, variable] = typed(value, self.expr)
                self.bindings[instance, variable] = [binding(link) for link in links]
            for state, (active, payload) in update.states.items():
                self.states[instance, state] = active
        for variable, (value, links) in frame.entity_vars.items():
            self.values[0, variable] = typed(value, self.expr)
            self.bindings[0, variable] = [binding(link) for link in links]
        self.last, self.received = last, self.received + 1
        return {"last": last, "command_frame": frame.cmfd, "owner": frame.owner,
                "instance_updates": len(frame.instances), "consumed_bits": chunk["wire_width"]}

    def compare(self, expected):
        faults = []
        for row in expected["variables"]:
            key = row["instance"], row["variable"]
            actual = self.values.get(key, {"type": "null"})
            if actual != row["value"]:
                faults.append({"kind": "value", "key": key, "expected": row["value"], "actual": actual})
            links = self.bindings.get(key, [])
            if links != row["bindings"]:
                faults.append({"kind": "bindings", "key": key, "expected": row["bindings"], "actual": links})
        for row in expected["instances"]:
            actual = self.graphs.get(row["id"])
            if actual != row["graph"]:
                faults.append({"kind": "graph", "expected": row, "actual": actual})
        return faults


def self_test(decode, reader_class, graph):
    from types import SimpleNamespace
    old = decode.graph_of
    node = SimpleNamespace(cls="STUStatescriptStateAbility", state=0)
    synthetic = SimpleNamespace(states=[node], sync_vars=[], states_bits=4, nodes_bits=4)
    decode.graph_of = lambda index: synthetic if index == 42 else old(index)
    raw = bytes.fromhex("04000010add207c00a4007300928602800e0010100407f020000fc50490c00")
    try:
        frame = read_bounded(decode, reader_class, raw, 245, {1: 42}, {1: (42, None)})
        value, links = frame.entity_vars[7]
        assert value is True and len(links) == 1
        assert binding(links[0]) == {"instance": 1, "state": 0, "slot": 1, "priority": 20.0,
                                      "above": False, "dynamic": False, "frame_cached": False}
        assert frame.instances[1].states[0] == (True, {"flags": 3, "cur": 1.25, "rate": 0.5, "last": 15990})
        for cut in (64, 113, 170, 244):
            try:
                read_bounded(decode, reader_class, raw, cut, {1: 42}, {1: (42, None)})
            except (decode.DecodeError, EOFError, AssertionError):
                pass
            else:
                raise AssertionError(("truncated instance/binding accepted", cut))
    finally:
        decode.graph_of = old
    return {"literal_python104319_owner_golden_bits": 245, "binding": "foreign instance/slot/priority",
            "state_payload": "ability cooldown", "truncated_prefixes_rejected": 4}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--runtime", type=Path, required=True)
    parser.add_argument("--receipts", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    decode, expr, graph, reader_class = modules(args.runtime)
    golden = self_test(decode, reader_class, graph) if args.self_test else None
    if not args.receipts:
        print(json.dumps(golden))
        return 0
    evidence = json.loads(args.receipts.read_text(encoding="utf-8"))
    pending = {}
    for sample in evidence["samples"]:
        key = sample["entity"], sample["last"]
        pending.setdefault(key, []).append(sample)
    receivers, checked, faults = {}, [], []
    for receipt in evidence["receipts"]:
        entity = receipt["entity"]
        current = receivers.setdefault(entity, Receiver(decode, expr, reader_class))
        try:
            decoded = current.apply(receipt["script"])
        except Exception as error:
            faults.append({"entity": entity, "kind": "decode", "first": receipt["script"]["first"],
                           "message": str(error)})
            break
        for sample in pending.pop((entity, current.last), []):
            errors = current.compare(sample)
            checked.append({"entity": entity, "frame": sample["frame"], "last": current.last,
                            "owner": decoded, "errors": errors})
            faults.extend(errors)
    if pending:
        faults.append({"kind": "unobserved-checkpoints", "keys": list(pending)})
    report = {"scope": "complete native H0/H1 reader from received chunks; no ACK-derived decoder inputs",
              "golden": golden, "decoded_chunks": sum(r.received for r in receivers.values()),
              "body_generations": len(receivers), "checked": checked, "faults": faults,
              "reference_source_sha256": {path: hashlib.sha256((REFERENCE / path).read_bytes()).hexdigest()
                                           for path in SOURCE_PATHS},
              "receipts_sha256": hashlib.sha256(args.receipts.read_bytes()).hexdigest(),
              "runtime_graphs_sha256": hashlib.sha256((args.runtime / "data/game_graphs_174.json.gz").read_bytes()).hexdigest(),
              "runtime_codecs_sha256": hashlib.sha256((args.runtime / "data/statescript_codecs_174.json").read_bytes()).hexdigest()}
    atomic_json(args.output, report)
    print("complete native owner reader:", len(checked), "checkpoints,", len(faults), "faults")
    return 1 if faults else 0


if __name__ == "__main__":
    sys.exit(main())
