# Hero regression evidence (104319)

## Declared actors and native presentation follow-up

The [room actor publication fixture](../fixtures/behavior/room-script-actor-publication-v1.json) checks admission independently of combat classifications. For an actual placed actor, require nonempty received chunks, acknowledged checkpoints and the declared presentation root before comparing values. An empty expected-state set agreeing with an empty receiver is not a presentation pass. Preserve the zero-publication RED; keep physical landing/CreateXYZ, StateScript delivery and rendered position as separate results.

The Reinhardt two-peer/two-activation capture and Ana ready/empty-charge, relation and complete ShotRecord-key controls retain native inputs without executing local HUD/model services. User confirmation of the third-person camera establishes only that camera observation. Lateral Hook placement coverage uses the actual NPC yaw and valid caster floor/capsule/eye ray; a real capsule clip can still intervene after the initial ray passed. Keep the separate blocked-shot/clear-angle recovery control, without weakening the free-space pull gate or bypassing terrain. See the fixture links in [BEHAVIOR_CONTRACTS.md](BEHAVIOR_CONTRACTS.md).


## Repeated climb and secondary-fragment regressions

The Genji worker covers two physical climbs with release, look-away, airborne recontact and an actual landing, at two wall distances and three input lead/burst schedules. Observe grounding even while authored controllers are inactive. The ground flag is the native IN_AIR mask, not the jump-latch bit. The independent received H0/H1 reader verifies the exact ACK cursor, payload inputs, bindings and fresh animation counter/time. Associate each received activation with its source VM clock and the measured send/burst delivery window; a later ACK physical frame is not the source frame. Wrong/missing/retained states, counters and stale time must remain negative controls. This proves native inputs, not a rendered climb or complete mantle-path parity.

For Roadhog M2, require two separate presses to consume ammunition and change the same admitted target's health, with decoded input, received health and original spawn/generation. Cover both near contact and far expiry fragmentation: a close-only post-Hook test cannot catch the missing player continuation. Far setup may move the caster to a validated floor/clear ray, but must prove every NPC unchanged. Keep Hook-only and no-Hook controls, and preserve the first far RED on its original source/executable. A lethal second shot must start with a living target and received cumulative health must match the settled value; ambient death or a replacement spawn cannot count as success. Authored projectile lifetime/contact controls complement these integration checks; original-client presentation remains open.

## Natural stationary Hook and fresh-launch delivery

The [natural-worker contract](../fixtures/behavior/hook-natural-worker-v1.json) preserves authored NPC positions and uses real State/UDP scheduling. A case must prove a living admitted original-spawn target, actual decoded Hook commands and ACK, contact damage, approach toward the caster and received victim movement for both casts against no-Hook controls. Natural respawn may replace the wire/generation only when the exact BotSpawn Arc is preserved. Never select an arbitrary substitute or resurrect a target.

A command batch must preserve each input sample; sampling buttons only at datagram send times can drop a short press. The two pure regressions preserve the885..888 press through burst6 and reject the old dropped-input path. Exact caster sectors have no fallback; invalid placement must remain unavailable rather than count as a tested ability. Do not infer legitimate collision from eye line-of-sight alone.

The original-client report stays open after headless passes. Record actual server PID, executable, SHA256 and runtime from the updated launcher log; saved settings do not identify a past process. Launcher replacement checks use real native copies and a headless game surrogate, never the game or CASC. Local evidence: target/reteste-hook-live/VERIFICATION20.json.

## Follow-up to the complete candidate13 run

The preserved44-case run passed41 cases and rejected3 groups: Orisa presentation, Matrix geometry, and the all32 command/control replay. The latter contained actual owner VM stops in Roadhog Hook and Soldier Visor because configured NPC hardpoint queries lacked prepared model frames. Other unsupported recipient sources/opcodes are separately open; an uninterrupted command is not complete kit acceptance.

Orisa native predicted release XYZ intentionally hides an additional impact effect. Check that wire contract separately from physical throw contact, landed actor identity/stability and received device origin. The previous assertion comparing hidden wire XYZ with landing XYZ was obsolete. Matrix can be created hidden and receive its actual world pose later in the movement channel; mesh comparisons must follow decoded creation and movement instead of substituting room physics. Preserve parent/bone distinctions.

The roster recorder now keeps first occurrences of owner diagnostics, the last healthy snapshot clock and structured failure context with hero, slot, input mask, body/generation, health and room frame. Per-hero reports are atomic and stdout contains a short summary. The named hook gate verifies real pulls against a player and a training bot, received victim motion for both peers and weapon recovery. The Tire gate additionally requires a full independent controlled-script reader at the exact ACK cursor. Missing receipts, camera state or bindings fail the gate. These checks remain headless.


An acknowledged command, an active StateScript state or a clean VM does not establish that an ability works. The failures reported after server2ba223fc04 are tracked in [the live regression fixture](../fixtures/behavior/hero-live-regressions-2ba-v1.json); prior smoke results remain transport evidence.

Use these separate evidence layers:

| Layer | Required observation | Does not establish |
| --- | --- | --- |
| Synthetic contract | Production operation, negative control and lifecycle boundary | Authored hero cast or client presentation |
| Authored integration | Decoded real input, ordinary cast, measured effect, control without cast | Client rendering/audio |
| Native consumer | Independent packet reader and the build104319 consumer's actual values/types, all relevant recipients | The rendered image or audible cue |
| Original client | Scenario and server SHA, first-person/observer result, repeat and cleanup | Untested heroes or abilities |

Production integration must start at the input ingress and authored graph. Prefer the room worker for transport acceptance. Lower-level WorldDelivery tests must pass its actual movement records into send_frame; an empty movement vector cannot verify attached-model updates. Decode component sequences and typed owner/observer values instead of assuming that the filter component is first or checking only the acknowledged in-memory snapshot. Moving fixture targets and preparing health/charge before a cast are setup; injecting the effect, manually creating the ultimate device or calling its damage helper is not a cast test.

For damage/healing, retain headroom and compare actual settled health/events with a no-cast scene. Check direct and authored area effects separately. For projectiles, follow creation, airborne velocity, world contact, rebound/stop, effect lifetime and retirement. For model attachment, measure the maximum pose error over the complete active interval; a single closest sample can hide a model left behind. For targeting, account for every room actor and peer, legitimate range/visibility exclusions, retargeting and new body generations. Recast/cooldown, release, expiry, hero change and relevant packet loss belong inside the scenario when they affect the reported failure.

A pinned native consumer can supersede a legacy support limit; record its image hash and offsets, keep the old RED, and replace the expectation with an equally strict check of the actual native result. For example, 104319 weapon aim maps the Null variant to channel0, so an unset aim must produce the sampled-direction projectile rather than be silently dropped. Preserve the first failing report. A corrected fixture prerequisite must be recorded separately from a production fix. Never weaken an assertion to the observed failure. The excluded Doomfist ultimate must remain outside this work.

## Regression gates introduced after the user reports

Keep the following failure checks even when the general workspace is green:

| Report | Required gate |
| --- | --- |
| Buried Mei wall | Independently decode complete received H0 bits, retain the model's animation through the pillar's persistent phase, receive exactly one Destroy and reject later script/movement. A rise state present for one frame is insufficient. |
| Cryo or shield left behind | Use actual WorldDelivery movement output and initial embedded mover; compare every received pose during movement, both casts and retirement with native quantization. |
| Matrix does nothing or only partly heals | Real Q, confirm and weapon inputs; actual health change72→144 and70→140; independent visual/physical panel geometry, level and pitched aim, target before/outside the panel, and the authored10-second expiry. No injected panel. |
| Reflection blocks without returning fire | Check the redirected path toward a different actor, world obstruction, original flight identity, Genji damage/kill credit, hitscan/NPC variants and absorption without impact effects. |
| Invisible or frozen projectile | Check native creation and velocity fields while airborne, world contact, actual authored post-contact movement and final retirement. Keep physical terminal XYZ in authoritative lifetime metadata for original/late aliases. Predicted owner releases use the native hidden position with the delayed-impact counter; ordinary direct-only server copies suppress an additional world-space contact effect, while authored area-impact copies retain their point. Read the actual release record rather than assuming a standalone-position update. No-impact expiry and absorption remain separate controls. |
| Markers disappear on retarget | Enumerate every room body and peer; verify received H0/H1 values/bindings and cast targets through transfers, charged fire and new generations. Missing sight-profile/HUD evidence remains explicit. |
| Reinhardt walk mismatch | Cross eight command batching/lead/loss schedules; decode velocity, current/historical throttle, input age and owner/observer clocks against independent reference packets. Preserve authored slot0 factor0.7 and independent slot12 default1. Stride rendering still requires the client. |
| Tire kill lacks an author | Cast, steer, detonate against a living target, decode actual JAM killer/ultimate loadout and return to the original body. Camera/model/audio and feed pixels remain separate. |

The real Deflect gate also forwards ordinary remote-body creates and movement through egress before checking contact readiness. A missing room admission step cannot be bypassed by marking an actor visible. The authored primary weapon route is asserted before the cast, including both branch links, definition and loadout.

The first RED is retained with its executable/source/runtime hashes. Fixes to test prerequisites (wrong graph/button, stale target generation, insufficient health headroom or omitted movement output) must be identified as harness fixes. Before selecting a target, record the current source and target body generation/health, and require that the control can actually perform the measured operation. Do not resurrect or make targets invulnerable to hide ambient deaths.

A reader used to challenge the writer must have independent reference vectors or native-layout evidence. The movement reader consumes three literal full packets generated from the pinned104319 Python reference, including signed velocity, quantized shield speed and stopped historical input. The Mei reader consumes every received bit using the pinned codec grammar and never derives payload lengths from the Rust encoder or ACK projection. Its preserved old capture must remain RED.

Every required prepared gate is run explicitly even if the default Cargo suite marks it ignored. Missing tests, zero selected tests, timeouts, decoder failures, changes to sources/checkers/runtime or a mixed-revision executable fail the gate. The final package requires the complete named catalog, locked workspace/all-target/release stages and the same release checksum. It cannot be promoted using only the general workspace count.

## Original-client record

For each reported ability, record the immutable server checksum, runtime checksum, map/location, hero, target type, first-person/observer viewpoint, repeated casts and outcome. Check both a normal cast and the relevant failure boundary: contact with a wall, release/recast, expiry, death or hero change. Record image, animation, sound, camera and actual health/credit separately. Keep raw captures private.

All32 hero first picks/switches have a selection gate. This is not a full-kit gate. A hero or ability without an appropriate assertion remains unverified; a smoke command with no error cannot fill that gap. A user report of failure reopens that observation until the same scenario passes in the original client.

## Shared pipeline contracts added after33c retesting

The [climb budget](../fixtures/behavior/statescript-wall-climb-budget-v1.json) survives jump release, wall changes, controller reentry and clones until confirmed ground or a new life. The prepared wall scenario faces the measured plane normal and requires a reachable wall after the finite drive expires. Native92 path speed is not an unconditional vertical drive; the existing798 host movement remains an approximation, not proof of exact retail trajectory.

The [named bone frame](../fixtures/behavior/pet-bone-frame-v1.json) and [relative model volume](../fixtures/behavior/relative-model-frame-volume-v1.json) contracts distinguish physical world coordinates from transmitted bone-local coordinates. Reconstruct the mesh using the received parent entity, BoneGUID, local pose and native composition. Equal entity origins do not establish equal rendered geometry. The Reinhardt gate requires a private original104319 mesh via --barrier-model; never commit that mesh.

The [persistent message lifecycle](../fixtures/behavior/script-persistent-message-v1.json) uses immutable room snapshots and authenticated deferred intents. Late recipients, scalar parameters, a running Wait, retarget, End, source replacement and cleanup need explicit checks. Unsupported receiver modes, compiled filters and namespaces without a declared generation service retain their existing path; do not assign them guessed identities. New internal VM variants must project through the existing native message/send payload families.

The [NPC throttle contract](../fixtures/behavior/npc-authored-throttle-v1.json) covers patrol, brake slide and AI navigation, with physical impulses/forced motion as controls. Blizzard acceptance also requires measured cold before the threshold, a healthy frozen script, suppressed active movement/fire, an unaffected ally and recovery after expiry. Choose the observation window from the authored progression and retained receipts; a short recording ending below threshold cannot establish a freeze failure.

Marker and Matrix comparisons use the exact acknowledged body generation and H0/H1 cursor. The full independent reference reader must consume every captured chunk, including globals and foreign bindings, and reject truncations. Comparing an older acknowledged snapshot with a newer received chunk is a harness error. These checks still leave rendering and audio to the original client.

## Reusable runner

[scripts/verify_hero_regressions.py](../scripts/verify_hero_regressions.py) runs the current explicit gates against a compiled Rust test executable. It starts no game client. Use --list-cases to inspect the catalog and --source-fingerprint before and after compilation. Compile with the pinned Rust1.85 toolchain and locked dependencies:

    cargo test --locked --lib -p orpheus --no-run

Only after a successful build with unchanged sources, create a local build record containing exit_code=0, source_sha256 from the fingerprint, test_binary_sha256 from the resulting executable and the actual compile command/toolchain. Keep the log and record under target. Interrupted builds or stale executables cannot supply this record.

Example invocation after creating that record:

    python scripts/verify_hero_regressions.py --test-binary target/reteste-2ba/diagnostics9.exe --build-record target/reteste-2ba/diagnostics9.build.json --runtime target/reteste-2ba/runtime6 --barrier-model path/to/private104319/receiver-model-space.json --output target/reteste-2ba/regressions9

The runner requires exactly one compiled test for each selected case, executes it by full name including ignored prepared tests, verifies exactly one passed/zero ignored and preserves individual logs and generated evidence. It verifies the runtime manifest, records test-binary/runtime/runner/checker checksums and rejects source drift against the build record. The mei-ice case additionally runs the independent tagged-value golden, full H0 decoder and persistent-model lifetime contract; a Rust pass alone cannot satisfy that case. A changed source, executable or runtime invalidates the run. Use --case to select named gates. --repeat uses separate processes; it does not substitute for repeated casts within a scene.

The results explicitly retain their evidence layer and mark original-client rendering/audio unverified. Passing every catalog case cannot close the remaining abilities of all32heroes. Record each untested or failing case as open, and connect hero cases to the shared operation being corrected.
