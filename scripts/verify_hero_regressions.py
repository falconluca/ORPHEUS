#!/usr/bin/env python3
"""Run explicit headless hero regressions against an identified compiled test binary.

Never starts the game client. A pass describes only the named test's evidence layer.
"""
from __future__ import annotations
import argparse
import datetime as dt
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
CASES = {
    "sombra-recall": ("prepared_translocator_recall_repeats_across_surfaces_and_input_delivery", "input/11 recall and post-teleport weapon scenarios"),
    "chain-hook": ("prepared_chain_hook_pulls_player_and_training_bot_and_releases_weapon", "actual hook/player and NPC pull/owner and observer movement/post-pull weapon"),
    "orisa-presentation": ("prepared_orisa_supercharger_and_weapon_pose_diagnostics", "input/native throw and device placement/firing release"),
    "orisa-barrier": ("prepared_orisa_grounded_barrier_reaches_owner_and_blocks_enemy_fire", "input/contact/barrier create and interceptor"),
    "orisa-halt": ("prepared_orisa_halt_freezes_its_orb_then_pulls_only_the_enemy", "input/orb motion/second press/enemy and ally controls"),
    "orisa-boost": ("prepared_supercharger_boosts_an_allied_recipient_only_while_its_device_aura_applies", "authored cast/controlled damage/aura enter, exit, return and destroy"),
    "native-motion": ("prepared_native_projectile_corrections_preserve_airborne_motion", "input/physics/native packets"),
    "mei-blizzard": ("prepared_mei_blizzard_applies_its_field_after_real_input_and_contact", "input/collision/authored damage"),
    "genji-climb": ("prepared_genji_climb_input_moves_and_drives_native_animation_inputs", "input/movement/native animation inputs"),
    "genji-deflect-cast": ("prepared_genji_deflect_input_redirects_an_enemy_orb_to_a_third_target", "input/authored Genji E/enemy orb/third-target damage and killer credit"),
    "deflect-projectile": ("deflect_projectile_continues_toward_aimed_third_actor_with_deflector_credit", "synthetic room mechanics/credit"),
    "deflect-wall": ("deflect_projectile_continues_until_a_wall_and_cannot_damage_through_it", "synthetic room mechanics/occlusion"),
    "projectile-absorption": ("projectile_absorption_ends_token_without_damage_splash_status_or_impact_spawn", "synthetic room absorption/no blast/status/spawn"),
    "deflect-npc": ("deflect_npc_projectile_uses_the_same_aimed_trajectory_and_wall_limit", "synthetic NPC flight/third-target/occlusion"),
    "authored-impact-fx": ("prepared_authored_projectile_releases_preserve_native_predicted_impact_contract", "actual ordinary/charged/explosive input and decoded owner release controls"),
    "predicted-impact-fx": ("predicted_owner_release_does_not_replay_extra_impact_fx_at_world_coordinates", "independent104319 owner release/no extra native world-space effect"),
    "matrix-lethal-feed": ("prepared_matrix_lethal_keeps_weapon_and_native_boost_feed_fields", "actual lethal input/weapon and native amplification feed fields"),
    "blizzard-freeze": ("prepared_blizzard_real_cast_accumulates_cold_and_freezes_recipient", "actual Q/cold accumulation/recipient freeze and noQ/ally controls"),
    "npc-throttle": ("npc_walk_paths_obey_authored_throttles_and_resume_after_retirement", "NPC patrol/slide/AI input modifiers and expiry; forced-motion controls"),
    "blizzard-recovery": ("prepared_blizzard_freeze_suppresses_active_npc_inputs_and_recovers_after_expiry", "actual Q/moving and firing enemy/freeze/input suppression/expiry recovery"),
    "terminal-position": ("terminal_projectile_position_survives_late_aliases_and_reliable_release", "physical terminal XYZ metadata/native predicted release/late aliases/idempotence/no-impact"),
    "motion-wire": ("moving_corrections_supply_native_velocity_while_stopped_states_keep_blank_baseline", "synthetic native104319 motion consumer layout"),
    "junkrat-tire": ("prepared_rip_tire_steers_detonates_and_returns_to_live_junkrat", "input/control/cast damage/native killer attribution"),
    "deflect-hitscan": ("deflect_hitscan_resolves_the_aimed_third_actor_and_obeys_walls", "synthetic room mechanics/occlusion"),
    "model-animation": ("room_pet_native_animation_hold_requires_an_authored_model_component", "synthetic native model lifecycle/capability and player-default control"),
    "roster-selection": ("prepared_all_32_first_picks_and_switches_reach_possession", "32-hero selection/possession/retirement; transport only"),
    "roster-commands": ("prepared_all_32_hero_ability_effects", "32-hero authored command/control execution smoke; Doom ultimate excluded; not full-kit acceptance"),
    "aim-channels": ("posed_single_projectiles_use_the_supported_aim_configurations", "synthetic aim resolution/current controller and unresolved controls"),
    "move-overlap": ("persistent_move_to_leaves_overlapped_floor_but_keeps_the_nearest_wall_and_ceiling", "synthetic native radius/overlap/nearest obstacle/arrival and abort"),
    "move-arrival": ("persistent_move_to_travels_with_native_radius_and_reports_arrival_or_blockage", "synthetic persistent actor/native radius/arrival and blocked lifecycle"),
    "move-expiry": ("persistent_move_to_expiry_retires_motion_and_never_fabricates_arrival", "synthetic persistent actor/expiry and cancellation"),
    "body-hardpoint": ("body_world_hardpoint_provider_preserves_selected_frame_and_body_yaw", "synthetic selected model/pose/native provider"),
    "rein-locomotion": ("prepared_reinhardt_locomotion_received_inputs_keep_command_and_room_clocks", "input/8 schedules/owner and observer velocity, throttle and clock coherence"),
    "movement-reader": ("independently_pinned_movement_packets_decode_velocity_and_input_history", "independent native/Python104319 movement golden packets"),
    "rein-bone-frame": ("prepared_reinhardt_shield_native_bone_frame_matches_owner_and_observer_geometry", "actual owner/observer bone8C/local frame and rendered mesh composition"),
    "rein-cycle": ("prepared_reinhardt_shield_owner_and_observer_raise_release_and_raise_again", "input/owner and observer/authored shield placement/recast"),
    "model-volume": ("relative_model_wire_frame_tracks_animated_volume_instead_of_physical_roots", "independent received model-local pose/animated volume and wrong-frame controls"),
    "participant-query": ("room_participant_binding_distinguishes_real_participant_pve_absence_and_unknown", "actual participant bindings/absence/unknown/retired controls"),
    "pet-bone": ("room_pet_relative_model_pose_defaults_zero_offset_and_publishes_bone_motion", "synthetic production caller/model transform"),
    "pet-creation": ("body_world_pet_creation_preserves_authored_attachment_coordinates", "synthetic production caller/authored position"),
    "pet-mover": ("native_mover_template_embeds_creation_pose_without_promoting_summon_control", "synthetic template/native creation layout"),
    "mei-ice": ("prepared_mei_ice_wall_preview_and_cryo_shell_are_distinct", "authored cast/native pose and lifetime inputs"),
    "matrix-amount": ("prepared_matrix_cast_amplifies_primary_and_secondary_through_production_ingress", "input/actual damage and healing"),
    "matrix-geometry": ("prepared_matrix_cast_checks_orientation_height_and_non_crossing_controls", "input/geometry/no-cast controls"),
    "support-markers": ("prepared_support_marker_consumers_cover_all_room_bodies_and_hero_swaps", "input/all-actor native eligibility/transfer"),
}
CHECKERS = [
    ROOT / "scripts/hero_regressions/wall_wire_reader.py",
    ROOT / "scripts/hero_regressions/check_wall_wire_contract.py",
    ROOT / "scripts/hero_regressions/marker_wire_reader.py",
    *[ROOT / "ORPHEUS-main/src/ow174/game" / name for name in (
        "script/decode.py", "script/codecs.py", "script/graph.py",
        "script/expr.py", "bits.py")],
    ROOT / "scripts/hero_regressions/tire_wire_reader.py",
]
SUMMARY = re.compile(r"test result: ok[.] (\d+) passed; (\d+) failed; (\d+) ignored;")

def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()

def runtime_fingerprint(runtime: Path) -> dict[str, str]:
    return {path.relative_to(runtime).as_posix(): sha256(path)
            for path in sorted(runtime.rglob("*")) if path.is_file()}


def independent_checks(case: str, runtime: Path, evidence: Path, log: Path,
                       env: dict[str, str], timeout: int) -> list[dict]:
    if case in ("support-markers", "matrix-lethal-feed", "junkrat-tire"):
        tire = case == "junkrat-tire"
        filename = ("tire-controlled-native-inputs.json" if tire else
                    "support-marker-native-inputs.json" if case == "support-markers" else
                    "matrix-death-native-inputs.json")
        reader = ROOT / "scripts/hero_regressions/tire_wire_reader.py" if tire else CHECKERS[2]
        output = "tire-native-inputs-independent.json" if tire else "native-inputs-independent.json"
        command = [sys.executable, str(reader), "--runtime", str(runtime),
                   "--receipts", str(evidence / filename),
                   "--output", str(evidence / output), "--self-test"]
        with log.open("ab") as stream:
            stream.write(b"\nIndependent full native script reader\n")
            stream.flush()
            try:
                run = subprocess.run(command, stdout=stream, stderr=subprocess.STDOUT,
                                     env=env, timeout=timeout,
                                     creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
                code = run.returncode
            except subprocess.TimeoutExpired:
                code = None
        return [{"name": "tire-inputs-independent" if tire else "native-inputs-independent", "exit_code": code,
                 "status": "passed" if code == 0 else "failed"}]
    if case != "mei-ice":
        return []
    reader, checker = CHECKERS[:2]
    receipts = evidence / "mei-wall-wire-receipts.json"
    decoded = evidence / "mei-wall-independent-decoded.json"
    contract = evidence / "mei-wall-wire-contract.json"
    commands = [
        ("wall-reader-golden", [sys.executable, str(reader), "--self-test"]),
        ("wall-independent-decode", [sys.executable, str(reader), "--runtime", str(runtime),
                                     "--receipts", str(receipts), "--output", str(decoded)]),
        ("wall-model-lifetime", [sys.executable, str(checker), "--decoded", str(decoded),
                                 "--receipts", str(receipts), "--output", str(contract)]),
    ]
    results = []
    for name, command in commands:
        with log.open("ab") as stream:
            stream.write(f"\nIndependent check: {name}\n".encode())
            stream.flush()
            try:
                run = subprocess.run(command, stdout=stream, stderr=subprocess.STDOUT,
                                     env=env, timeout=timeout,
                                     creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
                code = run.returncode
            except subprocess.TimeoutExpired:
                code = None
        results.append({"name": name, "exit_code": code,
                        "status": "passed" if code == 0 else "failed"})
        if code != 0:
            break
    return results


def source_inputs() -> list[Path]:
    return sorted({path for path in ROOT.joinpath("rust").rglob("*")
                    if path.is_file() and path.suffix in (".rs", ".toml", ".json", ".lua")} |
                   set(ROOT.joinpath("fixtures/behavior").rglob("*.json")) |
                   {ROOT / name for name in ("Cargo.toml", "Cargo.lock", "build.rs") if (ROOT / name).exists()})
def source_fingerprint() -> str:
    h = hashlib.sha256()
    for path in source_inputs():
        h.update(path.relative_to(ROOT).as_posix().encode())
        h.update(b"\0")
        h.update(bytes.fromhex(sha256(path)))
    return h.hexdigest()

def atomic_json(path: Path, value: object) -> None:
    temporary = path.with_suffix(path.suffix + ".tmp")
    with temporary.open("w", encoding="utf-8", newline="\n") as f:
        json.dump(value, f, ensure_ascii=False, indent=2)
        f.write("\n")
        f.flush()
        os.fsync(f.fileno())
    os.replace(temporary, path)
    with path.open("r+b") as f:
        os.fsync(f.fileno())

def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--list-cases", action="store_true")
    parser.add_argument("--source-fingerprint", action="store_true")
    parser.add_argument("--test-binary", type=Path)
    parser.add_argument("--build-record", type=Path,
                        help="Successful compile record with test_binary_sha256 and source_sha256.")
    parser.add_argument("--runtime", type=Path)
    parser.add_argument("--barrier-model", type=Path, help="Private pinned104319 receiver mesh for rein-bone-frame.")
    parser.add_argument("--output", type=Path, help="New empty directory for this run.")
    parser.add_argument("--case", choices=CASES, action="append", dest="cases")
    parser.add_argument("--repeat", type=int, default=1,
                        help="Separate process repetitions; does not replace an in-scene recast test.")
    parser.add_argument("--timeout", type=int, default=600)
    args = parser.parse_args()
    if args.source_fingerprint:
        print(source_fingerprint())
        return 0
    if args.list_cases:
        for key, (test, layer) in CASES.items():
            print(f"{key}: {test} [{layer}]")
        return 0
    if any(getattr(args, key) is None for key in ("test_binary", "build_record", "runtime", "output")):
        parser.error("--test-binary, --build-record, --runtime and --output are required")
    if args.repeat < 1 or args.timeout < 10:
        parser.error("repeat must be positive and timeout at least 10 seconds")
    binary, runtime, output = args.test_binary.resolve(), args.runtime.resolve(), args.output.resolve()
    build_record = json.loads(args.build_record.read_text(encoding="utf-8-sig"))
    source_before = source_fingerprint()
    binary_hash = sha256(binary)
    if build_record.get("exit_code") != 0:
        parser.error("build record does not establish successful compilation")
    if build_record.get("test_binary_sha256") != binary_hash:
        parser.error("test executable differs from the successful compile record")
    if build_record.get("source_sha256") != source_before:
        parser.error("source differs from the compiled snapshot; compile again")
    if not (runtime / "data/game_schemas_174.json").is_file():
        parser.error("runtime lacks prepared 104319 schemas")
    if output.exists() and any(output.iterdir()):
        parser.error("output directory must be empty; preserve earlier evidence")
    output.mkdir(parents=True, exist_ok=True)
    executable = output / ("tests.exe" if os.name == "nt" else "tests")
    shutil.copy2(binary, executable)
    flags = subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0
    listing = subprocess.run([str(executable), "--list"], capture_output=True, text=True,
                             encoding="utf-8", errors="replace", timeout=30, creationflags=flags)
    if listing.returncode != 0:
        parser.error("compiled test listing failed")
    available = [line[:-6] for line in listing.stdout.splitlines() if line.endswith(": test")]
    selected = list(dict.fromkeys(args.cases or CASES))
    supplemental = {}
    barrier_model = args.barrier_model
    if "rein-bone-frame" in selected:
        if barrier_model is None:
            parser.error("rein-bone-frame requires --barrier-model; preserve original private mesh")
        barrier_model = barrier_model.resolve()
        if not barrier_model.is_file():
            parser.error("private barrier model is missing")
        supplemental["barrier_model"] = {"path": str(barrier_model), "sha256": sha256(barrier_model)}
    resolved = {}
    for key in selected:
        matches = [test for test in available if test.rsplit("::", 1)[-1] == CASES[key][0]]
        if len(matches) != 1:
            parser.error(f"{key}: requires exactly one compiled test, found {len(matches)}")
        resolved[key] = matches[0]
    runtime_hashes = runtime_fingerprint(runtime)
    manifest = json.loads((runtime / "manifest.json").read_text(encoding="utf-8-sig"))
    expected_runtime = manifest.get("sha256", {})
    if not expected_runtime or any(runtime_hashes.get(name) != digest
                                   for name, digest in expected_runtime.items()):
        parser.error("prepared runtime differs from its manifest")
    if any(not path.is_file() for path in CHECKERS):
        parser.error("independent native consumer checkers are missing")
    checker_hashes = {path.relative_to(ROOT).as_posix(): sha256(path) for path in CHECKERS}
    report = {
        "target_build": 104319,
        "started_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "test_binary_sha256": binary_hash,
        "runner_sha256": sha256(Path(__file__).resolve()),
        "independent_checkers_sha256": checker_hashes,
        "source_sha256": source_before,
        "supplemental_inputs_sha256": supplemental,
        "build_record": build_record,
        "runtime_sha256": runtime_hashes,
        "original_client_acceptance": "unverified; render/audio require original-client observation",
        "results": [],
    }
    atomic_json(output / "results.json", report)
    env = os.environ.copy()
    env["PYTHONUTF8"] = "1"
    if barrier_model is not None:
        env["ORPHEUS_BARRIER_MODEL"] = str(barrier_model.resolve())
    env["ORPHEUS_RUNTIME_DIR"] = str(runtime)
    env["ORPHEUS_INPUT_CAPTURE_DIR"] = str(output / "private-input-captures")
    for key in selected:
        for iteration in range(1, args.repeat + 1):
            name = f"{key}-{iteration}"
            evidence = output / name
            evidence.mkdir()
            env["ORPHEUS_ABILITY_REPORT_DIR"] = str(evidence)
            for key_to_clear in ("ORPHEUS_MATRIX_CASE", "ORPHEUS_TRIAL_SHIFT",
                                 "ORPHEUS_TRIAL_MELEE_DISTANCE", "ORPHEUS_TRIAL_TRACE", "ORPHEUS_TRIAL_VARS"):
                env.pop(key_to_clear, None)
            log = output / f"{name}.log"
            try:
                with log.open("wb") as stream:
                    run = subprocess.run([str(executable), "--exact", resolved[key],
                                          "--include-ignored", "--nocapture", "--test-threads=1"],
                                         stdout=stream, stderr=subprocess.STDOUT, env=env,
                                         timeout=args.timeout, creationflags=flags)
                code = run.returncode
                status = "passed" if code == 0 else "failed"
            except subprocess.TimeoutExpired:
                code, status = None, "timeout"
            text = log.read_text(encoding="utf-8", errors="replace")
            match = SUMMARY.search(text)
            if status == "passed" and (match is None or match.groups() != ("1", "0", "0")):
                status = "invalid-test-count"
            native = independent_checks(key, runtime, evidence, log, env, args.timeout) if status == "passed" else []
            if any(check["status"] != "passed" for check in native):
                status = "failed-native-contract"
            row = {"case": key, "iteration": iteration, "test": resolved[key],
                   "independent_checks": native,
                   "layer": CASES[key][1], "status": status, "exit_code": code,
                   "log": log.name, "log_sha256": sha256(log)}
            report["results"].append(row)
            atomic_json(output / "results.json", report)
            print(f"{key} {iteration}: {status}", flush=True)
    report["source_unchanged"] = source_fingerprint() == source_before
    report["binary_unchanged"] = sha256(executable) == binary_hash
    report["runtime_unchanged"] = runtime_fingerprint(runtime) == runtime_hashes
    report["runner_unchanged"] = sha256(Path(__file__).resolve()) == report["runner_sha256"]
    report["checkers_unchanged"] = all(path.is_file() and sha256(path) == checker_hashes[path.relative_to(ROOT).as_posix()]
                                       for path in CHECKERS)
    report["supplemental_inputs_unchanged"] = all(
        Path(row["path"]).is_file() and sha256(Path(row["path"])) == row["sha256"]
        for row in supplemental.values())
    report["passed"] = all(row["status"] == "passed" for row in report["results"]) and all(
        report[key] for key in ("source_unchanged", "binary_unchanged", "runtime_unchanged",
                               "runner_unchanged", "checkers_unchanged", "supplemental_inputs_unchanged"))
    report["completed_utc"] = dt.datetime.now(dt.timezone.utc).isoformat()
    atomic_json(output / "results.json", report)
    return 0 if report["passed"] else 1

if __name__ == "__main__":
    sys.exit(main())
