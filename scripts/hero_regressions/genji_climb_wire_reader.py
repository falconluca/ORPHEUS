"""Read received104319 climb animation states and inputs at exact native ACKs."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/hero_regressions"))
import marker_wire_reader as native


class Receiver(native.Receiver):
    """Keep complete native payloads without changing the shared reader."""
    def __init__(self, decode, expr, reader_class):
        super().__init__(decode, expr, reader_class)
        self.payloads = {}
        self.tracked = set()

    def apply(self, chunk):
        first, span = chunk["first"], chunk["span"]
        last = first + span
        if last <= self.last:
            return {"replay": True, "last": last}
        assert first <= self.last + 1, ("skipped baseline or chunk", first, self.last)
        raw = bytes(chunk["wire"])
        frame = native.read_bounded(self.decode, self.reader_class, raw, chunk["wire_width"],
                             self.graphs, self.records)
        assert (frame.first, frame.last) == (first, last)
        if frame.full:
            self.graphs.clear()
            self.records.clear()
            self.values.clear()
            self.bindings.clear()
            self.states.clear()
            self.payloads.clear()
        for instance, update in frame.instances.items():
            if update.gone:
                self.graphs.pop(instance, None)
                self.records.pop(instance, None)
                for store in (self.values, self.bindings, self.states, self.payloads):
                    for key in list(store):
                        if key[0] == instance:
                            del store[key]
                continue
            if update.descriptor:
                self.graphs[instance] = update.graph
                self.records[instance] = (update.graph, update.parent)
            for variable, (value, links) in update.vars.items():
                self.values[instance, variable] = native.typed(value, self.expr)
                self.bindings[instance, variable] = [native.binding(link) for link in links]
            for state, (active, payload) in update.states.items():
                self.states[instance, state] = active
                if active:
                    self.payloads[instance, state] = dict(payload or {})
                else:
                    self.payloads.pop((instance, state), None)
        for variable, (value, links) in frame.entity_vars.items():
            self.values[0, variable] = native.typed(value, self.expr)
            self.bindings[0, variable] = [native.binding(link) for link in links]
        self.last, self.received = last, self.received + 1
        return {"last": last, "command_frame": frame.cmfd, "owner": frame.owner,
                "instance_updates": len(frame.instances), "consumed_bits": chunk["wire_width"],
                "animation_updates": [{"instance": instance, "raw": raw, "active": active,
                                       "counter": (payload or {}).get("counter"),
                                       "time": (payload or {}).get("time")}
                                      for instance, update in frame.instances.items()
                                      for raw, (active, payload) in update.states.items()
                                      if (instance, raw) in self.tracked]}



def animation_check(receiver, sample):
    faults = receiver.compare(sample)
    for expected in sample["animations"]:
        key = expected["instance"], expected["raw"]
        actual = receiver.states.get(key, False)
        if actual != expected["active"]:
            faults.append({"kind": "animation-state", "key": key,
                           "expected": expected["active"], "actual": actual})
        if expected["active"]:
            payload = receiver.payloads.get(key, {})
            for field in ("counter", "time"):
                if expected.get(field) is None or payload.get(field) != expected[field]:
                    faults.append({"kind": "animation-payload", "key": key, "field": field,
                                   "expected": expected.get(field), "actual": payload.get(field)})
    return faults


def self_test(decode, expr, graph, reader_class):
    evidence = native.self_test(decode, reader_class, graph)
    receiver = Receiver(decode, expr, reader_class)
    sample = {"instances": [], "variables": [],
              "animations": [{"instance": 1, "raw": 2, "active": True, "counter": 2, "time": 123}]}
    assert any(row["kind"] == "animation-state" for row in animation_check(receiver, sample))
    receiver.states[1, 2] = True
    receiver.payloads[1, 2] = {"counter": 2, "time": 123}
    assert not animation_check(receiver, sample)
    for field, mutant in (("counter", 1), ("time", 22)):
        receiver.payloads[1, 2][field] = mutant
        assert any(row["kind"] == "animation-payload" for row in animation_check(receiver, sample))
        receiver.payloads[1, 2][field] = sample["animations"][0][field]
    changed = copy.deepcopy(sample)
    changed["animations"][0]["active"] = False
    assert any(row["kind"] == "animation-state" for row in animation_check(receiver, changed))
    evidence["animation_controls"] = ["missing active state rejected", "received active state accepted",
                                       "unexpected retained state rejected", "wrong counter rejected", "old time rejected"]
    return evidence


def check_run(run, decode, expr, reader_class):
    evidence = run["native"]
    pending = {}
    for sample in evidence["samples"]:
        pending.setdefault((sample["entity"], sample["last"]), []).append(sample)
    receivers, checked, faults = {}, [], []
    events = []
    tracked = {(row["instance"], row["raw"]) for sample in evidence["samples"] for row in sample["animations"]}
    for receipt in evidence["receipts"]:
        entity = receipt["entity"]
        current = receivers.setdefault(entity, Receiver(decode, expr, reader_class))
        current.tracked = tracked
        try:
            decoded = current.apply(receipt["script"])
        except Exception as error:
            faults.append({"entity": entity, "kind": "decode",
                           "first": receipt["script"]["first"], "message": str(error)})
            break
        for update in decoded.get("animation_updates", []):
            if update["active"]:
                events.append({**update, "entity": entity, "elapsed": receipt["elapsed"],
                               "source_clock": receipt.get("source_clock"), "last": current.last})
        for sample in pending.pop((entity, current.last), []):
            errors = animation_check(current, sample)
            checked.append({"entity": entity, "frame": sample["frame"], "last": current.last,
                            "decoded": decoded, "animations": sample["animations"], "errors": errors})
            faults.extend(errors)
    if pending:
        faults.append({"kind": "unobserved-checkpoints", "keys": list(pending)})
    if not receivers or not checked:
        faults.append({"kind": "missing-owner-climb-stream"})
    active = [row["frame"] for row in checked if any(state["active"] for state in row["animations"])]
    if len(active) < 2:
        faults.append({"kind": "animation-not-received-during-climb", "frames": active})
    # Match the source VM activation, not a later ACK's physical frame.
    # A short first contact may be over before the corresponding ACK is visible.
    episodes = {}
    for row in run["samples"]:
        if row["contact"] and row["animated"] and row.get("animation_activation") is not None:
            key = row["cycles"], row["animation_activation"]
            episodes.setdefault(key, {"cycle": key[0], "activation": key[1],
                "counter": row["animation_counter"], "start_ms": row["animation_start_ms"],
                "first_contact_frame": row["frame"]})
    delivery_ms = (run["send_every"] + run["burst"]) * run["quanta"] / 1000.
    upper_startup_clock = run["samples"][0]["now_ms"]
    counters, deliveries = {}, []
    for cycle in (1, 2):
        candidates = [episode for (number, _), episode in episodes.items() if number == cycle]
        matched = []
        for episode in candidates:
            for event in events:
                source_clock = event["source_clock"]
                if source_clock is None:
                    # Startup precedes sample1, so its first measured clock is an upper bound.
                    source_clock = upper_startup_clock
                age = source_clock - episode["start_ms"]
                if (event["counter"] == episode["counter"] and event.get("time") is not None
                        and 0 <= event["time"] < run["animation_window_ms"]
                        and 0 <= age <= run["animation_window_ms"] + delivery_ms):
                    matched.append({**episode, "received_frame": event["elapsed"],
                                    "received_payload_time": event["time"], "source_age_ms": age,
                                    "receipt_relative_to_contact_frames": event["elapsed"] - episode["first_contact_frame"],
                                    "startup_clock_upper_bound": event["source_clock"] is None})
                    break
        if not matched:
            faults.append({"kind": "missing-source-activation-in-native-stream", "cycle": cycle,
                           "source_episodes": candidates})
        else:
            counters[cycle] = {row["counter"] for row in matched}
            deliveries.extend(matched)
    if counters.get(1) and counters.get(2) and counters[1] & counters[2]:
        faults.append({"kind": "animation-counter-not-refreshed-on-second-climb",
                       "first": sorted(counters[1]), "second": sorted(counters[2])})
    return {"lead": run["lead"], "burst": run["burst"], "distance_case": run["distance_case"],
            "physical_climb_counters": {key: sorted(value) for key, value in counters.items()},
            "activation_deliveries": deliveries, "delivery_budget_ms": delivery_ms,
            "decoded_chunks": sum(receiver.received for receiver in receivers.values()),
            "checked": checked, "faults": faults}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--runtime", type=Path, required=True)
    parser.add_argument("--receipts", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--allow-filtered", action="store_true", help="Diagnostic only; cannot establish the six-case gate")
    args = parser.parse_args()
    decode, expr, graph, reader_class = native.modules(args.runtime)
    golden = self_test(decode, expr, graph, reader_class) if args.self_test else None
    if not args.receipts:
        print(json.dumps(golden))
        return 0
    evidence = json.loads(args.receipts.read_text(encoding="utf-8"))
    contract_path = ROOT / "fixtures/behavior/genji-climb-worker-v1.json"
    contract = json.loads(contract_path.read_text(encoding="utf-8"))
    assert evidence["build"] == contract["target_build"]
    actual = {(run["distance_case"], run["lead"], run["burst"]) for run in evidence["runs"]}
    expected = {(geometry["name"], *schedule) for geometry in contract["distances"]
                for schedule in contract["schedules"]}
    runs = [check_run(run, decode, expr, reader_class) for run in evidence["runs"]]
    faults = [fault for run in runs for fault in run["faults"]]
    if len(actual) != len(evidence["runs"]) or (actual != expected and not args.allow_filtered):
        faults.append({"kind": "incomplete-cases", "expected": sorted(expected), "actual": sorted(actual)})
    report = {"scope": "complete independent received climb H0/H1 animation states and inputs; image not rendered",
              "complete_gate": actual == expected, "golden": golden, "runs": runs, "faults": faults,
              "receipts_sha256": hashlib.sha256(args.receipts.read_bytes()).hexdigest(),
              "contract_sha256": hashlib.sha256(contract_path.read_bytes()).hexdigest(),
              "reader_sha256": hashlib.sha256(Path(native.__file__).read_bytes()).hexdigest(),
              "reference_source_sha256": {path: hashlib.sha256((native.REFERENCE / path).read_bytes()).hexdigest()
                                           for path in native.SOURCE_PATHS},
              "runtime_graphs_sha256": hashlib.sha256((args.runtime / "data/game_graphs_174.json.gz").read_bytes()).hexdigest(),
              "runtime_codecs_sha256": hashlib.sha256((args.runtime / "data/statescript_codecs_174.json").read_bytes()).hexdigest()}
    if args.output:
        native.atomic_json(args.output, report)
    print("complete native Genji climb reader:", sum(len(run["checked"]) for run in runs),
          "checkpoints,", len(faults), "faults", "complete" if actual == expected else "diagnostic subset")
    return 1 if faults else 0


if __name__ == "__main__":
    sys.exit(main())
