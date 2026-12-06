"""Independently decode the temporary Tire owner's native script/camera inputs.

The decoder reads lengths, descriptors, values and states from received bytes.
ACK snapshots are comparison checkpoints, never decoder inputs.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import sys
from types import SimpleNamespace

import marker_wire_reader as native


CONTRACT = native.ROOT / "fixtures/behavior/rip-tire-native-camera-v1.json"


def camera_check(receiver, sample):
    faults = receiver.compare(sample)
    cameras = []
    for expected in sample["cameras"]:
        instance, raw = expected["instance"], expected["raw"]
        actual = receiver.states.get((instance, raw), False)
        if actual != expected["active"]:
            faults.append({"kind": "camera-state", "instance": instance, "raw": raw,
                           "expected": expected["active"], "actual": actual})
        inputs = []
        for scope, variable in ((instance, 0x7E0), (0, 0x1DE)):
            key = scope, variable
            inputs.append({"scope": "instance" if scope else "entity", "variable": variable,
                           "value": receiver.values.get(key, {"type": "null"}),
                           "bindings": receiver.bindings.get(key, []),
                           "scalar_source": "received" if key in receiver.values else "null-default"})
        cameras.append({"instance": instance, "raw": raw, "active": actual, "inputs": inputs})
    return faults, cameras


def self_test(decode, expr, graph, reader_class):
    result = native.self_test(decode, reader_class, graph)
    contract = json.loads(CONTRACT.read_text(encoding="utf-8"))
    assert graph.graph(0x233).states[1].cls == contract["camera"]["class"]
    receiver = native.Receiver(decode, expr, reader_class)
    receiver.graphs[19] = 0x233
    receiver.states[19, 1] = True
    sample = copy.deepcopy(contract["synthetic_checkpoint"])
    assert not camera_check(receiver, sample)[0]
    receiver.states[19, 1] = False
    assert any(row["kind"] == "camera-state" for row in camera_check(receiver, sample)[0])
    receiver.states[19, 1] = True
    receiver.values[0, 0x1DE] = {"type": "bool", "value": True}
    assert any(row["kind"] == "value" for row in camera_check(receiver, sample)[0])
    result["camera_controls"] = ["off-state rejected", "changed scoped input rejected", "null defaults accepted"]
    return result


def check_run(run, decode, expr, reader_class):
    evidence = run["native"]
    pending = {}
    for sample in evidence["samples"]:
        pending.setdefault((sample["entity"], sample["last"]), []).append(sample)
    receivers, checked, faults = {}, [], []
    for receipt in evidence["receipts"]:
        entity = receipt["entity"]
        current = receivers.setdefault(entity, native.Receiver(decode, expr, reader_class))
        try:
            decoded = current.apply(receipt["script"])
        except Exception as error:
            faults.append({"entity": entity, "kind": "decode", "first": receipt["script"]["first"],
                           "message": str(error)})
            break
        for sample in pending.pop((entity, current.last), []):
            errors, cameras = camera_check(current, sample)
            checked.append({"entity": entity, "frame": sample["frame"], "last": current.last,
                            "decoded": decoded, "cameras": cameras, "errors": errors})
            faults.extend(errors)
    if pending:
        faults.append({"kind": "unobserved-checkpoints", "keys": list(pending)})
    if not receivers or not checked:
        faults.append({"kind": "missing-controlled-stream"})
    steering = {row["frame"] for row in checked if 120 <= row["frame"] <= 240
                and any(camera["active"] for camera in row["cameras"])}
    if len(steering) < 2:
        faults.append({"kind": "camera-not-observed-while-steering", "frames": sorted(steering)})
    tire_ids = set(receivers)
    possessions = evidence["possessions"]
    controlled = [(frame, target) for frame, target in possessions if target in tire_ids]
    if not controlled:
        faults.append({"kind": "missing-tire-possession"})
    elif not any(frame > controlled[0][0] and target not in tire_ids for frame, target in possessions):
        faults.append({"kind": "missing-return-possession"})
    return {"lead": run["lead"], "burst": run["burst"],
            "decoded_chunks": sum(receiver.received for receiver in receivers.values()),
            "checked": checked, "faults": faults, "possessions": possessions,
            "retirements": evidence["retirements"]}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--runtime", type=Path, required=True)
    parser.add_argument("--receipts", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    decode, expr, graph, reader_class = native.modules(args.runtime)
    golden = self_test(decode, expr, graph, reader_class) if args.self_test else None
    if not args.receipts:
        print(json.dumps(golden))
        return 0
    evidence = json.loads(args.receipts.read_text(encoding="utf-8"))
    contract = json.loads(CONTRACT.read_text(encoding="utf-8"))
    assert evidence["build"] == contract["target_build"]
    actual = {(run["lead"], run["burst"]) for run in evidence["runs"]}
    expected = {tuple(row) for row in contract["schedules"]}
    runs = [check_run(run, decode, expr, reader_class) for run in evidence["runs"]]
    faults = [fault for run in runs for fault in run["faults"]]
    if actual != expected or len(evidence["runs"]) != len(expected):
        faults.append({"kind": "incomplete-schedules", "expected": sorted(expected), "actual": sorted(actual)})
    report = {"scope": "complete independent received H0/H1 controlled Tire/camera inputs; rendering and audio unverified",
              "golden": golden, "runs": runs, "faults": faults,
              "receipts_sha256": hashlib.sha256(args.receipts.read_bytes()).hexdigest(),
              "contract_sha256": hashlib.sha256(CONTRACT.read_bytes()).hexdigest(),
              "reader_sha256": hashlib.sha256(Path(native.__file__).read_bytes()).hexdigest(),
              "reference_source_sha256": {path: hashlib.sha256((native.REFERENCE / path).read_bytes()).hexdigest()
                                           for path in native.SOURCE_PATHS},
              "runtime_graphs_sha256": hashlib.sha256((args.runtime / "data/game_graphs_174.json.gz").read_bytes()).hexdigest(),
              "runtime_codecs_sha256": hashlib.sha256((args.runtime / "data/statescript_codecs_174.json").read_bytes()).hexdigest()}
    if args.output:
        native.atomic_json(args.output, report)
    print("complete native Tire reader:", sum(len(run["checked"]) for run in runs),
          "checkpoints,", len(faults), "faults")
    return 1 if faults else 0


if __name__ == "__main__":
    sys.exit(main())
