# Changelog

This log records tested changes and their acceptance status. Entries are grouped by date until a version is explicitly released.

## Unreleased

- Send an ordinary player voice notice when an authored ultimate action raises a criterion listed in the local voice catalog. The catalog extractor accepts a JSON array of verified ultimate criterion GUIDs.

### 2026-11-21

- Add portable Linux Proton runtime resolution (`ow174.launcher.proton`) and explicit handle-bound Wine relay injection (`BoundProcess` in `ow174.launcher.inject` and `ow174.launcher.proton_inject`). `resolve_proton_runtime` reads `WINEPREFIX`, `STEAM_COMPAT_TOOL_PATHS` (disambiguated via `/proc/<pid>/maps`), and Wine sync flags (`WINEFSYNC`, `WINEESYNC`, `WINE_NTSYNC`, `PROTON_ENABLE_NTSYNC`, `WINEFUTEX2`) from `--runtime-pid` and fails closed on ambiguity or invalid values. Injection requires explicit `--win-pid`, `--creation-time`, and `--game-exe` (from `--list`) rather than claiming automatic Linux-to-Windows PID matching, and `BoundProcess` retains a single Windows process handle across identity verification, module snapshots, `LoadLibraryW` injection, and exported `worker()` startup without re-opening by PID. Verified with synthetic unit tests, real Windows embeddable Python `-I` helper invocation, an isolated A->B process-replacement check under Proton 10.0 and Proton 11.0, and live Overwatch `1.74.0.0.104319` (`enUS`) client login to the main menu under Proton 10.0, Proton 11.0, Proton Experimental, and Proton Hotfix (`relays=1`, `err=0`).

#### Custom objective modes

- Run a full single round of Assault and Hybrid, from assembly and setup through capture, overtime, and results. Restore the native objective HUD, world waypoints, and spawn progression, including the transition from point A to the payload in Hybrid.
- Restore multi-round Control with authored submaps, capture and scoring overrides, fixed-point selection, a configurable score to win, spawn-room healing, and the native round and match presentation.
- Apply the custom payload speed setting, follow authored route stops and automatic passages, and update gate collision and rubble as the cart advances. Preserve the map-loading spawn entities and update the active hero-selection spawn lists as checkpoints change.
- Refresh the reached checkpoint markers after an acknowledged team change without affecting other players. Verified on Gibraltar with the original 104319 client.
- Restore team-relative match announcements, countdowns, and objective audio. Show tenths on objective clocks for the last ten seconds.

### 2026-11-20

#### Custom Escort

- Restore the full single-round Escort flow from assembly and setup through payload movement, checkpoints, overtime, and results.
- Restore the native Escort progress HUD. The mode creates the objective HUD once and synchronizes the cart's route, checkpoint markers, current distance, and phase. Verified the progress bar, cart icon, and route markers on Gibraltar in the original 104319 client.
- Synchronize the nearby attackers and defenders and the cart's direction for the pusher count, contest state, and movement arrows. Encrypted loopback covers these values. Original-client checks for the count, arrows, and final gate poses are pending. Health-pack pickup, multi-round play, and stored-state replay remain open.

### 2026-11-19

#### Private custom games

- Restore build 104319 private room creation, map previews, multipart preset saves, team and room names, slot changes, match handoff and return. Preserve the Total Mayhem preset after a save. Prepare Capture the Flag, Team Deathmatch, Deathmatch and Bounty Hunter handoff, including shared arena spawns and correct free-for-all roster encoding.
- Enable in-match lobby controls for renames, team and spectator changes, next-match settings, return and restart. Honor the immediate, full-room and manual start policies. Keep the native waiting and assembly prompts, support confirming and changing heroes during assembly, and reset the old hero and pick on team change. Preserve the localized loading and first-round objective titles.
- Show the player's localized communication-wheel chat on their controller in Deathmatch and Bounty Hunter.
- Run a single Escort round with setup, cart movement and collision, checkpoint progress, overtime and results. Load Escort objectives, health-pack placements and eligible scenery using catalogs generated from local 104319 data.
- Fix Escort spawn-room logic. Select respawns using the current checkpoint and update doors, collision, and team-specific barriers as the round advances. Keep players supported by the moving payload and synchronize its segment and overall progress to the client.
- The original client verified basic private room and map loading, team and spectator transitions, in-match room controls, and returning and restarting. Remaining checks include preset subtitles, assembly prompts, free-for-all chat styling, and multi-client spectating. Shared rooms and Workshop execution remain open.

### 2026-11-18

- Mirror the synthetic [owner-first-command-anchor-v1](fixtures/behavior/owner-first-command-anchor-v1.json) contract in `tests/public/test_behavior_contracts.py` against `CommandQueue.before_limit`, keeping Python and Rust first-command admission aligned across fresh body scripts and existing input history.

- Stop floor-following Practice Range bot patrols for the next tick when a live victim PlayScript requests a channel-0 velocity reset (`STU_FF3471E9` magnitude 0), ignoring stale, replaced, or dead recipients, and add the synthetic [patrol-victim-velocity-v1](fixtures/behavior/patrol-victim-velocity-v1.json) contract (#37). Upward launch impulse and original-client verification remain open.

- Preserve optional StateScript names and event metadata when preparing a local runtime pack. ORPHEUS-generated JSON tables and manifests now use LF on Windows and Linux. Generated graph bundles omit the host OS, filename and timestamp from their identifying metadata.
- Add a loopback Practice Range benchmark for 1, 2, 4 or 8 simulated players. Record per-tick CPU and wall times, skipped simulation frames and which offered inputs the server actually accepted. The [worker performance report](docs/PERFORMANCE.md) records six eight-second windows on Windows, including independent one- and two-player repeats.

- Rotate spawn probes in the request's horizontal frame. Zero-width sectors stay on their axis, and the closed cone, floor and wall checks have a synthetic cross-platform fixture. Retail NPC spawn placement remains unverified.
- When generating gameplay graphs from local XML, include the selected maps' spawner body definitions, AI associations and placed script roots. On a local 104319 Practice Range pack this gave all 15 training bots their body scripts and delivered their nameplate presenters on first spawn and respawn. Visible overhead health bars still require original-client verification.

- Add a prepared-runtime test runner with private logs, manifest fingerprints, platform-specific failure baselines and a limit on skipped tests.
- Restore nine entity lifecycle tests that stopped before their assertions when the test match lacked the optional scene host. The prepared suite now checks create acknowledgements, retries and entity ID reuse with an ordinary match's initial scene-host state.
- StateScript queries and the remix event catalog test now read metadata from the selected runtime pack. The StateScript query cache distinguishes packs, and test discovery can list query tests before loading their index.
- Check the gallery NPC additions in the login and live hero catalogs while preserving the historical message digests and ordering for all five lobby profiles.
- Restore prepared Deadeye aim and cleanup checks by verifying the registered effect instance. Exercise objective messages on the listener attached by body startup. The checks detect an effect left alive after target exit and duplicate objective delivery.
- Verify both Sprint movement modifiers and their operands across runtime packs that serialize the same object fields in different orders.
- Verify Doomfist's recorded jump and Slam commands on a ledge and above continuous ground. Replay checks the movement sample and the ability phase selected by each terrain.
- Document the November 19 default branch change to `rust` and how contributors can continue opening Python pull requests against `main`.
- Add a tag-specific verification form and a revision-pinned Soldier parity matrix. Record the kill-feed and combat HUD observations separately in the Python status notes.

- Clarify which branch to use for Python playtests and Rust migration. The status and contract guides now link the completed cross-language coverage work and distinguish earlier client observations from the next playtest.

- Send the four equipped spray slots in the controller possession update and clear empty slots on hero switch. When the server receives a confirmed spray, use the command pose associated with the first packet and apply the original 104319 eye spring offset. Reuse that frame through reliable retries and fall back to the current pose if the history entry is unavailable.
- Spray placement can still drift after abilities that cause the client prediction and the server movement simulation to diverge, including Echo's Flight, Pharah's Jump Jet, Sigma's Gravitic Flux and Mercy's Valkyrie. Fixing that drift requires closer agreement between the two movement simulations.

### 2026-11-17

#### Ported StateScript shared behavior contracts to main

- Copied the 20 compatible synthetic behavior fixtures from `rust` into `fixtures/behavior/` and ported the 19 matching `scripts/check_*_contract.py` checks into `tests/public/test_statescript_vm_contracts.py`, `tests/public/test_statescript_entity_contracts.py`, and `tests/public/test_statescript_combat_contracts.py` (with `ORPHEUS_BEHAVIOR_FIXTURES` support and no `ORPHEUS_RUNTIME_DIR` dependency).
- Left `check_body_field_contract.py` and `check_spatial_owner_absence_contract.py` out of this batch because they depend on unmerged Draft #32 methods (`STU_00707E1E` / `declare_spatial_binding_owner_absent`).
- Passed Ruff, 974 public Python tests (`skipped=3` on Linux: `test_npc_hotkeys.test_stop_key_is_captured_while_lobby_dispatch_is_busy` plus 2 Rust-only adapter boundary subtests in `test_flashbang_entry_guard_contract`), and `python -S` contract checks against both local and `rust` fixture directories.

#### Custom-game emote weapons

- Keep Mercy’s staff equipped during and after emotes in solo Hybrid. The 104319 pistol graph can set the combat default in that mode. Emotes check available slots from the first slot, and the weapon manager carries the equipped slot into normal play. The requested combat default still applies for startup or when no valid weapon is equipped.
- Checked the local Match Protocol for equipped emotes and package loading. The weapon branch was traced in the extracted 104319 graphs. The owner-frame regression covers Relax (including its stand-up animation), Flurry and Caduceus in Practice Range and solo Hybrid, followed by a manual switch to the pistol. Original-client visual acceptance of the custom-game fix is pending.
- Passed Ruff, 956 public Python tests, six JavaScript tests, 125 focused runtime tests and the runtime preflight.

### 2026-11-16

#### A failing match command answers one line, not a traceback

- A raising match command used to escape the handler, and the connection's traceback reply
  arrived unsplittable: a chat frame longer than the channel's slice carries no control bytes,
  the lobby channel dies from that point on, and every later command looks like it did nothing
  (learned live from a `.body` probe). The dispatch now answers one log line on failure, and
  every private reply is capped at 200 characters at the single `_private_reply` funnel.

#### Training Bot death frames survive the reliable-record loss

- A bot's death pulse now goes out as a full body frame until its feed instance reaches the
  acknowledged base. The memory sampler in the kill-feed note shows a delta is dropped whenever
  its datagram carries any reliable record, the datagram is acknowledged, and the pump then
  refuses every later delta for that body; e3c05af keeps the first death chunk out of a
  messages datagram, but each re-kill draws that lottery again. A full frame has first frame 0
  and always passes the pump — the only form that drew the line at every kill in those runs.
  Seen on the original client (Aksuma's stand, 2026-11-16): kills of spawner-made-again bodies
  drew no line before and draw one after, ring and nameplate intact.

#### Communication and equipped voice wheels

- Resolve stock callouts through the speaker's hero and skin voice set and send them to the speaker and teammates. Play Need Healing on both the untargeted marker path and the aimed text-only fallback while preserving authored directed cues.
- Resolve equipped lines from the saved loadout when the client cannot resolve the effect locally. Known effects send one reliable voice notice. Missing mappings use the authored client pulse.
- Generate the optional voice tables from a local 104319 installation. The extractor resolved 1,043 voice unlocks across 139 distinct effects. The original client reported Mercy's equipped line 7E05. The local tester confirmed Hello, Thanks and Need Healing.
- Passed Ruff, 921 public Python tests, six dashboard tests and 54 prepared-runtime communication and voice tests. The runtime checks use the shared synthetic voice contract and the candidate's locally generated voice catalog.

#### Communication-wheel emotes

- Carry the authored 004B camera distance, offset and bone through to the 023A owner frame. Apply the emote's authored angle lock until its state ends. Regenerated the local D.Va target-tag table with the mech and pilot definitions.
- The crash assertion identified component 65 as absent from Mercy's body. A read-only sample of a subsequent 104319 Practice Range match found component 65 on the player controller. Equipped unlocks now travel with the controller's possession update, including zeroes to clear stale slots on hero change. The body create retains its original component set.
- Passed 78 communication-wheel, world and StateScript codec tests. After a local restart, the original client entered Practice Range and switched among Mercy, Widowmaker, Brigitte and Moira without another crash report. The user confirmed that Mercy's emote animation played, and reported that some emotes displayed the pistol where the staff was expected.
- Check the body default first in the weapon manager's emote/death branch. Mercy's staff stays selected in the owner stream during Relax, including when she stands, and during Flurry and Caduceus. Ordinary weapon cycling still selects the pistol after cleanup. Passed 123 communication-wheel, world, StateScript codec and projectile tests, plus offline replays with the prepared 104319 animation durations. After the local restart, the user confirmed the correct weapon model in the original client for 「放松」 and 「权舞风起」 in Practice Range.
- Restored the six missing emote tables in the local build-104319 runtime. Verified positive animation durations for all 292 equipped blend-tree and alias pairs across the default, intro and exit categories.
- Replayed confirmed wheel selections through the production message handler and decoded the owner updates. Soldier: 76's Heroic completed at its authored duration. Take a Knee held the active state past the loop clip length and sent its exit and cleanup after primary fire. All 44 communication-wheel tests passed. The local server restarted and its lobby, game and dashboard endpoints are ready. The user confirmed the corrected third-person camera placement in the original client.
- The source-only publication branch passed Ruff, 921 public Python tests, six JavaScript tests, runtime preflight and a headless lobby, Battle.net RPC, game UDP and dashboard smoke test. Practice Range prepared collision and 15 bots from external runtime data.
- Known limitation: displacement-driven emotes can move incorrectly. Follow-up examples are Doomfist (「有胆就来」), Bastion (「行尸走械」), and Mei (「僵尸跳」).

### 2026-11-15

#### Owner slows while charging

- When a bound Stack's value reads its own variable, send the variable with
  the value below the lowest such Stack, not the resolved value. The client
  stores the sent value as the variable's base and evaluates each bound
  Stack over it with its own copy of the state (client RVAs A0D2C0,
  1BA78A0, 1BA70B0). The owner slow Stacks all have the form
  `#23184 + x`, so the slow was added twice: Rocket Punch's charge (`0D06`
  state 77, 0.5) became 1.0 and Doomfist could not walk while charging. In
  build 104319, 15 owner slow Stacks have this form, among them Reaper's,
  Reinhardt's, Mercy's, Roadhog's, Cassidy's, Brigitte's and Sigma's.
  Stacks that replace the value, message receivers and ability pushes still
  send the resolved value.
- Add unit tests for the sent value and a prepared 104319 regression for
  the charge slow's snapshot.
- Passed Ruff, the public Python and dashboard tests and `git diff --check`.
  The prepared runtime suite fails the same modules as on `6bb305e9`, from
  missing local data.
- Original client on the Practice Range: Doomfist walks while charging, at
  2.7 to 2.8 m/s on the server (half the 5.5 m/s walk) with no
  corrections. A minimum punch still dashes about 6.5 m and a full one about
  20 m.

#### Own body spawn under the floor

- Put the own body's create movement state 18 frames past the packet frame
  (`match.CREATE_LEAD`), not at the create's tick. At the create's tick, a frame
  the original client had already predicted, it started its own body under the
  floor until a record corrected it (the first Rocket Punch for Doomfist).
  Soldier: 76, which gets a record every frame, was corrected at once.
- Live A/B run with the original client on the Practice Range, alternating per
  spawn of each hero: the only spawn under the floor was a Doomfist spawn with
  the create's tick. Both Doomfist spawns and the Soldier: 76 spawn with the
  lead were on the floor, and their punches showed no flash at the start.
- The prepared-runtime create test now expects the lead and checks that a
  later resend stays ahead.

#### Rocket Punch start flash

- Put the own body's create movement state at a real frame (now 18 frames past
  the packet frame; see above), not at the create path's default `0xFFFFFFFE`.
  The original client keeps every body's
  movement states, its own one's too, and takes a record only when its frame is
  above the newest kept one, compared unsigned (client RVA `7CA7D3`..`7CA7E7`,
  before the record goes on to component 59). At `0xFFFFFFFE` the own body's
  kept state stayed the spawn pose for good.
- While Rocket Punch's `STU_4773DA56` registration (`0D06` #138) is on, the
  client draws the first-person view from those kept states. It turns #138 on
  by itself at the release, before the server's frame, so the view flashed to
  the spawn pose at the start of every dash. Send the owner its body's records
  from the charge (`0D06` ChaseVar #23, at least 0.2 s before the dash) and
  while a `STU_4773DA56` registration is on.
- Send #138 and its child #141 to the owner as on again, as retail does. This
  replaces the "Rocket Punch view" withholding below.
- Live A/B run with the original client on the Practice Range, with both
  changes above, standing still while charging: 22 punches in blocks of six,
  with #138 withheld or sent, full charge and taps. No flash at the start, and
  the view stayed on the body through every dash. Nothing else odd was seen.
- Tests: public `registration_view` window checks, the own create's frame in
  `test_game_entity_lifecycle.py`, and the Rocket Punch runtime regressions now
  expect records from the charge and #138 sent.

#### Rocket Punch view

- Leave Rocket Punch's `STU_4773DA56` registration (`0D06` #138, under the
  dash's Stack #22) and its child `STU_D09BD154` (#141) out of the owner's
  frames. The server still runs both. While the original client has #138 on,
  it draws the first-person view at a fixed spot below the Practice Range
  spawn room, wherever the body is, for the whole dash. Which client data puts
  it there is unknown: the registration's code past its component lookup is
  obfuscated. Roadhog's hook victim (`01C9` #22) and `007D` #7 use the same
  class and are unchanged and untested.
- Live A/B runs with the original client (three punches per variant): with
  #138 left out the view follows the dash. Leaving out only #141, or sending
  the aim lock #81, did not help. Away from spawn, the view jumped back below
  the spawn room.
- Add a public test for the withheld states and a prepared-runtime check that
  the owner's frames leave out #138 and #141 for the whole dash while the
  server keeps them on.
- Original client with this change, full charge and minimum charge: the view
  stays on the body and the dash can be seen. Still open: a brief flash below
  the spawn area right at the start of the dash (likely the client predicting
  #138 until the next server frame) and the gauntlet sitting slightly left
  during the dash. Passed Ruff, 943 public Python tests, both Node suites and
  the five Rocket Punch runtime tests.

#### Rocket Punch dash

- Send the owner its body's movement records while a mod of a server-only
  MovementMod state moves the body, and for 250 ms after. The owning client
  runs no server-only state, so it cannot predict Rocket Punch's dash (`0D06`
  state 42). The server moved the body while the client stayed in place.
  Only `0D06` has server-only movement mods in build 104319.
- Apply the MovementMod's channel 2 direction vector (`STU_09F9B1FE`, set).
  Forward throttle moves along the authored world direction (client RVAs
  C33A85 through C33D91), so the dash keeps its release facing while the
  view turns.
- Add the synthetic `server-only-movement-v1` contract, unit tests for mod
  collection and the record window, and a prepared 104319 regression for
  minimum and full charge, a turning view, cancellation and a wall.
- Passed Ruff, 940 public Python tests, six dashboard tests and the four new
  Rocket Punch runtime tests, plus the mover, correction, move-to, slam and
  movelog suites. `test_ssq`, the Rialto McCree radius test and the airborne
  slam replay fail the same way on `c73e5a49`, from missing local data and a
  replay `KeyError`.
- Original client on the Practice Range: a minimum charge ends about 6 m
  ahead and a full charge about 20 m ahead. A wall stops the dash, a turning
  view keeps it straight, and a cancel stays in place. The traced server sent
  records from the first frame of each of 29 dashes.
- Still open: the view drops below the floor while the dash runs (also on
  `c73e5a49`). Doomfist cannot walk while charging: the server sends the
  charge slow's entity variable with the charge stack already applied, and
  the client's self-referential stack applies it again (inference). Wall
  impacts (`STU_FBFF5DE7`), target knockback and damage also remain open.

#### Linux compatibility for the Python reference server and public tests

- Deferred `ctypes.WinDLL("iphlpapi")` and `ctypes.WinDLL("kernel32")` loading in `ow174.launcher.connections` and `ow174.launcher.inject` behind `sys.platform == "win32"` lazy helpers so importing `ow174.cli` or running `--mode server` works on Linux.
- Returned `None` from `connection_owner` on non-Windows platforms and skipped the Windows-only `test_npc_hotkeys.test_stop_key_is_captured_while_lobby_dispatch_is_busy` hook test outside `win32`.
- Passed Ruff, 920 public Python tests (`1` skipped: `test_npc_hotkeys.test_stop_key_is_captured_while_lobby_dispatch_is_busy`), `ow174 --mode server` missing-runtime check without a prepared pack, and `tests.runtime.test_lobby_smoke` against a prepared runtime on Arch Linux (Python 3.14.8).

#### Profile settings normalization and shared contract

- Normalized `profile.settings["+0x130"]` compound keys (`+0x8`) as signed 32-bit integers and preserved 64-bit `+0x0` values in `Profile.from_dict` and `save_values` (22204), rejecting out-of-range or boolean values.
- Documented full-block replacement for 22200–22203 and last-write-wins merge semantics for 22204, and added the synthetic `fixtures/behavior/profile-settings-v1.json` contract with `tests/public/test_profile_settings_contracts.py`.
- Passed `tests/public/test_profile_settings_contracts.py` (2 tests) and `git diff --check`. Original-client acceptance remains pending.

### 2026-11-13

#### Catalog preparation runs DataTool from its own folder

- `tools/prepare_client_catalogs.py` now starts DataTool in the DataTool folder. DataTool reads `Static/GUIDNames.csv` relative to the working directory, so a run from the repository root named no hero classes (`Class: null`) and the prepared hero catalog then failed lobby login in `content/career.py`. Started from its own folder, the generated hero, item and general unlock catalogs matched existing prepared copies exactly in a local 104319 check.
- The public catalog test checks the working directory. Passed Ruff and the public Python tests.

### 2026-11-12

#### Seismic Slam airborne targeting

- Run the authored confirmation from the owner's first-person anchor and aim
  through shared static collision. Evaluate both offset paths, landing slope
  and clearance before publishing a fixed destination to MoveTo.
- Exercise a real E press off a ledge through travel, landing and impact
  damage. An empty-space confirmation keeps travel inactive and releases on
  button-up.
- Encode the selector's one-byte state for the owner and observers. Add the
  synthetic confirmation contract and include placement, impact timing and
  shockwave states in body snapshot validation.
- Passed Ruff, 929 public Python tests, six dashboard tests and 124 runtime
  regressions. A headless Practice Range cast used the prepared map collision
  to travel from the balcony to the lower floor and start its impact.
- Dynamic target receivers, map clipping, exact surface classification and
  angle retries remain open. Original-client targeting preview, feel and
  presentation still require acceptance.

#### Seismic Slam landing effects

- Send the authored body-attached landing effect and ground shockwave effect
  through the same frame-action queue as communication effects.
- Preserve the first action stamp on a lost frame for the owner and each
  observer. Acknowledgement advances the stream, and late observers start
  from the current action baseline.
- Added a shared synthetic short-action retry fixture and a prepared 104319
  regression covering both effects and the wave's contact target on a normal
  grounded cast.
- Passed Ruff, 927 public Python tests, six dashboard tests and 72
  Doomfist, movement and communication-wheel runtime regressions.
  Original-client playback, audio and prediction recovery remain pending.

#### Seismic Slam ground shockwave

- Run the authored initial and full-range samples of the grounded impact.
  Resolve its forward sector from the saved landing point and authored yaw.
- Check hostile bodies against static sight and ground continuity using the
  shared collision scene. Apply the authored damage once to each selected
  target. The graph's candidate filter excludes close-impact recipients.
- Read the close sphere's maximum count from its actual 104319 field. Slam
  leaves that field unset, and a regression covers six simultaneous close hits.
- Encode the native empty auxiliary-list payload when an active wave reaches a
  body frame. The wave can finish within one command frame.
- Add a shared synthetic lifecycle fixture for wave sampling, deduplication
  and child-state delivery.
- Passed Ruff, 926 public Python tests, six dashboard tests and 113 prepared-runtime
  combat, movement, collision and state-codec regressions. Static point samples
  approximate native support contacts. Exact edge geometry, dynamic blockers,
  displacement, live air targeting and original-client presentation remain open.

#### Seismic Slam close impact

- Finish the authored impact delay using the 104319 timer schedule and ordinary
  finish callback as a server reconstruction.
- Reuse the hostile capsule query for the owner-relative close sphere. Check
  static sight from its centre and respect the authored five-target limit.
- Apply the authored landing damage once per selected opponent through the
  shared combat path. A grounded-cast regression checks both health and hit
  notices for multiple targets and rejects allies, occluded and distant bodies.
- Passed Ruff, the public Python and dashboard suites, and focused
  prepared-runtime checks for Slam, movement, temporary shields, Piledriver,
  and the state VM. Ground shockwave damage, displacement, dynamic visibility,
  native candidate order at the target limit, live air targeting and
  original-client acceptance remain open.

#### Player weapon spread seed

- Use the authored state-table index in the shared Quad Cannons and Fan the
  Hammer seed calculation. Build 104319's state constructor stores that
  index at +0x70 and its volley call reads the same word.
- Passed 20 prepared-runtime Quad Cannons and McCree checks and Ruff.
- Original-client owner seed identity and muzzle sampling remain open.

#### Wrecking Ball Minefield arming effects

- Send the deployed mine's two authored armed effect states after its arming
  delay and after each viewer acknowledges the entity create. The normal
  entity lifetime prevents a lost effect frame from retrying after removal.
- Include both deployed mine graphs in new local runtime exports.
- Passed 923 public Python tests, Ruff and six Minefield runtime checks.
  A normal graph export from local 104319 XML includes both mine graphs.
- Explosion and expiry effects, airborne presentation and original-client
  acceptance remain open.

#### Wrecking Ball Piledriver target reaction

- Send the authored `165A` reaction to each selected opposing player using
  the existing recipient PlayScript queue. The mover applies the velocity
  reset and input limits, and releases control on the authored exit.
- Retire explicitly stopped reaction roots so the next cast can start them.
  Requests still carry the selected body identity across queued delivery.
- Resolve the impact sight origin through the same authored stance and spring
  anchor used by Seismic Slam.
- Passed 923 public Python tests, Ruff and 82 targeted checks covering
  Piledriver, recipient lifetimes, body VM storage and Doomfist regressions.
- The launch impulse, NPC target movement and original-client presentation
  remain open.

#### Wrecking Ball Piledriver impact

- Use the shared hostile capsule query to return target IDs and surface
  distances to Piledriver's authored impact graph. Check static sight using
  the fallback `002D` profile with its reconstructed static category.
- Run the authored per-target damage loop on landing. Damage tapers from
  100 inside 1.5 metres to 20 at 8 metres, with ordinary combat hit feedback.
- Passed 923 public Python tests, six dashboard tests, Ruff and 102
  prepared-runtime checks covering all three Wrecking Ball changes, Doomfist
  reactions and shields, and weapon and VM regressions. Two historical
  Soldier crash-frame comparisons fail identically on baseline `7636346`.
- Dynamic visibility, victim displacement, impact presentation and
  original-client acceptance remain open.

#### Wrecking Ball Quad Cannons

- Evaluate the authored spread angle at each shot and feed it into the same
  deterministic cone sampler as McCree's Fan the Hammer.
- Notify graph listeners when a volley spends ammunition, including on the
  final shot. The Quad Cannons graph now starts its authored automatic reload
  and resumes held fire after recovery.
- Cover ammunition retention when primary fire exits Roll and the firing delay
  before the guns become available. The original-client seed mapping, muzzle
  and critical hit behavior remain open.
- Passed 921 public Python tests, Ruff and 60 prepared-runtime checks covering
  Quad Cannons, McCree's weapon, snapshots and native body replay.

#### Wrecking Ball Minefield

- Simulate the three authored launch volleys with 15 mines, reference-pose
  muzzle offsets, launch speed and gravity. Publish landed entities with
  50 health and synchronize damage and removal through the entity channel.
- Arm deployed mines after 1.5 seconds and apply 130 damage to hostile bodies
  in the trigger area with static sight checks. Expiry uses the 18–20 second
  base duration and the owner's authored duration multiplier.
- Passed 921 public Python tests, six dashboard tests, Ruff and 13
  prepared-runtime checks for Minefield and both heroes' shields.
- Flight contacts, mine hit geometry and spread seed mapping use server
  reconstructions. Dynamic receivers, airborne replication, combat feedback
  and original-client acceptance remain open.

#### Seismic Slam movement

- Resolve omitted state-switch values by their authored index. Grounded E now
  executes the launch velocity action and enters the impact phase on landing.
- Recheck the launch transition when the mover reports landing. The near-floor
  jump case now releases its movement modifiers and comes to rest.
- Read the selector's first-person anchor from the upright player's stance and
  mover spring. Use Doomfist's authored 1.5 m standing and 1.2 m crouched heights.
- Accept the selector's explicit invalid entity as a fixed world-space MoveTo
  destination. Static target selection, impact completion, damage and original
  client acceptance remain open.
- Passed Ruff, 923 public Python tests, six dashboard tests and 22 focused
  movement regressions, including grounded and near-floor Slam commands.

#### Rising Uppercut target reaction

- Evaluate the authored target ranking and send the target reaction script
  to the selected opposing player bodies. Retain source and recipient
  identities until delivery so a hero switch cannot affect a replacement body.
- Run the authored velocity reset and airborne movement input limits through
  the existing mover. Release the limits at the authored exit and retire the
  reaction instance so a later cast can apply it again.
- Passed Ruff, 923 public Python tests, six dashboard tests, 33 movement and
  shield regressions and 44 communication-wheel regressions. The movement
  checks cover the receiving player's owner state, recasts and body replacement.
- The launch impulse, training-bot movement and original-client reaction
  presentation remain open. Larger ranked arrays use stable tie ordering.

#### Doomfist temporary shields

- Feed applied damage into Doomfist's authored The Best Defense listener.
  Eligible skill hits grant 30 shield, and the authored ultimate tag grants
  75, up to 150 current temporary shield under the default ruleset.
- Track grants separately within one named health pool. Shared damage consumes
  temporary shields first. The authored wait starts shield-only decay at
  three points per second under the default ruleset. Retire depleted grant
  instances and discard queued hits for replaced bodies.
- Regressions cover real Uppercut and Hand Cannon input, tagged and excluded
  damage, lethal hits, absorption, cap, decay, and hero switching. Passed Ruff,
  921 public Python tests, six dashboard tests and 44 communication-wheel
  regressions. Native capacity display,
  exact decay granularity, Meteor Strike gameplay and client acceptance remain open.

#### Rising Uppercut target sampling

- Keep the immediate entry query and sample new targets on the authored
  three-frame phase. Derive the phase from the owner entity and graph node.
- Preserve the frame gate in stored VM state. A command-path regression
  checks that a target entering between samples is hit on the next sample.

#### Seismic Slam and Piledriver ground queries

- Bind shared RayCast outputs for the lifetime of the state and update them on
  ticks. Preserve the previous point and normal on a miss and restore the
  underlying values when the state ends.
- Use the authored `002C.097` static category mask and expanded static geometry
  when available. Dynamic receivers and original-client acceptance remain open.
- Passed Ruff, 920 public Python tests, six dashboard tests and 51 prepared
  runtime tests covering movement, Wrecking Ball and VM snapshots.

#### Wrecking Ball Grappling Claw

- Advance the authored hook trace to a static map hit or its range limit.
  Reuse the graph's wall attachment, floor rejection, release and timeout
  transitions.
- Include the hook start time in owner state updates and retain the in-flight
  trace in VM storage exports.
- Passed 920 public Python tests, six dashboard tests, Ruff and 86
  prepared-runtime checks. The latter cover hook travel and release, owner
  and observer state filtering, codecs, snapshots, replay and movement.
- Launch from the model's reference-pose hardpoint and query static geometry
  using the body mover's collision category. Exact anchor filtering, dynamic
  anchors, retraction geometry, swing, cooldown, high-speed impacts and
  original-client acceptance remain open.

#### Strict World query behavior contract

- Added eleven synthetic World query cases with fixed expected values and diagnostic categories, covering known positions and foreign variables, unavailable services and null entity reads.
- Added a Python consumer using the production strict component and expression evaluator, with a data-only World adapter and external fixture-directory support. It verifies result types, diagnostic entity and variable identifiers, and Python component failure after a strict error.
- Documented that the contract compares query outcomes; Python component failure and Rust expression diagnostics have different lifecycles. Original-client acceptance remains pending.
- Passed Ruff, 921 public Python tests, six dashboard and NPC-console JavaScript tests, five local documentation link and anchor checks, and the focused contract without site packages using both local and external fixture directories. The isolated headless startup probe passed lobby, RPC, dashboard and UDP checks and prepared Practice Range collision with 15 bots. No game client was launched.

#### Shared Python and Rust behavior contracts

- Added the contribution workflow for language-neutral behavior fixtures, including reference provenance, explicit expected results, gradual backfill and pending original-client acceptance. Linked it from the contributor guide, agent instructions and pull request checklist.
- Clarified that general Python work uses topic branches and pull requests to `main`, while `leafall` remains the designated hero-development branch with the same pull-request integration requirement.
- Added a public synthetic JAM framing contract and Python tests using the normal framing sender and receiver, including every two-part split and one-byte delivery. The test accepts an external fixture directory so Python and Rust can consume the same file.
- Passed Ruff, 920 public Python tests, six dashboard and NPC-console JavaScript tests, 12 local documentation link checks and the focused contract test with the external-directory setting. Original-client acceptance for this synthetic contract is pending.

### 2026-11-11

#### Wine and Proton plaintext relay hook compatibility

- Lower the `inHeap()` address floor to `0x10000`, accepting Wine and Proton
  socket and byte-stream structures allocated in the lower 4 GB virtual address
  space (`0x1DD10000`–`0x25000000`).
- Replace raw pointer dereferencing in `scan()` with chunked 64 KB `ReadProcessMemory`
  calls. Recover from Wine partial-read copy errors (`ERROR_PARTIAL_COPY` with
  `nread = 0`) via a 4 KB page fallback, preserving adjacent valid pages.
- Advance the scan offset by `off` instead of the chunk length to preserve candidate
  byte-stream structures that span across 64 KB chunk boundaries.
- Log first-fault memory attributes (`VirtualQuery` region base, size, state, protection
  and `GetLastError`) directly to `wfd.log`.
- Use safe memory wrappers (`ReadProcessMemory` / `WriteProcessMemory`) on non-MSVC
  builds while preserving native zero-overhead `__try / __except` paths for MSVC on Windows.
- Export `worker()` with `__declspec(dllexport)` and an atomic `InterlockedCompareExchange`
  guard preventing duplicate thread execution when invoked via `CreateRemoteThread`.
- Add an adaptive polling throttle (125 Hz during startup and for 4 seconds after any swap,
  relaxing to 20 Hz upon quiescence).
- Passed clean cross-compilation with `x86_64-w64-mingw32-g++` and 4-suite synthetic memory
  fault testing under Proton 11.0. Manual acceptance confirmed with original client 104319
  connecting to Battle.net relay (`21119`) and lobby (`3724`) without timeouts or access violations.

#### Wrecking Ball reticle and Piledriver movement

- Notify linked graph variables as Quad Cannons spread grows during sustained fire.
  The owner receives 0.4 degrees at four shots and 2 degrees at twenty. Release
  and renewed fire use the authored decay and the remaining spread.
- Run the authored downward clearance query against static map collision.
  Piledriver rejects activation near the floor and completes its windup, descent
  and collision landing from sufficient height. Seismic Slam uses the same query
  with its own authored distance.
- Passed 918 public Python tests, six dashboard tests, Ruff and 66 targeted
  checks covering 104319 movement, reticle spread and VM snapshots.
- Original-client acceptance, projectile spread direction, Piledriver impact
  damage and displacement remain open.

#### Rising Uppercut target damage

- Resolve the authored Uppercut sphere against live opposing player and NPC
  capsules. Reuse the shared sight query with the cast profile's static mask.
  Retain selected target IDs for the activation.
- Apply the authored damage and loadout through shared combat after the body VM
  finishes its command. Each eligible body takes damage once per cast. Combat
  emits its regular hit notice and updates health and damage credit.
- Passed Ruff, 916 source tests, six dashboard tests, 44 communication-wheel
  checks and both focused Uppercut regressions. The Uppercut checks cover target
  retention, a second cast after cooldown and ally, range and wall rejection.
  Three Deadeye test errors also reproduce on baseline commit `c239a84`.
- Native sampling cadence, dynamic ray receivers, the secondary target output,
  target displacement and original-client acceptance remain open.

#### Python hero and PvE integration

- Import the partial hero and PvE contribution from [PR #16](https://github.com/leafall903/ORPHEUS/pull/16)
  and credit its submitter, `zichao-zhou` (the archived candidate record lived in
  `docs/HERO_SERVER_ACCEPTANCE.md`).
- Integrate the Rialto sandbox and McCree foundation, selected Ana, Mei, Winston and Pharah combat,
  and shared statescript and communication work into the current Python package layout. Preserve
  the Doomfist projectile and movement regressions and the Wrecking Ball Roll and shield behavior.
- Run synthetic tests without game data and keep target-build graph and wire regressions in the
  prepared-runtime suite. Passed 916 source tests, six dashboard tests, Ruff and the x64 relay build.
  The server-only startup probe loaded Practice Range collision and 15 training bots.
- With local 104319 runtime data, the integration passed 94 graph and codec checks, 59 scene and
  McCree checks, 113 hero combat and projectile checks, 19 body replay checks and 15 server snapshot
  checks. The graph and scene runs used a separate pack with additional local PvE exports.
- The movement and physics snapshot suite passed 30 checks after including the latest Uppercut fix.
- Original-client acceptance of this integration and the full hero and PvE playthroughs remain open.

#### Rising Uppercut movement

- Apply authored scalar velocity edits and world-space vector changes on the next
  command frame, after gravity and before the capsule sweep.
- Resolve regular player facing and the authored direction limits. The 104319
  Uppercut graph now drives Doomfist's approach, lift and vertical slowdown
  through shared collision. The same facing query resolves Genji's miss endpoint.
- Regressions cover ground and air activation, queued physics state, duplicate
  input, ceiling contact and landing. Target damage, knockback and original-client
  acceptance remain open.
- Passed Ruff, 170 public Python tests, two dashboard tests and 169 prepared-runtime
  tests. One mover test skipped for a missing map fixture. A headless run on the
  Practice Range collision data reached 40 m/s at lift and 7.66 m/s after slowdown.

#### Hand Cannon projectile retirement

- Retire all of a player's projectile flight when its body is replaced or leaves the
  match. Hand Cannon pellets can no longer damage targets through a replacement hero.
- Preserve other shooters' projectiles and the existing flight of a dead body until
  it retires. The prepared-runtime regressions cover hero switching, leaving and
  posthumous damage.
- Passed Ruff, 170 public Python tests, two dashboard tests and 41 prepared-runtime
  projectile tests. Original-client verification remains open.

#### Owner movement in Doomfist's ability graph

- Sample the live owner's regular movement pose and publish the authored flags and
  changed boolean outputs. A grounded or jumping Doomfist now takes the corresponding
  Seismic Slam path, and landing clears the airborne selector.
- Store the movement sample in the body VM for replay verification. The selector's
  target, Slam travel, damage and original-client acceptance remain open.
- Passed Ruff, 170 public Python tests, two dashboard tests, 71 prepared-runtime
  movement, projectile, Wrecking Ball and statescript tests, and two encrypted
  movement replay tests with stored-state verification.

#### Wrecking Ball movement and Adaptive Shield

- Apply the authored Roll movement component on the next command frame. The flat-ground
  regression reaches 10 m/s with the 0.5 m ball capsule and restores the 5.5 m/s gun profile
  and 0.7 m capsule when Roll ends.
- Grant Adaptive Shield from its 104319 graph. The temporary pool starts with 100 shields
  and adds 75 per eligible nearby enemy. Damage consumes it before the base pools, healing
  leaves it alone, and expiry or body retirement clears the pool. Casting preserves Roll.
- Cover held fire, release, damage, manual reload and falloff for Quad Cannons. Allow the
  existing ultimate meter diagnostic fields in body and server replay snapshots.
- Passed source, dashboard and prepared-runtime regressions. Original-client acceptance,
  Quad Cannons spread and critical hits, Grappling Claw, Piledriver and Minefield remain open.

#### Doomfist Hand Cannon pellet groups

- Resolve supported authored projectile rings for volleys that synchronize shots
  without projectile leases. One Hand Cannon shot creates eleven separate collision
  sweeps in its 1/4/6 pattern and deals 66 damage if all pellets hit at close range.
- The server uses fixed spacing within each ring. The original per-pellet variation,
  exact azimuth, critical hits and client feedback still need verification.
- Passed Ruff, 170 public Python tests, two dashboard tests and 63 prepared-runtime
  projectile, statescript and movement tests.

#### Doomfist projectile damage

- Apply authored distance falloff to direct projectile hits using distance travelled to
  the collision point. The Hand Cannon centre pellet now deals about 6.0, 3.9 and 1.8
  damage against targets placed at 5, 23 and 35 metres in the server regression.
- Record the Doomfist acceptance checklist and enable the public workflow on `leafall`.
  Pellet pattern, critical hits and original-client acceptance remain open.
- Passed Ruff, 170 public Python tests, two dashboard tests, and 51 prepared-runtime
  projectile and statescript tests.

### 2026-11-10

#### Python project layout and verification

- Moved Windows launchers to `scripts/` and the upstream work log, credits and
  contributor list to `docs/`. Updated both READMEs and the runtime and contribution guides.
- Added the installable `orpheus` entry point and moved Python packages under `src/`.
  The build-specific `ow174` module remains available, including the original
  `python -m ow174` command. The Windows launchers use Python 3.12.
- Made `pyproject.toml` the source of runtime and development dependency pins.
  Updated the dashboard asset paths and the source inventory for replay and collision
  fingerprints. Replay fingerprints from the previous layout remain tied to their source revisions.
- Separated the public and prepared-runtime tests. Default unittest discovery passed
  170 public tests with no runtime and no skips. The dashboard suite, Ruff and documentation
  links passed. A fresh editable install exposed both CLI entry points. A prepared
  104319 pack passed 63 selected runtime tests and the launcher preflight. Original-client
  acceptance was not run.

#### Local Practice Range prop index

- Generate a missing `collision_props_174.json` for Practice Range from the target client's
  map placements and root model collision records. Rebuild the base collision cache
  with the generated index and omit any earlier optional ray cache.
- A retained 104319 placement chunk and model XML confirmed 508 placements and all 33
  reference definition-to-model mappings. A hybrid check reproduced the reference
  index using those exports and the reference movement-model classification.
- Passed 156 Python source tests, 2 dashboard tests and Ruff, with 6 fixture skips.
  Fresh 104319 extraction and original-client play remain open. The seven remaining
  prepared inputs have no verified public distribution route.

#### Selected map and bot data generation

- Generate a missing `game_maps_174.json` from the built-in scene when the requested pack
  contains only Practice Range. Preserve the full prepared map table when supplied.
- Reuse the pinned local manifest exporter to prepare core collision indexes for selected
  maps. Reuse the bot spawner and queue extractors during packing. The prepared prop
  index and retail templates remain inputs for those extractors.
- Verified a reassembled 104319 pack using the generated Practice Range map table in
  the headless lobby and match probe. Its collision loaded and 15 bots initialized.
  Synthetic regressions cover the index, spawner and queue generation handoffs.
  Source checks passed with 154 Python tests, 6 fixture skips and 2 dashboard tests.
  Fresh game extraction and original-client acceptance remain open.

#### Local generation during runtime packing

- Documented the source and preparation route for every required Python runtime input.
  Kept extracted data and signing inputs local. The public source already includes the
  project-authored ultimate charge estimates.
- Added optional generation of missing catalogs, five gameplay datasets and the selected
  map cache during packing. The packer checks remaining prepared inputs before export
  and preserves existing prepared data. It can reuse local 104319 XML exports.
- Rebuilt 32 hero mappings, 38 movers and 373 graphs from retained 104319 XML.
  The hero mappings matched the reference and the generated graphs reported one unresolved
  reference. The reassembled runtime passed headless Practice Range startup.
- The public source checks passed with 153 Python tests, 6 fixture skips and 2 dashboard
  tests. Synthetic checks cover the DataTool and collision generation handoffs. Fresh
  104319 export, original-client play and game-folder-only deployment remain open.

#### Local Practice Range setup

- Made self-hosted Practice Range the first setup path in the English and Simplified Chinese
  READMEs. Documented which inputs the packer assembles and the four catalogs the game folder
  can supply. Complete runtime generation from the game folder remains open.
- Detect an existing pack under the checkout's ignored `runtime-data/` directory. An explicit
  `ORPHEUS_RUNTIME_DIR` takes precedence, and the legacy checkout layout remains available.
- Added tests for local pack discovery, explicit path precedence and legacy lookup.
  A clean source ZIP with an authorized local pack passed preflight and the server-only
  Practice Range startup check. Original-client play remains to be verified.

#### Player join and client catalog preparation

- Added `JOIN_SERVER.cmd` for joining a compatible running server in tournament mode with the target
  client. The player uses a host address and game folder. The host keeps the server runtime.
- Added a local generator for the hero, map and unlock catalogs using the pinned OWLib DataTool.
  It writes outside the checkout. The Python packer accepts the generated files through `--catalogs`.
  Corrected collision tooling's game folder resolution.
- Documented the player and host paths in both READMEs and listed the remaining host prerequisites.
  Self-hosting from the game folder alone still needs additional runtime sources.
- Passed 148 Python source tests, 2 dashboard tests and Ruff, with 6 fixture skips. A loopback
  test verified the join path without a local runtime or relay. A pack assembled with the catalog
  input option passed the server-only Practice Range startup probe. Catalog generation used
  simulated DataTool output in tests. Original-client join and extraction remain to be verified
  against a local 104319 installation.

#### Python maintenance branch and startup checks

- Made `main` the community-maintained Python branch. Preserved the native server, Cargo checks,
  migration guide and existing history on the separate `rust` branch.
- Added `--check-runtime` to list missing host inputs in both checkout and runtime-pack layouts.
  The check runs before the launcher touches the game and works without third-party Python packages.
- Built the existing placeholder ultimate charge estimates into Python so older packs can still boot.
  The Python packer copies and hashes a local charge table when one is supplied.
- Removed the unavailable Windows relay download. Retail play uses a locally built relay, and
  startup reports the build command when it is missing. Server-only startup skips the relay.
- Updated the English and Simplified Chinese setup instructions and documented the remaining
  game-folder-only setup gap.
- Remembered the resolved game installation for both the launcher and collision cache preparation.
  Added coverage for explicit folder selection, auto-detection and older UTF-8 BOM path files.
  The Windows regression compares directory identity so short-path aliases resolve to the same install.
- Source checks passed with 145 Python tests, 6 fixture skips, 2 dashboard tests and Ruff.
  An authorized Practice Range pack passed 112 focused Python tests and the server-only startup probe.
  The x64 relay built from source. Original-client startup and gameplay remain to be verified.

### 2026-11-06

#### Ultimate charge from combat

- Credited the ultimate's charge for the damage a body dealt, the healing it did, and its eliminations
  (combat.py through the new ult_charge.py). The rates are a data table, `game_ult_charge_174.json`: a
  hero fills the meter with its `damage_to_full` / `heal_to_full` of HP and gets `kill_bonus_percent` of
  a full meter per elimination, converted against the cost #338e its own Entries carry, so the meter is
  right in whatever scale a hero's graphs use.
- OW1 computed these rates in its server code rather than in data: the hero's entity definition has no
  charge component (its components are health, weapon, mover, model, first-person, statescript, target
  tags and voice) and the generic settings carry no charge keys. The shipped table is therefore marked
  `placeholder` and holds community-measured values (380 damage for Soldier: 76's full meter, a 20 %
  elimination bonus); replace them from the original server before trusting the balance.
- Added the generating tool `tools/extract_game_ult_charge.py`; the table joins `MATCH_RUNTIME_DATA`, so
  the runtime pack has to carry it (the loader keeps the fallback and says so if the file is absent).
- Added 12 tests: the rule's arithmetic, its defaults and fallback, the shipped table's shape, and the
  credit at the damage, elimination and healing sites. The full suite (1347) passed, Ruff and Git diff
  checks passed. Client acceptance for the charge climbing under fire is pending.
- Logs report when a body's passive charge rule blocks, and when the meter stops moving although the
  rule runs, with what the client acknowledged (frames, ack, pending). On the target client this told a
  blocked rule from a stalled owner stream: the meter froze on the client while every owner frame was
  acknowledged and the server meter reached its cost; suppressing the combat notices (25001, 25005)
  behind the new `OW174_NO_COMBAT_NOTICES=1` lever makes the same scenario run correctly, which pins
  the stall to the notice records sent while the victim's body is retired.
### Combined hero server

- Port the Genji lane's structural state-stack dependency and verify Pharah rocket combat.
  The state-script, snapshot and selected hero regression group passed 69 tests.
  Seven Pharah tests and one Practice Range ownership and world startup test passed.
  Original-client and complete hero coverage remain open.

- Integrate the Ana Biotic Rifle, Mei icicle and Winston Tesla Cannon partial handoffs.
  The focused suite passed all 63 tests. The extended suite passed 193 of 196,
  with three missing Junkenstein graph errors also reproduced in the foundation.
  Server-only retail startup passed on isolated ports using external Rialto data.
  [PR #16](https://github.com/leafall903/ORPHEUS/pull/16) tracks all 32 candidate lanes (`docs/HERO_SERVER_ACCEPTANCE.md`, archived).
  Original-client acceptance for the combined candidate remains open.

- Checkpoint the Rialto PvE and McCree server foundation for isolated integration.
  The combined worktree passed 96 targeted NPC, hotkey, McCree and PvE entrance tests.
  Previous original-client results apply to the foundation build. Combined original-client acceptance remains open.

### 2026-11-11

#### Communication wheel

- Verify 21 authored greeting turn-filter configurations against the native initializer.
  Twelve tree sets omit the inline configuration and still require default resolution.

- Trace greeting pitch and B6 turn-filter inputs. Twelve offline cases verify the B6 reset and decay paths.

- Verify Biped3P greeting parameter writes and reads in 28 offline instruction cases.
  Upstream state inputs and greeting pose composition remain open.

- Identify the authored third-person parameter updater for all 33 exported greeting bodies.

- Trace scoped greeting parameter fields, clamp and misses in 20 offline native cases.
  Actual provider inputs and pose composition remain open.

- Trace greeting model provider creation and builtin parameter lookup in 23 native cases.
  Live provider inputs, pose composition and client acceptance remain open.

- Trace greeting model parameter row construction and query handoff in 22 native cases.
  Actual provider values, pose composition and client acceptance remain open.

- Verify greeting animation weight lookup and scope selection in 42 native cases.
  Authored parameter producers, pose composition and client acceptance remain open.

- Install manifest-verified emote pose assets and carry them into prepared runtimes.
  A 449-file package comparison, seven default-path target selections and
  176 offline regression tests pass. Original-client acceptance remains open.

- Verify and install scalar tracks for all 292 configured emote pairs.
  Fresh 104319 exports cover 164 categories and close 54 missing pairs.
  All 48,180 runtime lookups and 176 offline regression tests pass.
  Original-client acceptance remains open.

- Apply the authored float emote horizontal-velocity replacement on static supports.
  The wheel selection and fire exit pass an offline movement test.
  69 native-instruction cases and 176 offline tests pass. Moving supports,
  general vector modifiers and client acceptance remain open.

- Bind known empty and single-key emote movement tracks to Anim slot 2.
  An authored graph test verifies category selection, the grounded
  guard, snapshot export and cleanup. All 102 focused tests pass.
  Missing tracks, phase-dependent tracks and client acceptance remain open.

- Export authored movement scalar tracks by blend tree, alias and category.
  A 332-tree offline export preserves duration and clip files byte for byte.
  All 101 focused tests pass. Runtime sampling and client acceptance remain open.

- Trace the original emote animation startup keys into the movement scalar sampler.

- Verify the original emote scalar track builder, interpolation and
  missing-track fallback in 31 native cases. The authored track
  producer, runtime movement binding and client playback remain open.
- Keep the spray slot, placement, use pulse and feedback together
  until acknowledgment. Cover replacement, a miss and a repeat
  at identical geometry in both frame forms. All 101 focused
  tests pass. Client playback remains open.

### 2026-11-10

#### Communication wheel

- Accept delayed spray use reports against successful placements
  sent to the owner within two seconds of body simulation time.
  Offline checks cover replacement, a later failed placement, an
  unsent alternate and expiry. All 108 focused tests pass. Client
  playback remains open.
- Accept delayed voice use reports for retained pulses sent to the
  owner. Verify a queued-only pulse is rejected and a sent pulse
  remains valid through loss and later ACKs. Register the wheel
  pose and shape admission callbacks with the stored server snapshot.
  All 99 focused and 13 stored server tests pass. Client playback and
  separate server-side accounting remain open.
- Retry wheel voice pulses with their original slots and one counter
  step per queued playback. Owner and observer acknowledgments
  advance independently. All 99 focused tests pass. Delayed unlock-use
  reports and client playback remain open.
- Verify the original voice pulse counter and reproduce a slot
  substitution after a lost frame. All 11 native follow-count cases
  pass. Per-pulse slot delivery and client playback remain open.
- Keep a pending 0686 action when the graph accepts another selection.
  Both streams retry the first action with its original stamp and text
  before sending the second. All 93 focused tests and six native
  frame-reader cases pass. Client playback remains open.
- Replicate directed-callout and spray feedback actions. Verify
  Soldier and Mercy's directed healing messages, consecutive speaker
  identity and spray success and failure. All 93 focused tests and
  12 native frame-reader cases pass. Client playback remains open.
- Replicate the four authored 0686 effect actions. Wire tests cover
  Need Healing and Group Up, with ordered delivery in both streams
  and stable effect timestamps on retry. All 93 focused tests and
  16 native frame-reader cases pass. Client playback remains open.
- Verify the original motion-1 geometry dispatch for Reinhardt's
  and Winston's barriers with four offline builder cases. Identify
  the separate lookup that resolves the authored mask selector.
  Runtime registration and client acceptance remain open.
- Verify the wheel's empty relation reference through the original
  valid receiver path and identify the ice-wall and cryo shape
  categories. All 92 offline instruction cases pass. Deployable
  collision lifetime and client acceptance remain open.
- Bind posed base player models to both wheel ray profiles using the
  original empty relation reference. Verify offline that a same-team
  posed body can block selection, including through action 21608.
  All 48 native category cases and 92 focused tests pass. General
  pose coverage, special receivers and client acceptance remain open.
- Verify the native wheel ray fallback for missing receiver handles and
  trace its relation reference field. All 20 offline instruction cases
  pass. Live reference production and client acceptance remain open.
- Intersect the wheel ray with admitted bone-local actor shapes and
  preserve nearest-hit ownership across actor and static geometry.
  Verify 504 original shapes and offline wheel selection with explicit
  admission. All 92 focused tests pass. Native admission, pose coverage
  and client acceptance
  remain open.
- Identify the greeting blend trees' high-bit data-flow inputs. Check
  the 104319 manifest and the declared parameter IDs in 03B1 and 0054.
  Runtime provider values and client acceptance remain open.
- Trace both 0341 greeting tracks to their original animation slots.
  Verify 72 native instruction cases and the alias rows for 33 bodies.
  The two tracks register in slots 3 and 5. Pose weights and client
  acceptance remain open.
- Export body-keyed greeting clip selections for the two 0341 aliases.
  The 33 original body definitions yield 71 distinct clips. Compare
  seven original clips and preserve the existing greeting durations.
  Greeting pose layering and client acceptance remain open.
- Drive wheel sight anchors from the active primary emote clip and its
  state clock. Six offline selections cover the original Lucio intro,
  loop and exit clips. The post-emote combat query uses body-height rays.
  All 91 focused tests pass. Other layers, blending and client
  acceptance remain open.
- Export primary .006 selections from the original emote blend trees.
  Verify 3009 clip entries across 393 tree sets and compare the full
  duration tables against the previous extractor. All 91 focused tests
  pass. Match playback binding and client acceptance remain open.
- Decode and sample sparse .006 bone tracks for wheel sight anchors.
  Compare 24255 decoded keys across 10 original clips and verify three
  ray positions with a supplied Lúcio pose. All 91 focused tests pass.
  Match animation timing, blending and client acceptance remain open.
- Compose wheel anchor poses from the original skeleton hierarchy and
  sampled local transforms. Verify all 32 base skeletons and 9140 matrix
  rows. Two rows differ by at most 0.000883. All 91 focused tests pass.
  Animation sampling, blending and client acceptance remain open.
- Decode native sight anchors and use supplied world-space bone poses
  in the original wheel ray order. Verify 32 original models and 64
  parent transforms. Offline selection covers primary, lower, secondary
  and upper fallback rays. All 90 focused tests pass. Pose production and
  client acceptance remain open.
- Decode 504 dynamic collision shapes from the 32 base player models
  with their original bone IDs, holder masks and actor category bits.
  All 45 focused tests pass. The static decoder matches its previous
  output for 96 model and mask combinations. Live pose, ray admission
  and client acceptance remain open.
- Trace the legacy Symmetra body references to existing-body switches in
  both Junkenstein modes. The inspected spawn rows reference hero 0016
  and AI controller 1DD3. The target hero asset selects 26F0. Automatic
  selection of 020F and client acceptance remain open.
- Replicate the original legacy Symmetra teleporter status for an explicitly
  mounted 020F body. Offline original-graph fixtures verify both receiver
  actions with a declared online teleporter and charge count. All 102 focused
  tests pass, including extraction with the external runtime catalog.
  Mode-driven selection, teleporter creation and client acceptance remain open.
- Deliver repeated ultimate status after the child voice-stack wait expires.
  Owner and observer streams carry all three authored charge branches and
  retain the captured percentage on retry. All 86 focused tests pass.
  Alternate-body status and original-client acceptance remain open.
- Restore configurable callout icons from the original action-to-texture
  table. All 85 focused tests pass, including offline wire selections in
  both streams. Native probes cover all 26 texture rows, slot bounds and
  custom-menu override precedence. Client presentation remains unaccepted.
- Resolve the greeting follow-up gate from the selected source body. All 73
  focused tests pass, including Ashe and Soldier: 76 across two modes. The
  original 0B9C receiver is traced to B.O.B. Its target query, actor lifecycle
  and client acceptance remain open.
- Resolve Hello gesture timing from the current body's base model. The
  optional runtime table covers 33 bodies and both animation aliases.
  Eleven native probes and three offline Match runs verify model durations
  and the gesture's natural exit. All 82 focused regression tests pass.
  Live model overrides and client playback remain open.
- Retire the shared callout at its authored timeout so later wheel selections
  can restart it. The Hello gesture can stop independently on primary fire.
  The offline regression verifies an internal animation category in both
  streams and a subsequent ordinary selection with the default category.
  All 71 wheel, native replay and body snapshot tests pass. Model-dependent
  gesture durations and client acceptance remain open.
- Execute the inherited PC Action for Acknowledge markers and cosmetic use.
  Native probes verify 16 prediction gates and four rewind calls. All 47
  wheel and replay tests pass, including the terminal selection and report
  paths. Separate server-only effects and client acceptance remain unverified.
- Bind emote loadouts to the selected body definition. An offline run with
  the original 0407 graph inputs verifies mech startup and tagged emote
  timing between two pilot selections. The base runtime still selects the
  pilot. Automatic form transitions and original-client acceptance remain open.
- Trace the primary sight anchor through 32 original player models.
  The 160 native compile, lookup and transform cases, eight ray-order
  cases and three offline targeting tests pass. Live bone poses and
  original-client acceptance remain open.
- Use the native lower and upper body ray fallback for directed callouts.
  Seven native fixture cases and 88 focused offline tests pass.
  Animated anchors, dynamic geometry and original-client acceptance remain open.
- Verify the captured PC factory and inherited dispatch for cosmetic use
  and Acknowledge markers. Twelve native cases and two offline routing
  tests pass. The server-side effects and original-client acceptance remain open.
- Verify airborne emote cancellation on an idle command. Nineteen native
  expression cases and 87 focused offline tests pass. The animation-driven
  movement modifiers and original-client acceptance remain open.
- Feed both movement axes into emote cancellation when the replay omits
  a grounded sample. The 13-case offline match input matrix and 86 focused
  offline tests pass. Animation-dependent airborne cancellation and
  original-client acceptance remain open.
- Respect active logical-button blocks when checking emote cancellation.
  Six native registry cases and 85 focused offline tests pass.
  Complete interrupt-input coverage and original-client acceptance remain open.
- Finish D.Va's pilot fallback emote using its authored base tree.
  Four native model-record cases and 85 focused offline tests pass.
  Live mech selection and original-client acceptance remain open.
- Feed 101 original model holder records through the native actor
  category writer. The seven models contribute mask bit 0100.
  Live bone transforms and original-client acceptance remain open.
- Verify 24 native actor shape-category accumulation cases and
  inventory receiver declarations for all 32 catalog player bodies.
  Live model geometry and original-client acceptance remain open.
- Verify 144 native cases for the dynamic shape mask and exclusion
  bypass used by wheel queries. Live shape production, final hit
  collection and original-client acceptance remain open.
- Verify 39 native cases for the wheel ray's dynamic filter callback.
  The filtered branch distinguishes rule rejection, relationship
  lookup and receiver lookup. Early bypasses return success with
  zero flags. Live dynamic geometry and original-client acceptance
  remain open.
- Verify the different dynamic collision rules and receiver results
  for wheel profiles 0079 and 0111. All 128 native rule and 24
  receiver cases pass. Live dynamic geometry and original-client
  acceptance remain open.
- Preserve ray hit ownership during callout target visibility checks.
  Six native cases and 85 focused offline tests pass. Live dynamic
  ray production and original-client acceptance remain open.
- Rotate the wheel's search offset around the first-person pivot
  using signed command pitch. Six native cases and 84 focused
  offline tests pass. Live pivot inputs and original-client acceptance
  remain open.
- Use candidate root positions for the wheel's world-distance score.
  The equal-screen-score selection regression and all 83 focused
  offline tests pass. Original-client acceptance remains deferred.
- Rank upright player targets by the native screen rectangle score.
  The corner selection regression and 82 focused offline tests pass.
  Animated anchors, special camera bases and original-client acceptance
  remain open.
- Trace the stance dimensions and perspective projection used by
  callout targeting. Seven offline native screen scoring cases pass.
  The server still approximates the native projection from its combat
  capsules. Original-client acceptance remains deferred.
- Classify the three client code references to the targeted Acknowledge
  action's type key. Nine offline native checks cover its STU type
  methods. The effect handler and original-client acceptance remain open.
- Resolve the Need Healing source tag from the seven tagged 104319
  player body definitions. The selection regression exercises the
  distinct target branches with Soldier: 76 and Mercy. All 81 focused
  offline tests pass. Runtime tag mutations and original-client
  acceptance remain open.
- Use expanded static geometry for callout target visibility with the
  static category packed by both authored ray profiles. Two native
  asset-to-request cases and 96 offline tests pass. The source tag
  predicate, dynamic visibility and original-client acceptance remain open.
- Verify the authored callout recipient classes and native chat dispatch.
  All 29 native recipient and relation-tail cases and 34 offline wheel
  and codec tests pass. Entity service lookup and original-client chat
  acceptance remain open.
- Trace marker presenters to their entity and mode resources and verify
  the authored wheel auxiliary scope targets. The 36 focused offline
  tests pass. The targeted marker effect and original-client scope
  scheduling remain open.
- Forward the selected marker from 21608 to the authored Acknowledge
  branch as an entity parameter. The zero-marker packet still sends
  05AC to the aimed teammate. All 74 focused offline tests and six
  native entity-value cases pass. The marker action's effect and
  original-client acceptance remain open.
- Verify that both general decal cleanup loops retain type 1 wheel
  sprays. All 24 native instruction cases pass with mixed decal types
  and flags. Replacement and state cleanup use the keyed removal path.
  Original-client acceptance remains deferred.
- Resend spray placement to the owner and observers when the equipped
  spray changes at identical geometry. All 73 focused offline tests and
  six native decal replacement cases pass. Independent expiry,
  attachment production and original-client acceptance remain open.
- Verify the original spray ray's candidate mask, exclusion list and
  dispatch in 22 offline instruction cases. The wheel enter continuation
  selects its plug from the hit bit even when the collector returns an
  entity and shape. Dynamic attachment production and original-client
  acceptance remain open.
- Load the expanded static ray cache for spray placement and include its
  geometry in collision replay fingerprints. An offline Practice Range
  ray hits a surface that the movement cache omits. All 26 focused collision
  and wheel tests pass. Other maps require prepared ray caches. Dynamic
  attachments, decal lifetime and original-client acceptance remain open.
- Resolve nested model animation durations using the authored category order
  and parent categories. The local timing table covers all 284 untagged and
  eight tagged equipped mappings in the three wheel categories. All 97
  focused offline tests and nine native nested model-query cases pass.
  Active model remaps and original-client playback remain open.
- Read primary animation records from direct model graphs. The runtime
  table now covers 264 of 284 untagged equipped mappings and all eight
  tagged mappings. An offline wheel selection confirms Soldier: 76's
  Heroic emote naturally finishes at 5000 ms. All 97 focused offline
  tests and four native model-query cases pass. The body replay
  fingerprint includes the timing table.
  Other graph shapes and original-client playback remain open.
- Resolve the eight tagged D.Va emote unlocks against the known body
  definition. The pilot falls back to the base Heroic alias and no
  equipped blend set. The mech definition accepts the authored assets.
  All 91 focused offline tests pass. Live mech relation and skin remaps
  remain open. Original-client acceptance is deferred.
- Feed the wheel emote graph its movement and logical-button cancel inputs.
  Take a Knee remains in its loop while idle, takes the 367 ms exit
  animation on primary fire, and releases the wheel stack through the
  authored wait. Body traces record the optional grounded command input.
  All 145 offline tests, seven native mover cases, and six native held
  button cases pass. Other model graphs and original-client playback remain open.
- Resolve animation duration for equipped emotes with a static category
  switch. The optional runtime table contains 78 blend tree sets from
  the local 104319 XML, with 73 matching equipped unlock mappings.
  The offline wheel test reaches the Take a Knee loop after its 1067 ms
  intro. All 119 focused offline tests and four native model-query cases
  pass. Other animation-data graphs, model remaps and original-client
  playback remain open.
- Follow the animation state's loop flag and subtract elapsed time from
  authored durations. The emote graph can finish a non-looping state with
  an empty alias. Twelve native instruction cases cover duration selection
  and scheduling with fixture services. All 89 focused offline tests pass.
  Equipped model duration lookup and original-client playback remain open.
- Release the emote's priority stack and helper when its authored
  graph reaches a terminal action. The owner frame retires the old
  descriptors and accepts a new selection after the existing cooldown.
  All 50 focused tests pass offline, including finish and priority loss.
  Natural animation timing and original-client playback remain open.
- Route valid 21616 cosmetic-use reports to the originating spray or
  voice instance. All 41 focused tests and five native serializer cases
  pass offline. The server's unlock-use side effect and original-client
  acceptance remain open.
- Replicate the local point and normal for spray hits with a declared
  attachment pose. Both streams carry the entity and optional anchor
  key. All 44 focused tests and eight native reconstruction cases pass.
  Production dynamic hit discovery and original-client acceptance
  remain open. The preceding emote and snapshot suite also passed all
  66 tests.
- Resolve and replicate equipped blend tree sets for 284 untagged emotes.
  The offline owner-frame test decodes Soldier: 76's Take a Knee as
  06B2.021. All 55 focused tests and six native lookup-tail cases pass.
  Tagged D.Va emotes and original-client animation playback remain open.
- Verify the original Acknowledge action's 05AC fallback from a 21608
  packet with no selected marker to the aimed teammate. Trace the
  distinct marker action's STU registration and 05FE's animation
  category use. All 15 wheel tests pass offline. The marker effect
  and original-client acceptance remain open.
- Route targeted communication through the authored 05AD relationship and
  pet-relation checks for current match player bodies. The 21608 receive
  test verifies that the aimed teammate receives the directed message and
  that opposing players and free-for-all trigger the ordinary callout.
  All 58 focused offline tests pass. Deployable targets, acknowledgement
  markers and original-client acceptance remain open.
- Feed visible match players into the authored 05AD target states.
  Candidate selection follows the authored range, aperture and
  screen and world distance weights. The server uses its combat
  capsules and static collision cache. All 92 focused offline tests
  pass, including target alignment, occlusion and range. Native
  recipient gates and original-client acceptance remain open.
- Identify the 0170 Acknowledge target as a registered UI marker's
  script owner. Seven offline native cases cover selection, radius,
  ties and invalid candidates. Marker acknowledgement handling and
  original-client acceptance remain open.
- Accept 104319 ClientOutInstance 21608 selections through the game
  channel. The server delivers the action and flag to the sender's
  current body as 02A3. All 85 focused offline tests pass, including
  the 21608 byte-level receive test. The 21608 target entity,
  additional 02A3 parameters and original-client acceptance remain open.
- Identify the wheel's authored selector and native action event.
  Three offline cases verify the action GUID, flag and integer passed
  to the dispatch service. The previous property queue trace belongs
  to the text chat callback. The event's conversion to a server
  message and original-client acceptance remain open.
- Place equipped sprays on eligible static map surfaces within the
  authored 4.5 metre range. Hits enter owner and observer frames.
  Empty slots and misses take the graph's failure path. Dynamic
  attachment, native lifetime and client playback remain open.
- Encode resolved spray placements in owner and observer body frames.
  Two packed directions, the point, and optional attachment data use
  the 104319 writer's layout. The 89 focused tests, 2,051 native
  direction comparisons and 540 native writer cases pass.
- Correct the cosmetic paths using the 104319 STU registration and
  equipped-slot routines. 02CF reads a spray unlock and 0686 reads the
  voice unlock's .00D effect. The extractor found 1,043 voice effects.
  Four native type registrations and 200 original lookup-tail cases
  pass. The focused suite passes 96 tests. Spray placement,
  client-side cosmetic access and original-client acceptance remain open.
- Resolve the selected equipped voice unlock from the account's four
  voice slots. The Soldier: 76 fixture exercises the alternate slot,
  and 100 original evaluator-tail cases verify the lookup. All 76
  focused tests pass. Voice playback, ordinary spray playback and
  original-client acceptance remain open.
- Resolve equipped emote aliases from the account loadout and 104319
  unlock metadata. The selected slot reaches the 023A animation graph
  through 069A's PlayScript parameter. The extractor covers 284 untagged
  unlocks. All 71 focused tests pass. Eight tagged D.Va unlocks, the
  blend-tree lookup and original-client acceptance remain open.
- Replicate directed 05AD callouts in order, with the synchronized
  speaker data sampled separately for each action. Owner and observer
  frames preserve that data across a lost acknowledgment. All 75 tests
  and both 1,555-frame native reader probes pass. Target selection, recipient
  rules and original-client acceptance remain open.
- Evaluate directed game-message expressions and bind the sender on the
  recipient's entry. All 20 authored 05AD routes reach the chosen body
  in offline fixtures, and all 97 focused tests pass. Target selection,
  recipient playback and original-client acceptance remain open.
- Emit the 0686 localized callouts as native short actions in owner
  and observer frames. Cumulative copies retain their first chunk stamp.
  All 87 focused tests and both 253-frame native reader probes pass.
  Original input, targeted callouts, and client acceptance remain open.
- Start the shared 0686 graph for fixed callouts, configurable callouts
  and sprays. Its authored text map and first spray pulse now replicate
  through owner and observer frames. All 83 focused tests and the
  offline comparison of 20 authored text rows pass. Callout delivery,
  equipped effects and original-client acceptance remain open.
- Resolve the four spray slots from the 104319 table used by 0686.
  All 1,544 offline native comparisons agree and 66 isolated tests pass.
  Equipped-spray playback and original-client acceptance remain open.
- Route the authored emote PlayScript calls through the player body VM.
  The offline owner-stream test decodes 069A, 023A and 1040 with a fixture
  for the equipped animation. Loadout resolution, repeat selection and
  original-client acceptance remain open.
- Resolve the four emote and four voice slots in original 104319
  order. All 1,544 offline native lookup comparisons and 27 focused
  wheel, replay and snapshot tests pass. Equipped-item execution and client
  acceptance remain open.
- Resolve the wheel's authored 104319 action categories. Offline 02A3
  selections reach the fixed and configurable callout branches and the
  emote and voice-line branches. Slot resolution, original selection
  transport and playback remain open. Original-client acceptance is deferred.
- Mount the authored 05AD communication and 02CF voice-line graphs on
  match-owned player bodies. The Practice Range regression decodes both
  child descriptors and their initial states through the ordinary body
  create and owner stream. Body traces carry the wheel startup policy
  so offline replay starts the same graphs. Wheel selection, broadcast
  and presentation remain open. Original-client acceptance is deferred.
  All 584 game tests passed with the prepared 104319 runtime.

#### Rialto PvE

- Retire the manual Talon Sniper's aim stack on stop, target change,
  or primary input release. The real-map probe verifies both aim
  retirement and cancellation of the in-flight shot, then hits for
  100 after reengagement. The windowed client ACKs aim retirement
  after `{` and McCree takes no further damage.
- End the manual Heavy Assault's minigun stack on stop or attack
  interruption so the original client retires windup and firing.
  The real-map probe verifies stop and reengagement. The windowed
  client confirms windup retirement and no extended muzzle flashes.
- Cancel a manual NPC's previous close attack or Heavy Assault charge
  when a different player retargets it with `0`. Repeating the command
  for the current target preserves the attack. Target changes discard
  queued presses. The real Rialto resource fixture verifies immediate
  charge cancellation and the authored cooldown with simulated transport.
- Send the original 09F7 hit voice to McCree's client when a living
  manual Talon NPC starts a damage or Flashbang reaction. The 104319
  client resolves the shared ACB3 key through the target's own voice
  set. Coalesced Fan hits reuse the current reaction and voice. All 569
  game tests passed. Native recording confirms Trooper, Enforcer,
  Assassin and Sniper playback. Heavy Assault selected the expected
  line and its audible output remains unverified.
- Let Talon damage animations finish through Fan the Hammer bursts.
  The Rialto simulation recorded six damaging hits and two complete
  animation states on the Heavy Assault. Flashbang can still interrupt
  a short reaction immediately.
- Play the reconstructed Talon damage animation after McCree quick melee
  and nonlethal Deadeye. The real-map probes distinguish this reaction
  from Flashbang and preserve the lethal Deadeye death path. All 565 game
  tests passed. Rendered animation and target-side audio still need
  original-client acceptance.

#### Game link

- Preserve nondecreasing hit-notice frames when body-create ACKs release
  hits out of order. The encrypted-link regression reproduces the older
  frame and the 104319 handler replay verifies it would be discarded.
- Resume the game frame immediately after the last JAM field, including a
  final packed boolean. Preserve alignment between message headers and the
  standalone lobby codec. Replayed the 104319 reader on the captured
  Deadeye crash packet and added a regression for single and batched
  elimination notices. The original client survived a lethal Deadeye and
  then reloaded, rolled and hit another Talon Trooper with Flashbang.
  All 565 game tests passed with the prepared Practice Range runtime.

#### Junkenstein

- Route the Summoner's authored 185D cast and confirmation inputs to its
  possessed body. The original Normal wave fills the first ultimate and
  waits for an eligible close defender. The wave replay lets the AI deploy
  the 4000-health shield and spend its charge without supplied inputs or
  charge. Applied beam damage now enters the original 0B8B charge graph,
  using the scene's two live teams for the hostility check.

- Send the shield's 26B0 create, health updates and destroy through the
  acknowledged entity stream. A transport replay verified the initial
  0033 and 156C graphs after create acknowledgement, the current health
  when joining during a cast, and removal at expiration. The focused
  suite passed 297 tests. Original-client shield rendering remains open.

- Apply the Three They Were blue-team Damage Dealt rule (2539) at 120%
  to body and barrier hits. An offline Arcade-card comparison measured
  60 damage in the three-slot challenge and 50 in Normal for the same hit.

- Run Volatile Zomnics' 2B33 proximity search against living defenders
  within the authored reach and with a clear line of sight. A wave replay
  triggered the authored detonation and recorded defender damage.
- Apply the Frenzied Stampede movement modifier to the gate approach.
  The challenge replay measured both the scripted increase and the
  resulting higher movement speed. The same Expert tier without the
  challenge produced no Frenzied speed samples.
- Start Shocking Surprise's authored tire generation from an enemy
  death, resolve its 0E60 narration to the original enUS voice line
  E39E, and run the 0CB7 tire startup state. A replay of the Arcade card
  killed its first Zombardier and spawned a Shock-Tire from that death.

- Accept the authored 0045 pose-rate cue on living linked Junkenstein
  enemies during the phase exit. A replay with a surviving Summoner
  passed the previous frame 7811 fault and continued to frame 10500.

- Prevent persistent message senders from waking receivers in the
  same retiring graph. This fixes the 0CBC/133 cleanup fault during
  enemy retirement. A teardown regression reproduces the fault before
  the fix. All 345 focused tests passed with the fix.

- Create the Summoner's 26B0 shield from the authored pet state and attach
  the 0033 and 156C scripts. Bind the owning controller and the live
  health pool. A seeded cast and hitscan replay creates the 4000-health
  shield at the map marker, passes allied rays, absorbs a defender shot
  and removes the shield when its health reaches zero. A second replay
  confirms projectile collision, the authored half-damage tag, and
  removal at the original 12-second lifetime. The default 104319 runtime
  now contains the authored shield definition, target tag and model collision.
  Original-client visuals still need verification.

- Resolve the Summoner's authored map placement vectors from their
  message arrays. Confirmation follows the cast branch and the two
  156B voice states resolve to the original 104319 enUS lines. The
  opposing team receives the cast call. A replay with seeded charge
  and input now stops at the shield creation state, 156B/17.
  Prepare the authored 26B0 entity and its 156C receiver for that state.

- Keep the Summoner's sustained beam running when the original body
  enables its beam criterion. The authored target effect only reports a
  criterion to the caster. The NPC controller has no player stats
  record. A close-range replay clears the prior frame 1752 fault and
  runs through frame 2000 while the beam damages a defender.
- Route the Summoner's placement direction through its authored 185D
  facing state. A charge-seeded replay resolves the placement marker and
  sends position and orientation to 156B without a facing fault. An
  input-seeded diagnostic reaches 156B/57, where the placement cast is
  still unsupported. Normal autonomous placement remains open.

- Count the admitted defenders for the authored hero-ready switch so an
  underfilled Arcade match can start. The count follows players who leave
  during selection. In a one-player replay with four available slots,
  enemies spawn, damage the player and destroy the gate without any
  injected combat. The match emits 06E1 and retires all enemies in phase 5.
  Replay all 14 Arcade cards with their extracted rules and one defender.
  Each advances past hero selection to its first enemy spawn.
- Replay the current Normal encounter from hero selection through victory.
  The four-defender server fixture reaches phase 5 at frame 35500 with
  the 06E0 action queued and no registered enemies. The fixture applies
  defender damage through combat to advance the waves. In a separate
  Endless encounter, an authored Reaper spawn descends from the balcony,
  pursues defenders and deals about 748 shotgun damage autonomously.
  The full Endless fixture reaches 50000 frames with later waves and
  repeated bosses, with no script fault or premature result.
- Install the extended Junkenstein data in the local 104319 runtime pack.
  All 646 existing graphs are unchanged. The three added graphs and Witch
  body/controller records match the verified candidate. Preserve rollback
  copies of the previous bundle and its provenance. The default bundle
  passes all 210 related server tests without a graph override.

- Use the Summoner controller's close and distant target slots to select
  beam or charged projectile fire. Offline match replays verify both
  weapons switch and hit without injected input. A separate replay
  verifies charged projectile hits from the authored spawn position.

- Drive the Witch's ally and defender slots from live encounter bodies
  and follow her controller's weapon-switch states. Report active boss
  volleys at their firing frames so projectiles use the aim of each
  shot. An offline match probe verifies pistol hits, full restoration
  of a wounded ally and a return to pistol fire. All 208 related tests pass.

- Reevaluate the mode's authored completion conditions when their
  inputs change. A focused final-wave replay reaches the victory branch,
  encodes its 06E0 action in a three-fragment reliable frame, and advances
  to phase 5 after the cinematic and enemy cleanup. A separate replay
  destroys the door through its authored damage message, emits 06E1,
  and reaches phase 5 with a defeat result. The original-client sequence
  remains to be verified.

- Apply the Witch's 0019 staff effect on the recipient through graph 0079.
  A focused replay with a manually selected ally verifies healing and
  removal of the recipient graph when the beam disconnects.

- Accept the tag array carried by the late-wave boss message when the
  original 0CBC filter finds a matching live body. The tests cover a
  single tag and arrays with both matching and missing tags.

- Recheck the authored wave roster when a tracked body dies or is removed.
  The final phase now accepts all three boss completions and the optional
  branch before broadcasting its original 06C8 message in a focused Match
  replay. All 206 related tests pass. Full-match outcome and original-client
  presentation remain open.

- Run Roadhog's 00CB auxiliary callback in the headless encounter and
  route its follow-up voice message to live defenders. A focused offline
  replay clears both callbacks and the 8-second timer.
- Resolve the Witch's local input gate and the original ally-only death
  queries. Bind defender health to the live combat pools and reuse the
  model-state rule for the later 0D03 entrance. The Witch initialization
  and death probe passes. All 277 related tests pass.

- Restore signed pitch for the authored 00CB body aim lock. The headless
  Endless replay clears the aim query and stops at the subsequent auxiliary
  effect callback. All 212 related tests pass.

- Prepare the Witch body and controller from the original encounter assets.
  Bind her encounter skin voice set, apply the weapon target-tag exclusion and
  wire the authored controller states. An exploratory four-defender probe
  reached the Witch's death and exposed a separate ally query. The confirmed
  native initialization flag and the death query still need host support.
  All 211 related tests pass.

- Run Symmetra's death filter against the current killer team, target
  tags, and the authored entity variable. Both offline four-defender
  replays clear her death path and retire her body and controller.
- Send the four 0CB3 late-wave 06D3 messages to mounted 0CBC instances
  and evaluate the tag delivered by each message. Declare the mode
  owner's absent body modifier component for the Endless 0CBA spawn
  branch. Project the 2035 sound and select authored 0CB7 and 0924
  narration by the supplied hero. Passed 190 related tests.

- Bound ordinary Zomnic and Zombardier corpse lifetime to eight seconds
  after a kill. Retire both the body and controller through the scene
  scheduler, without running the gate self-destruction branch. The
  replay returned to zero registered enemies after the first waves.
- Project Roadhog's authored chain-hook contact states through the
  existing body observer stream. Four-defender offline replays passed
  the previous hook fault and recorded Roadhog damage in both modes.
  Endless also ran Junkrat's attack, death and retirement. The test
  applied defender damage through the server combat entry to progress
  the waves.
- Resolve the Endless 1062/1063 wave cues with the available authored
  narrator variants and enUS sample lengths. The two ultimate actions
  at 0B8B nodes 14 and 16 use the original PC base Action factory.
  Extend the existing NPC stat state to node 52 when the player stats
  component is absent. Restore shield-only regeneration for the boss
  body's authored 0033 state. All 173 related server tests passed. Full
  victory, challenges and original-client acceptance are open.
- Extend the 104319 relay's Gallery-only grid and row-cache roster
  with 23 named NPCs. A Windows fixture installs the patch and verifies
  code protection. The compiled branch matches the native Unicorn
  replay, preserving the original checks and four non-Gallery call
  paths. Install the rebuilt local DLL at the launcher path and keep the
  prior DLL as a rollback copy. The original-client menu and previews
  remain to be verified in a new session.

- Resolve an entity-valued CreateEntity position through its bound
  transform, preserving the original marker value for downstream
  script inputs. Unbound markers still fault before allocation.
  The offline boss allocator loads the four authored hero/controller
  pairs and the scripts reachable from their startup definitions.
- Accept a public schema that names its own graph, including the
  bosses' common body graph `0033`. Queue component-level literal
  floats as owner variables before ordinary Entry execution. All four
  body/controller pairs pass isolated allocation and schema preflight.
  Reaper and Symmetra queue `1A55 = 1.0`, and Roadhog queues the
  authored float32 value of `0.85`. Other component config forms and
  foreign public schema references remain strict. The Normal Revenge
  and Endless offline waves both allocate Reaper with controller
  `1958` at 152,016 ms. His body then stops at the authored tips State
  `0020` node 22 before combat. Passed 258 focused tests and 12
  ownership tests for this slice.
- Follow the missing-service branch for the tips State in strict
  headless execution. Native replay of `9FD280` and `9FD300` shows
  both callbacks return without invoking their consumer when the
  selected host slot is empty. The isolated Reaper body advances to
  the UX presenter at `0020` node 40. Live tips presentation and
  the boss's combat loop remain open.
- Advance Reaper startup past the UX presenter in the offline host that
  explicitly lacks the presentation service. Resolve the pet relation to
  a typed null entity for a bound body known to lack component 72. Both
  Normal wave probes reach the common body graph `0033` node 66 at
  152,016 ms. The authored shield predicate now reads pool capacity
  separately from current health. It is false with no shield or with a
  full shield, and true for a depleted shield. The isolated controller
  resolves its possessed body's current health and reaches `0AAA`
  node 3. Passed 272 focused tests. The remaining body and controller
  states still block combat and live client acceptance.
- Implement the common body's delayed branch state `B591EBFE` from
  callbacks `1B99670` and `1B99820`. Preserve the initial branch,
  independent branch predicates and timers, and cancellation when a
  predicate changes. Write its conditional branch bits in owner and
  observer frames. The Normal Revenge and Endless offline probes now
  advance to the separate `0033` HealthPool state at node 1 after Reaper
  spawns. Its isolated inputs specify 250 health. Passed 284 focused
  tests, including owner and observer codec round-trips. The body pool
  service and controller weapon state `0AAA` node 3 still need
  implementation.
- Validate the three common `0033` base pools against the preallocated
  body records when the authored initial amount matches capacity. Preserve
  damage already applied to those records. Resolve the two normal-pool
  totals using the native component 51 getters at vtable offsets
  `48` and `58`. Read the active mode in Reaper's `0043` graph and
  preserve the constant-false result of native evaluator `CEF730`.
  Both Normal offline waves now reach `004B` node 28 at 152,016 ms,
  where the data-flow mapping requires its scene registration service.
  Read the authored controller weapon identifiers for the offline scene,
  retaining the three distinct Roadhog controls on slot 0. Passed 333
  focused tests. Reaper's controller weapon state and live scene
  replication remain open.
- Bind the bosses' data-flow providers to their scene script component.
  The registry preserves distinct providers for the same resource,
  exposes their typed answers, and removes registrations on state exit,
  component detach or fault. Reaper's authored `05FD` provider answers
  `1.0`. Apply literal any/all/excluded target tags after the existing
  entity-mask checks. The body now resolves
  `D3EB8D87` from declared component 92 presence, which the offline
  controller lacks. Replayed the native bit selector and result tail for
  four cases. Both Normal offline waves reach the networked `96F1DBCF`
  state at `01C7` node 7, 152,016 ms into the encounter. Reaper's
  isolated controller still stops at `0AAA` node 3. Passed 355 focused
  tests.
- Sample the boss's ordinary mover in `01C7` and publish its movement
  flags, changed outputs, and takeoff and landing plugs. Matched 147
  cases against native `D3D7AD` arithmetic and corrected the observer
  codec for the high bits. Foreign mover subjects and extended movement
  records remain strict. Reconstruct the encounter's scoped `0422`
  tag from the two authored producer nodes and `0E24`'s required-tag
  query. Cleanup removes a grant without deleting static tags or another
  state's grant. This reconstructs the server tag effect from the assets.
  Both Normal offline waves now stop at the `FDBB0B67` entity-scale query
  in `01C7` after spawning Reaper. Passed 359 focused tests. The broader
  run still has two legacy owner-frame crash fixtures whose exact bit
  assertions also fail with the new state and observer changes disabled.
- Resolve `FDBB0B67` through the selected entity's live scale reader.
  Advance explicitly bound forward scopes with the scene frame, and let
  the derived `E13B30A8` UX state take its missing-presenter branch in
  the headless host. The Normal Revenge and Endless offline waves
  both spawn Reaper at 152,016 ms and reach the controller query
  `1ED4F039` in body graph `01CF` node 31. Controller graph `0AAA`
  node 3 and live client acceptance remain open. Passed 361 focused
  tests and Ruff.
- Read `1ED4F039` from GMP stats on the body's linked controller.
  Replaying `CD26D0` through the native bool writer confirmed that an
  absent stats component preserves the destination and a present one
  writes its live flag. The Normal Revenge and Endless offline waves
  now pass `01CF` and reach the server stat state `441B50E4` at `0B8B`
  node 66. An isolated body reaches the `ABB6C23E` identifier query;
  the isolated controller still needs the server behavior for `0AAA`
  node 3. Passed 362 focused tests and Ruff.
- Apply the Zombardier's authored gravity to volley `0CA1` node 14.
  Its controller's slot 0 maps `023A.01C` to logical button `0x1D`,
  which the body graph listens for. The offline wave probe links a
  test target and supplies one button-down edge after the authored
  listener arms. Both Normal Revenge and Endless fire twice before
  57 seconds. In an isolated collision run, the authored `16F2`
  volley launched at 30 m/s with gravity 20 and dealt 60 damage to
  the test target 8 m away. This covers the volley and server impact.
  Automatic target selection, fire-control scheduling, and client
  projectile delivery still need live scene integration. Passed 140
  focused tests, including Flashbang flight and projectile timing.
- Drive Zombardier slot 0 from the closest reachable living opponent
  supplied by the scene host. Check the low arc with the server's
  fixed-step sweep, and hold the authored logical input after the
  weapon graph arms. Both Normal wave replays spawn two Zombardiers
  that acquire a defender, fire through `0CA1`, and deal a combined
  200 damage before releasing input when no defender is reachable.
  The fixture uses stationary defenders placed before either enemy
  spawns. Native target scoring, leading moving targets, movement
  into firing range, and live match integration remain open. Passed
  141 focused tests, including ally, wall, and target-loss cases.
- Schedule a bound Zombardier's input in `SceneHost` and submit its
  `0CA1` volleys once to Match combat. A launch uses the current scene
  frame so it starts flying on the next tick. Retiring the controller
  releases held input and prevents a reused ID from inheriting the
  weapon binding. Already launched projectiles can still hit. An
  isolated run of the extracted weapon graph launched on frame 47,
  retired the controller, and hit for 60 on frame 63. Passed 125
  focused tests, including the Match frame and retirement path.
  The default Arcade scene factory, enemy death replication, and
  native client projectile delivery remain open.
- Route combat damage for registered scene enemies to their scene VM.
  Lethal damage writes terminal health, cancels pending presses, and
  posts `003E.025` with the actual killer. The scene's corpse request
  retires the paired entities and removes the match actor and vitals.
  The extracted Shock-Tire `0C93` retired the pair on frame 8 after
  self-damage or a kill by another enemy. Passed 126 focused tests.
  Other enemies' ordinary death timers and client destroy delivery
  still need separate verification.
- Prepare an external Junkenstein graph bundle with seven authored
  body/controller pairs, the gate, and 27 additional graphs. The
  loader isolates encounter startup definitions from playable hero
  definitions and preserves ordered AI weapon controls, including
  Roadhog's three actions in slot zero. All 14 entity components
  passed startup allocation through `SceneHost`. The reachable set
  contains 110 graphs with the existing `0F9C` gap. The accepted
  Arcade bundle retains its deployed hash. Passed 135 focused tests
  with the candidate. Both Normal wave replays reach 62,399 ms with
  the same Zombardier fire inputs and 200 damage. Scene allocation
  and replication still need to be wired into the default match factory.
- Mount the Junkenstein CreateHero allocator on a configured match
  scene. Validate the requested controller against the prepared pair,
  then bind possession, health, script components, and Zombardier
  weapon control. A controller setup failure releases the body and
  both bindings before the allocator advances. The extracted `0CBA`
  action allocated all seven authored pairs and wrote back each body
  ID. A follow-on isolated run reaches `0C89` node 48, which still
  needs the encounter's area-damage services in this host. Passed
  128 focused tests. The default Arcade factory and native replication
  still need integration.
- Resolve `0C89` area-damage searches for match-owned Junkenstein
  enemies and apply each victim's script-computed damage through combat
  vitals. The health-pool search returns an empty list for the gate,
  whose encounter meter uses a separate message. Offline playback from
  the extracted `0CBA` allocation reached `0C89` at frame 298 and dealt
  50 and 34.318 damage to two defenders at different distances. A
  separate replay supplied a reference entity to the authored team
  predicate and excluded its nearby ally. The search uses bound combat
  bodies and feet distance. Passed 180 focused tests. Native shape and
  classification parity, default Arcade hosting, and client contact
  effect delivery remain open.
- Run Zomnic and Shock-Tire gate approaches in the match-owned scene
  scheduler. Publish the collision mover's pose and signal the authored
  `0C87` arrival entry once. Stuns pause movement and retirement releases
  the route. Offline replays allocate each enemy through `0CBA` at an
  original wave's sampled spawn, traverse the 104319 map collision, deal
  20 and 60 gate damage respectively, then retire both body/controller
  pairs in both modes. Passed 181 focused tests and Ruff. Default Arcade
  hosting, client presentation, and native route parity remain open.
- Submit authored `0CBA` wave spawn searches to the match-owned scene's
  collision sampler. Slice candidate work across frames, retain candidate
  order, and drop queued work on cancellation or retirement. Only return
  a result when the search meets the authored minimum. Both four-player
  Normal replays produced 172, 56 and 100 positions across three searches,
  spawned 14 enemies through the authored wave by 62,399 ms, and recorded
  280 gate damage. Passed 182 focused tests. The replay supplies headless
  player and presentation services. Default Arcade scene setup and native
  navigation parity remain open.
- Resolve Junkenstein enemy filters and participant queries from the live
  scene combatants. Keep player and enemy sources separate. Exclude dead
  bodies from the living participant query and retire their records with
  the entity. Preserve the owner-supplied combined roster and the array
  filter provider for other entities. Both four-player Normal replays use
  the match's enemy filters and roster through 151,999 ms. Each spawns 26
  Zomnics, three Zombardiers, and one Shock-Tire. The tire's gate hit at
  123,008 ms accounts for 60 of the 580 gate damage. Timing differs from
  the immediate-sampling fixture. The replays still supply player and
  presentation services. Passed 205 focused tests and Ruff.
- Allocate all four Junkenstein bosses from the encounter's prepared
  body and controller pairs. Read the exact body override for each pool,
  declare pet-component absence from the definition, and attach the
  mover snapshot, data-flow providers and forward scopes. The Normal
  Revenge wave now allocates Reaper at frame 9502. At frame 9503 the
  body reaches the unimplemented `0B8B` stat state at node 66. Isolated
  allocation passes for the four bosses. Their combat logic and client
  synchronization remain open. Passed 223 focused tests.
- Follow the verified 104319 base State lifecycle for the matching Reaper
  controller placements in `0AAA`. An isolated authored controller starts
  nodes 2, 3, 4, 5, 10 and 28, then stops on `4FC9D3E1` in `0C83`. The
  server-only `441B50E4` stat state remains strict because the PC base
  State fallback provides no evidence for server stat updates. Decode
  unkeyed animation categories with the native resource literal rules.
  Roadhog's body passes the empty category in `01EF` and reaches the
  identifier query in `0BA4`. Passed 197 focused tests.
- Notify scene script watchers when their observed controller gains,
  changes, or loses its current body. Retirement drops the subscription
  for that controller and releases bodies before an entity ID is reused.
  The isolated Reaper controller now reaches `0C83` with the match's
  possession service. The Normal Revenge wave also reaches 151,999 ms
  with 30 spawns and 580 gate damage using this service. Replaying the
  original PC loader and evaluator for `4FC9D3E1` and `7DCA538E` produced
  40 failed evaluations with unchanged
  destinations. The authoritative meaning of both queries remains open.
  Passed 198 focused tests.
- Assemble a Junkenstein candidate through the Match scene factory. Use
  the exact 104319 map variants, the 16B2 mode component and the selected
  0C5's shared and primary roots. Both modes start 19 scene components,
  including the authored door. The factory mounts the enemy allocator and
  PlayScript queues. Both four-player Normal Match replays reach frame
  2499 with nine authored spawns and 100 gate damage. Player readiness
  and presentation services in these runs come from a headless fixture.
  Passed 216 focused tests. Default Arcade mounting and client replication
  remain open.
- Bind the candidate's team-zero player controllers and selected bodies to
  the encounter. Start the authored `0C90` readiness sender from the
  Match's accepted hero pick and route `06DE` and `14D4` to the live team
  receivers. A hero switch rebinds the body while retaining one sender,
  and leaving retires both bindings. Both four-player Normal replays use
  Match's `21616` picks and reach frame 2499 with nine enemy spawns and
  100 gate damage. The replays still supply headless presentation and mode
  services. Passed 216 focused tests. Default client entry and replication
  remain open.
- Publish match-owned Junkenstein bodies through the existing combat entity
  stream. Capture their initial pose and pools once for each viewer, withhold
  movement until the create is acknowledged, and retire published bodies
  when the scene removes them. An encrypted Zomnic replay drops its first
  create and verifies the retry, movement, terminal health, and destroy.
  The first Zomnic from the extracted Normal Revenge wave also produces a
  decodable create with team and health at frame 1408. Passed 162 tests,
  including packet-loss and server-snapshot regressions.
  Scene mode and player script replication and original-client rendering
  remain open.
- Publish observer state for scene-owned enemy body scripts through the existing
  body stream. The extracted Normal Revenge replay decodes all four Zomnic
  script roots after the create acknowledgement at frame 1409, then decodes
  five script deltas before retirement at frame 2244. An encrypted regression
  also verifies that the destroy notice waits for the terminal script update.
  Passed 134 focused tests.
- Encode full tagged keyed arrays used by the Junkenstein mode scripts. The
  original 104319 reader reconstructed three encoded cases in emulation with
  array allocation supplied by the harness. Both extracted mode snapshots
  round-tripped 13 instances and eight keyed variables at startup. Their
  13,217-bit and 13,081-bit startup frames exceed the current datagram budget.
  Passed 74 focused tests. Mode transport and client acceptance remain open.
- Send large mode baselines as native statescript fragments after the mode
  entity's create is acknowledged. Keep the baseline pending until all parts
  are acknowledged, retry missing parts, and retain the latest waiting frame.
  Both extracted Junkenstein startup snapshots fit in two datagrams and
  reassemble bit-for-bit in the original 104319 routines, including after
  dropping the first part. Passed 84 packet, lifecycle and entrance tests.
  The Arcade entry has yet to use the scene baseline in a client session.
- Let an explicitly mounted Junkenstein scene supply the Match's mode
  baseline and reliable deltas. Wait for the mode entity create before the
  baseline and the complete baseline before hero select. The extracted
  0003 and 002A replays send encrypted map-load and hero-pick messages, lose
  the first baseline part, and each decode one full frame and 394 mode
  deltas before frame 2440. Passed 140 focused tests. Default lobby wiring
  and original-client acceptance remain open.
- Run the `0B8B` node 66 lifecycle for the encounter body with explicitly
  absent player stats. The 104319 asset `05BF.086` identifies a lifetime hero
  statistic, Time Building Ultimate. The authored state still runs when an
  NPC has no player record to update. With the extracted encounter, the
  first boss now reaches the `ABB6C23E` query in graph `0BA4` in both modes.
  Passed 133 focused tests. That query's authoritative server value and the
  rest of the boss combat loop remain open.
- Preserve the native empty identifier for `0BA4`'s player objective-stat
  gate on Junkenstein NPC bodies with a declared absent stats record. That
  gate leaves variable 7059 unset. Both extracted Normal replays reach
  Reaper's `05AD` resource-pair collector after startup. The same collector
  blocks isolated Reaper, Roadhog and Junkrat. Isolated Symmetra reaches
  `157E / 967463AB`. The original value reader reconstructed two authored
  resource pairs from the full subtype 7 wire format in emulation. Passed
  137 focused tests. The collector and the rest of boss combat remain open.
- Collect `05AD`'s ordered resource pairs and preserve full GUIDs in keyed
  lookup, ordinal selection, script snapshots, and type-12 wire values. The
  extracted assignment reconstructs all 20 pairs, matches 28 original
  selector cases, and produces a 1,579-bit value that the original 104319
  reader reconstructs in emulation. Isolated Reaper, Roadhog and Junkrat
  each produce a decodable observer body frame carrying all 20 pairs.
  Their controllers still stop at `0C83 / 4FC9D3E1`, `0BC6 / E0D2F3AA`,
  and `0CB5 / 4531992F` respectively. Both extracted Normal replays now
  reach Reaper's controller stop after his first spawn. Symmetra still
  stops at `157E`. Passed 141 focused tests.
- Follow the 104319 base State lifecycle for the verified Roadhog and
  Junkrat controller placements in `0BC6` and `0CB5`. Their native type
  chains select registry record 160 and constructor `1B702C0`. Isolated
  matches enter eight Roadhog and seven Junkrat root states before stopping
  at `0C83 / 4FC9D3E1` and `0CF3 / B7D2C9C0` respectively. The latter has its
  own native name-override class. Weapon-control behavior and the remaining
  boss combat loop stay open. Passed 142 focused tests.
- Follow the native `0CF3` display-name state when the authored owner
  target is known to lack component 92. The 104319 callback at `8E2EA0`
  resolves that component before it can publish the override. The
  isolated Junkrat controller reaches node 24 with the Dr. Junkenstein
  string, skips the write, and continues to the same `0C83 / 4FC9D3E1`
  query as Reaper and Roadhog. The write path for targets with component
  92 and original-client display remain unverified. Passed 143 focused
  tests.
- Preserve the original no-output evaluation of the two self queries in
  Junkenstein's shared `0C83` boss gate. Native emulation of the authored
  expression returns a successful boolean false with the captured PC
  fallback and true with either operand set above its threshold. Isolated
  Reaper, Roadhog and Junkrat advance to frame 64, where their body graph
  `14B1` reaches the unresolved `ED45C5E8` target selector. In both
  Normal mission replays the naturally spawned Reaper passes the gate
  and reaches the tagged participant action `0C95 / 42578342` at frame
  9503 (Revenge) or 3503 (Endless). Passed 144 focused tests.
  Original-client and full combat acceptance remain open.
- Resolve the authored `0C95` action's required `0321` tag against
  live map bindings. Both mission variants bind that tag to placeable
  `800000C8`. The original required-tag predicate accepts a matching
  tag and rejects a non-match in emulation. The action writes the
  matching array to variable 536 before continuing. Both Normal
  mission replays now advance to `0C95` node 5 (`FC16FF45`), the next
  unsupported controller state. Passed 145 focused tests. This change
  covers the authored map tag. The general dynamic tag collector and
  original-client combat remain open.
- Evaluate the yaw/pitch forward vector consumed by `0C95 / FC16FF45`
  using the original `CCC480` axis convention and float32 conversion.
  Six original-instruction cases with scalar and trigonometric adapters
  verify the zero, cardinal, combined and authored heading cases. Both
  mission variants resolve the same vector from placeable `800000C8`.
  The original state uses a priority-ordered record on the possessed
  entity's component 86 and removes it on cleanup. Reaper's `0022` asset
  has no explicit component 86 declaration, so runtime component
  construction and record consumption still need verification. The
  `1958` and `16FB` controllers both declare component 92, making the
  scene's earlier absent binding provisional until runtime construction
  is resolved.
  Passed 163 focused tests.
- Own the `0C95 / FC16FF45` direction record on the possessed body in
  a separate component 86 list. Resolve the authored priority 10,
  refresh the vector while active, and release the record on teardown.
  The two Normal replays register direction `(0.28089035, 0, 0.95973986)`
  on the naturally spawned Reaper body. They next stop at the difficulty
  health-pool state `0CBC` node 1 at frames 9504 (Revenge) and 3504
  (Endless). The scene's component 86 binding is explicit. Native body
  construction and the movement consumer still need verification.
  Passed 202 focused tests.
- Apply `0CBC`'s difficulty-selected health as a separate state-owned
  pool, with damage, healing, cleanup, and component 51 replication.
  The zero Normal Shock-Tire modifier preserves its base pool. Reaper's
  four authored difficulty amounts are covered by tests. Both Normal
  mission replays pass the health state and reach node 64
  (`76F3EAEF`). The instrumented Endless replay produces two records,
  with 250 base and 750 supplemental health. The additive interpretation
  follows the authored base and wave graphs. Original-client pool
  display and exact damage order still need acceptance. Passed 234
  focused tests.
- Follow the 104319 base State lifecycle for the authored `0CBC`
  continuations that use `76F3EAEF`. The original registry selects
  record 160. The team's numeric field has no verified server scoring
  behavior yet. Normal Revenge and Endless both advance past node 64
  to the distinct native mover state `6CC90892` at node 129.
- Bind component 92 on the seven authored Junkenstein controllers,
  whose 003 definitions declare schema `76AF64F0`. The original
  `F525E0` mapper and `18392F0` mask writer admit index 92 in each
  controller's declaration set. Register and remove
  the localized display-name records for their authored `0CF3` and
  wave-graph states. A wave name shadows the controller name until its
  state or source is retired. The positive component query exposes the
  zero-valued `08B6 / D9843704` state, which follows the verified PC
  base lifecycle. Isolated Junkrat writes `7108.07C` and reaches
  `14B1 / ED45C5E8` at frame 64. Passed 235 focused tests.
  Original-client name presentation remains open.
- Apply `0CBC / 6CC90892` to the bound mover's same-team contact
  mask and restore it when the state exits. The original `C363F0`
  filter clears bit 8 for team 0, bit 16 for team 1, and neither bit
  for the neutral case. Explicit peer contacts are refiltered on
  begin and end. Static map contact and collision fingerprints retain
  their previous behavior. Normal Revenge and Endless both advance
  to query `60146072` in `0CBC`. The Junkenstein scene still supplies
  static map geometry. Live actor proxy registration and original
  client acceptance remain open. Passed 342 focused tests.

- Bind `60146072` to the live wave health pools. The original component
  51 vtable entry `+50` reaches `5BC5B0`, which sums the maximum of each
  active slot in three 16-slot groups with float32 additions. A 178-case
  instruction replay covers all slots, inactive values and rounding.
  The `0CBC` Reaper switch stays false at exactly 75% and takes its true
  branch after damage crosses that threshold. Normal Revenge and Endless
  both pass the health query and stop at `0CE0` node 17, which requires an
  entity-control context. Passed 237 focused tests and an isolated switch
  replay. Original-client acceptance remains open.

- Trace the next Reaper state, `0CE0` node 17, through the original
  rule dispatcher and its protected model consumer. In 256 dispatch
  cases the registered rule requests setting the two model flags, with
  context-dependent restoration after removal. In 64 separate cases
  the original consumer sets or clears both flags and preserves the
  model when component 1 is absent. Recorded raw State 10, remote slot
  5, and the remaining context and model-behavior requirements. Passed
  37 focused Arcade, entrance, and entity-control tests. The deployed
  entrance assets still match the prior native acceptance hashes.

- Restore the authored Reaper spawn subtree below `0CE0` node 39. The
  original factory selects base record 160 for nodes 39, 40, and 42.
  Nodes 29 and 30 use the native ordered type lists and successor link
  callbacks. The isolated authored subtree starts and retires all six
  states. The diagnostic encounter uses a supplied entity-control context;
  the production provider for node 17 remains open. Separately verified
  130 original branch cases for model bit 45 at `6A4829` without assigning
  that bit a server collision or damage meaning. Passed 166 focused tests.

- Verify the next Normal Endless frontier at frame 3565 with a diagnostic
  entity-control context. The authored server-only `14B1 / ED45C5E8`
  recipient query resolves to the no-output base evaluator on PC. Passed
  15 original-instruction cases for the scalar and wrapper paths. Keep the
  unknown server recipient policy strict. Audit the gallery and gameplay
  model and look references of 23 named NPCs. Verify the three Halloween
  default themes have no runtime override and identify existing preview
  candidates for B.O.B. and Boat. The Gallery selector remains open.

- Read live Junkenstein player and enemy body rotations in `021D01CD` and
  `C8C4C20D`. The authored `0CA5` receiver's `00BD` facing check now uses
  the current body yaw. Verified the facing predicate in both directions
  and after turning back. Passed 190 focused tests. The `ED45C5E8` server
  recipient selection and original-client mission acceptance remain open.

- Bind the Junkenstein `65ABFCCC` team query to current player and NPC
  bodies. The Match fixture delivers `00BD` from actual `14B1` node 54
  to `0CA5` with an explicit recipient, preserving the singleton parameter
  arrays and the receiver's local team. Hero replacement retires the old
  binding. Passed 146 focused tests. Server recipient discovery remains
  open at node 53.

- Consume the authored `0C95` spawn-facing record in the Junkenstein
  scene. Apply the winning horizontal direction to the boss's body and
  mover, and mark changed yaw for normal movement replication. An actual
  `0C95` state test checks both direction updates and release on abort.
  The priority rule matches 560 native `BC2E40` insertion comparisons.
  The server applies the requested yaw directly. The native interpolation
  and boss pursuit and attack policy remain open. Normal Endless with a
  diagnostic entity-control context still reaches `14B1 / ED45C5E8` at
  frame 3565. Passed 216 focused tests.

- Mount the four boss bodies' authored weapon manager and weapon slots
  on their existing scene components. The empty slot zero stays empty and
  the primary weapon receives slot one. Route Reaper `0019` node 10 volley
  reports through its 20 authored pellet rays, using the shared ring
  reconstruction with a six-degree cone. The Match test injects the
  report and supplies the tuning lookup. It verifies 20 distinct rays,
  impact requests and a drained report queue. Automatic attack input,
  exact native dispersion and tuning resolution remain open. Normal
  Endless still reaches `14B1 / ED45C5E8` with the diagnostic context.
  Isolated Roadhog and Junkrat also reach that query. Isolated Symmetra
  reaches `157E / 967463AB` on the first update. Passed 98 focused tests.

- Resolve `157E / 967463AB` using the scene's active deployable IDs,
  grouped by controller and matched against the authored entity definition.
  Retiring an entity clears its ownership entry before its ID can be reused.
  The 104319 evaluator at `CCF2D0` reaches the original filtered count via
  `D24A20` and `C6CDA0`. Isolated Symmetra now passes that query and stops
  at `01A3` node 14, the `441B50E4` player stat state, on frame 2.
  Sentry creation and retirement during combat remain open.

- Run the `01A3` stat-time state for Symmetra's NPC body with a
  declared absent player-stat record. 104319 resolves this node class
  through base State record 160. Use the scene VM's native polling for
  live team lookups from Junkenstein player and boss bodies. The isolated
  Symmetra probe passes `01A3` and the watched `1571 / 65ABFCCC` lookup.
  Match the original failed evaluation for `157C / 4049CF77`, whose PC
  base ConfigVar 155 returns false without writing a value. Run the 21
  authored `185D` controller placements that select base State 160.
  The probe now enters 16 of those placements and reaches the shared
  `14B1 / ED45C5E8` target query at frame 64. Passed 201 focused tests.

- Supply current living team-zero bodies to the `14B1` encounter voice
  query used by the `00BD` route. Node 53 now supplies recipients to node 54
  directly, and the `0CA5` receiver retains its authored facing check.
  The Match test covers replacement on hero switch and removal on leave.
  Four isolated boss sessions each run 20 seconds without a VM fault.
  The natural Normal Endless wave without a diagnostic provider still
  stops at `0CE0` node 17 on frame 3504, where entity control needs a
  production context. Passed 201 focused tests. The original server's
  full voice audience rules, the `00B8` flag variant, and automatic boss
  attacks remain open.

- Bind Reaper's authored `0CE0` spawn rule to its match-owned script
  component. The headless model flag consumer sets bits 45 and 15 on
  entry and clears them on removal while preserving unrelated flags.
  The natural Normal Endless wave sets `0x200000008000` on frame 3504
  and reaches the `0CE0` voice stimulus at node 61 on frame 3597.
  Passed 215 focused tests, including spawn-rule removal. Collision,
  damage and original-client model behavior remain unverified.

- Resolve the five Reaper opening cues from the authored mode voice
  set `013B`, using the 104319 enUS sample counts for duration. Route
  the mode speaker and current defender through the existing 27500
  transport, ordered behind the Reaper body create. Deliver the three
  `0CE0` `06DE` actions to the authored player team receiver. Normal
  Endless submits `06B5` on frame 3598, retires the voice state by
  frame 3808, and reaches `0CE0` node 3 (`2F07848F`) on frame 4004.
  Passed 230 focused tests. Live audio and later cues remain open.

- Encode Reaper's `0CE0` cinematic time-scale State `2F07848F` with
  the component frame and authored delay for its start and release.
  Owner and observer payloads carry the 33-bit boundary selector and
  frame. Eight original callback cases and 12 writer/reader pairs agree.
  The two later `0CE0` placements that select base State 160 also run
  their ordinary lifecycle. Both the isolated branch and the natural
  Normal Endless wave reach `0CE0` node 45 (`9935FBC8`). The natural
  wave reaches it on frame 4004. Passed 162 focused tests. Client playback
  and any effects on the authoritative simulation clock remain open.

- Resolve `0CE0` node 45's pitch and yaw from the bound mover. Apply
  the authored zero-width aim limits while the State is registered and
  resume ordinary facing on removal. Observer frames and owner deltas
  carry the linked-State field. Seven original yaw helper samples agree
  with the signed heading convention. Normal Endless clears the earlier
  spawn model flags and enters the aim lock on frame 4004, then stops
  at `0CE0` node 77 (`06BD`, Reaper's own voice cue) on frame 4017.
  Passed 152 focused tests. Relative aim targets, full-owner payloads,
  original-client playback and automatic boss combat remain open.

- Resolve Reaper's body voice cue `06BD` through voice set `0001` for
  the authored encounter skin `1BEB`. The natural Normal Endless wave
  submits line `8A2B` with a 3.591-second duration on frame 4017. Route
  `06AC` to the player bodies and the live possessing controller with
  the `0CDC` receiver. The headless replay enters the controller path on
  frame 4021 and stops at `0CE2` node 7 (`9F3FE778`).
  Passed 203 focused tests. Original-client playback remains open.

- Forward `9F3FE778` through the native base action's output plug.
  Three original callback cases confirm that the action leaves its
  configuration unread. The natural Normal Endless wave passes
  `0CE2` node 7 and reaches `0CE0` node 66 on frame 4209.
  Bind that cue and the other four finishing cues to the active,
  equally weighted lines in mode voice set `013B`. The isolated
  `06D6` run submits line `A45E` and retires it after 6.729 seconds.
  The natural run submits its 5.220-second variant on frame 4209,
  retires the cue on frame 4536, and reaches frame 5000 with Reaper
  alive. Passed 218 focused tests. The headless players did not
  enter combat, and original-client playback remains open.

- Resolve the Reaper boss shotgun's damage parameter `1961` from the
  Arcade card difficulty and controller `1958`'s authored profile.
  Read-only 104319 extraction gives 1.75, 3.5, 5.25 and 7 damage per
  pellet in Normal, Hard, Expert and Legendary. Resolve ruleset defaults
  from the querying scene entity's bound hero, so Reaper's `0019` weapon
  initializes eight rounds. The isolated Normal replay holds the
  controller's logical button 20 with a defender at three metres.
  Two volleys reduce the defender from 200 to 154.5 health.
  A separate natural Normal Endless run with four offline defenders
  reaches frame 5500. Reaper stays at the spawn position and does not
  hit a defender during that window. Automatic pursuit and attack
  selection remain open. Passed 145 focused tests.

- Publish Reaper's target to the possessing controller after the
  authored `0C95` spawn-facing state releases. Choose the nearest
  visible living defender within the shotgun's 20-metre falloff
  boundary and apply body aim. This is a server targeting policy
  based on the authored weapon range. In the natural Normal Endless
  replay, a defender placed three metres away at frame 3510 is
  acquired on frame 4022, after the `06AC` handoff. The target clears
  on frame 4570 when that defender exits the combat roster. The run
  reaches frame 4650. Weapon override consumption and pursuit remain
  open.

- Hold Reaper's authored logical button 20 when a defender is
  acquired and the living-body `08B6` slot-zero record is the sole
  active override. The `0019` weapon owns ammo, cadence and reload.
  The natural Normal Endless replay acquires a defender placed
  about three metres away and deals 35 damage on frame 4022.
  Removing the defender releases the input on frame 4150.
  After reacquiring, Reaper empties the first magazine, resumes
  fire after reload and kills the defender on frame 4552.
  The input clears on frame 4553 and the replay reaches frame 4650.
  Native arbitration of other overrides and pursuit remain open.
  A separate collision probe walks off the elevated spawn, lands
  after 63 mover frames, and finds a 24-waypoint walking route from
  the landing point to a clear shot at the default defender spawn.
  Passed 127 focused tests and Ruff for the changed Python files.

- Let Reaper pursue defenders outside shotgun range after the spawn
  handoff. The known balcony spawn uses a collision-verified walking
  exit, and the body mover carries the fall and landing. On the road,
  a bounded floor search supplies walking waypoints to a visible
  shooting position. Blocked or stalled waypoints trigger a replan.
  Normal Endless with four defenders at their default spawn points
  crosses the earlier stall and lands its first pellet on frame
  4535, then continues firing after reload and reaches frame 5500.
  A separate replay with the current waypoint tolerance also
  pursues and damages a defender at their default spawn. The descent
  and route policy are a server reconstruction. Passed 153 focused
  tests and Ruff for the changed Python files.

- Prepare authored target tags for the 32 player body definitions in
  the Junkenstein bundle. Bind each selected player's tags, target
  filter bits and live mover velocity to the scene body. The `05AC`
  death graph now requires an enemy killer with the requested tag.
  The `01D8` follow-up uses the killer's current velocity. An isolated
  Reaper death runs from frame 800 through 1349 without a scene fault.
  The body is dead and its weapon input stays clear during that window.
  Normal Endless now passes both graphs after a lethal hit on frame
  4700 and stops at the `0CCD` query `B3E67A36`.
  Passed 166 focused tests and Ruff for the changed Python files.

- Resolve `0CCD`'s tagged-body presence queries from the scene
  combat roster. Apply the authored mask and exclude dead bodies,
  including dead defenders still bound to the scene. An isolated
  Reaper death with the authored `0CCD` graph passes the queries and
  reaches the defeat voice cue at node 11. Normal Endless also
  reaches that cue (`06D9`) on frame 4701 after the lethal hit.
  Defeat voice selection, corpse retirement and later waves remain
  open. Passed 167 focused tests and Ruff for the changed Python files.

- Play the authored `0CCD` Reaper defeat cues through the mode voice
  set. Filter the 106 enUS variants by killer hero and sample eligible
  variants using their resource weights. Use the selected clip length
  for the script callback. Native client playback and selection order
  remain unverified. Normal Endless submits `06D9` on frame 4701
  after an injected lethal hit on frame 4700.
- Run the `0CBC` cleanup actions for a defeated boss's primary
  possessor and body. Follow the authored controller-to-body links
  and coalesce the requests at the scene's frame boundary. In Normal
  Endless both entities remain present through frame 5199 and retire
  on frame 5200 while the match continues.
- Evaluate `1063`'s integer random selector from the seeded script
  stream and dispatch its indexed ActionSwitch case before the common
  output. The authored case layout supplies three Shock-Tire routes.
  The headless Normal Endless replay passes the former frame 6064
  fault and reaches frame 9000. Passed 236 focused tests, Ruff and
  the scoped Git diff check.
- In the extended Normal Endless replay, Shock-Tires spawn from three
  distinct start positions at frames 6125, 6771 and 7417. All three
  complete their death and retirement transitions. The next wave
  spawns Zomnics, a Zombardier and Roadhog. Roadhog reaches the authored
  `0CBC` combat modifier at node 141 on frame 9504, where strict
  execution stops. The modifier has channel `0317`, tag `3FCE` and
  value `-0.2`. Keep the channel and filter semantics open until the
  native damage path confirms them.
- Run Roadhog's `0CBC` damage filter with its authored lifetime.
  The native `D275A0` branch rejects hits with any of the second
  identifier array's tags. Carry those hit tags from ModifyHealth
  through hitscan and projectile damage. Interpret channel `0317`
  with mode zero as an additive outgoing scale. The focused test
  observes 16 damage for an ordinary 20-damage hit, 20 for a hit
  tagged `3FCE`, and 20 after the state ends. The native end-to-end
  damage calculation still needs comparison.
- Give the Junkenstein bosses the shared `0CE0` model control and
  voice context, with each authored skin's voice set. The Roadhog
  replay submits the opening, body and finishing cues on frames
  9598, 10017 and 10209. Junkrat submits its three cues on frames
  13035, 13454 and 13646. The headless model flags and submitted
  notices still need original-client presentation checks.
- Resolve Roadhog's primary and secondary damage in `01C6` from
  the four `1959` controller difficulty profiles. Resolve the
  Zombardier's initial `0CA1` damage lookup from controller
  `171D` profiles. The latter uses 30, 60, 60 and 90 in ascending
  difficulty. The Normal Endless replay passes the former 13437
  fault and reaches frame 15000. Roadhog and Junkrat are still at
  their spawn positions, with combat AI and later waves open.
  Passed 237 focused tests and the scoped Git diff check. The
  broader stored-journal test detected source edits during recording.
- Drive Roadhog's primary attack from the shared defender pursuit
  loop using the 8.749 metre distance authored at `0BC6` node 12.
  Submit `01C6` node 26 through the combat projectile path with its
  authored 25-pellet ring layout and exact Normal profile float.
  In a headless control with a defender 12.65 metres away, Roadhog
  closes about four metres, first deals damage on frame 758 and
  releases fire on the lethal-hit frame 1010. The control explicitly
  ends the authored facing state before handing over to pursuit.
  Secondary fire and abilities remain open. Passed 243 focused
  tests and the scoped Git diff check.
- Retain the boss's spawn handoff after `0CE0` sends `06AC`.
  Roadhog's receiver retires `0C95` before the next scene tick,
  so the combat loop also recognizes completion of the sending
  state. Keep the communication wheel's action handlers scoped
  to their authored contexts so they do not replace the shared
  voice dispatch and instance stop used by the encounter.
  Normal Endless now moves Roadhog from the authored spawn by
  frame 10032, lands the first projectile on frame 10458, and
  continues firing against replacement defenders through frame
  11800. Original-client combat presentation remains open.
- Select Roadhog's authored secondary fire in the 8.75 to 19.75
  metre band. Carry `01C6` node 29's secondary projectile and
  embedded volley through the combat path. The unblocked slug
  splits at its 0.15-second lifetime into 25 difficulty-scaled
  pellets. A body or wall hit ends the slug without a split in
  the server model. Normal Endless registers the first hit on
  frame 10256 and keeps attacking through frame 11800. The
  range-switch control passes both button transitions and lethal
  release. Passed 263 focused tests. Native projectile presentation
  and exact within-frame split timing remain open.
- A manually injected Roadhog hook input reaches the authored
  `01C8` node 100 raycast. The Junkenstein scene lacks the
  query service for that cast, so hook and pull remain open.
- Run the authored `01C8` node 100 start cast against the
  collision scene and live opponents. Use the server body's
  eye and aim pose and return the nearest body's capsule hit
  or the occluding wall's point and normal. Focused controls
  cover the body hit, wall hit and miss. The manual hook
  input advances a near-body case to contact state 97 and
  an open start to physics state 146 on frame 760. Native
  muzzle placement, flight tracking and pull remain open.
  Passed 270 focused tests and the scoped Git diff check.
- Run the Roadhog hook flight's `01C8` node 137 wall ray and
  node 17 opponent capture separately. The ray tracks the moving
  hook tip and ignores player capsules. Capture checks the authored
  radius and exclusion flags against live bodies with static line of
  sight. The launch physics state runs in a scene without dynamic
  map rigid bodies. Contact set `017D` uses the contact-effect
  callback, which the offline fixture supplies.
  The original map replay with manually injected hook input reaches
  the captured-target hardpoint query `STU_FC99C77E` on frame 772.
  The no-target replay reaches `STU_C1F83245` on frame 775. The
  near-body branch reaches cleanup state 243 on frame 1010 after
  lethal damage. Pull, clean miss and original-client presentation
  remain open. Passed 271 focused tests, including wall occlusion.
- Resolve Roadhog's `01C8` hook anchors with the 104319 bind-pose
  hardpoints and live entity position and facing. Target hardpoint
  `0014` uses bone `0053` on all four defender bodies. The normal
  and Halloween Roadhog models share the `012D` bind position on
  bone `0781`. The server uses the body branch of the return
  expression. Animated hardpoint transforms remain open.
- Skip client-only state references when exiting a server subgraph.
  The near-target replay passes the former Roadhog death fault at
  client-only node 243 and advances to frame 1049. The no-target
  wall-impact replay advances to frame 1004 with the return anchor.
- Apply the authored `01C8` node 19 hit to the captured opponent
  with loadout and tags. Difficulty selector `1C96` uses 6, 15,
  22.5 and 30 from profiles `000F`, `000E`, `0067` and `0010`.
  The offline normal replay applies 6 on frame 772. The host
  continues past hit telemetry node 189 and gives defender bodies
  the existing entity lookup service used by the victim's `01C9`.
  On frame 773 that graph reaches unsupported state 64
  (`STU_875C9635`). Forced movement and client presentation remain
  open. Passed 287 focused tests.
- Resolve `01C9` victim states 64 and 65 through the ordinary
  State lifecycle. The captured 104319 registry rebuild selects
  factory `1B726B0` and vtable `27AC800` for both. Give Junkenstein
  defender bodies a subgraph scope and a frame-clocked numeric
  modifier backend. The authored node 60 action records a one-frame
  `[0, 1]` clamp on property 32, as selected by `D35310` and
  `C32860`. The mover consumer for this record remains open.
  The normal offline hit replay applies 6 damage and reaches victim
  state 22 on frame 773. Its native begin and end callbacks add and
  remove a state key in component 43. The game-side use of that
  registration and forced movement remain open.
- Register the live `01C9` victim state, run the four authored
  static occlusion rays, and attach the victim graph's data-flow
  provider. Vector arithmetic and component reads preserve the
  single-vector PlayScript parameters used by the side rays and
  pull anchor. The scene models static collision. The authored
  secondary damage query selects bit `0x80`, which no damageable
  scene body carries.
- Use the existing collision mover for `01C9` MoveTo on defender
  command frames, with the authored speed, relative offset and
  destination entity. The original-map offline replay pulls Ana
  9.65 m at the normal 40 m/s setting and stops 3 m in front of
  Roadhog. Strafe input resumes when the graph releases control.
  Killing Roadhog during the pull releases the victim and the
  replay continues. Command-gap behavior, dynamic shields and
  original-client presentation remain open.
- Drive Roadhog's hook through controller `1959` button 35 while
  `0BC6` node 25 is active and the authored `01C8` ability is ready.
  The host prioritizes eligible visible defenders within the authored
  20 m range, releases the input edge after the cast starts, and
  restores gun selection during cooldown. The original-map Easy
  Endless replay (card `0043`) spawns Roadhog at frame 9502. He casts at 10250,
  hits for 6 at 10279, pulls Ana to 3 m, and resumes firing at 10338.
  When Hanzo replaces Ana, Roadhog uses secondary fire during cooldown
  and casts again at 10750, 8 seconds after the first cast. The second
  hook hits for 6 and pulls Hanzo to 3 m. Passed 266 focused tests,
  including input release and cooldown fallback.
- Run Dr. Junkenstein's primary grenade through controller `0CB5`
  node 20 and weapon `022B` nodes 20 and 31. Read launch speed and
  gravity from the live weapon graph, and use the same low-arc collision
  check for aiming and pursuit. Controller `16FB` profiles `003C`
  and `003E` supply 10/15 direct/splash on Easy and 20/30 on the
  other tiers. The isolated original-map Normal control fires from
  the authored spawn and lands four grenades at about 41 m before
  releasing fire when the defender dies. The Easy Endless wave uses
  the authored handoff at 13459, lands its first 10/15 hit at 13562
  and attacks replacement defenders through frame 15000. Resolve the
  wave's `0033` node 30 through its registered PC base State lifecycle.
  Grenade bounce/fuse, secondary behavior, and
  original-client presentation remain open. Passed 283 focused tests,
  including authored damage and the pursuit firing-position check.
- Route the Normal encounter's `0C8C` node 84 phase cue `06BE` to
  mounted `0CA5`, `0CA7`, `0CBC`, and `0CC7` receivers. Use the
  defender's entry pose for the authored `0CA5` node 70 aim lock and
  release it through the existing registered-state lifecycle. Allow
  only the `0CBC` phase-exit actions at 57 and 58 to retire a living
  wave pair through the deferred queue. The Normal Endless replay now
  clears three wave enemies at frame 6874 and reaches the gate model
  control `0CA7` node 36 at frame 6881. The gate model consumer and
  original-client phase presentation remain open. Passed 285 focused
  tests, including receiver routing, aim-lock cleanup, and retirement
  of the live wave pair.
- Bind the Normal Junkenstein gate's `0CA7` node 36 to the two
  model consumers recovered from 104319. The original-map offline
  wave sets the `6CA4B0` flag pair and the `CA8570` phase flag
  at frame 6881. The server models those flags; original-client
  rendering and any dynamic collision effects remain open.
- Run `0C8C` node 72 through its registered base Action and route
  the `0CBB` node 68 phase cue `0045` to its mounted receivers.
  In `180A`, resolve `STU_BEDA850F` as the presence of ruleset
  key `2548` and use `STU_CBE8BDAA`'s single-value insertion.
  Its native `1B6BCB0` path preserves a nested source array as
  one element. Normal Endless passes frame 7155 and next stops
  at `180A`'s `STU_A6B80C63` query on frame 7170.
- Execute `STU_A6B80C63` as the 104319 iterator fold at `1B77D80`.
  The native provider `1B76A60` exposes the accumulator, item, index,
  and count through the scoped parameters. Normal Endless passes the
  query at frame 7170 and reaches the distinct `180A` node 42
  (`STU_77E13026`) on the same frame. Passed 198 focused tests,
  including empty input and restoration of the enclosing scope.
- Trace `180A` node 42 in the Normal Endless wave. Its input contains
  graphs `027F`, `17DF`, `181E`, `0D94`, and `184C`, with the authored
  phase array folded to 56.5 seconds. The 104319 `77E13026` factory is
  `D4D0C0`. It collects non-null array rows at `D422B0`, reconciles
  repeated values by occurrence at `D50F70`, and allocates child
  contexts through `D42400`. The authored branch enters `180A` node
  41, which uses `CB4905E9` to play the current graph. Its update at
  `D4C080` resolves the graph and entity targets. `D50EA2` collects
  named start values through `1BA7C60`, and `D51200` retires child
  contexts whose targets were removed.
- Run the authored `180A` list and same-owner play states in the strict
  scene VM. Item scopes enter their authored branch without replaying root
  entries. Unchanged occurrences retain their child, nulls are skipped,
  and removed items or an ended phase release their descendants. The
  regression exercises the five resource starts, inherited parameters,
  duplicate items, list changes, and phase teardown. Normal Endless now
  reaches `181E` node 0 (`2F07848F`, cinematic time scale) at frame
  7170. Passed 126 focused tests. Native client
  replication and broader variants of the two script states remain open.
- Run the `181E` cinematic time-scale state with the shared boundary
  model. Native opcode 15 at `1B81CE9` uses `1B80C30` and `F65300`
  for non-entity member access. `F65300` requires outer tag 13, so the
  start-parameter array containing the difficulty map follows the
  authored false branch. The regression verifies activation and removal
  frames. Passed 108 focused tests. Normal Endless now reaches
  `0D94` node 3's `STU_1232F9A3` query at frame 7170. Original-client
  playback remains open.
- Resolve `0D94`'s `1232F9A3` and `AA7C7E9F` through their base
  ConfigVar evaluator. Native loader `1B936E0` installs vtable
  `26292E0` after the exact type misses. Sixteen native callback cases
  retain the destination on failure. The authored SetVar defaults and
  expression null stay distinct. Passed 95 focused tests. Normal
  Endless now reaches `0D94` node 8 (`3218BAEB`) at frame 7170.
- Run the four `0D94` helper actions through their native
  `DD856C32` base action. The authored startup reaches positions
  8, 7, 6, and 1 at offsets 0, 1, 2, and 4 frames. Normal Endless
  passes frame 7170 and reaches `180A` node 46 (`4BD2E886`) at frame
  7351. That state has its own native factory `ADE320` and runtime
  vtable `2653AC8`. Passed 109 focused tests.
- Advance the `180A` node 46 transition with the native
  `AD73D0/AD76D0` open, hold, and release sequence. Full progress
  dispatches the authored output once, and completion queues the
  native abort operation. The isolated scene regression passes
  normal release and early timer release. Normal Endless now
  enters the state and reaches its `07F1` message action at
  `180A` node 47 on frame 7351. The receiver and client transition
  presentation remain open.
- Queue the `180A` node 47 `07F1` action on the reliable mode
  stream for current spawned clients. The prepared graph bundle's
  receivers are client-only. The action waits for the previous mode
  acknowledgement and can use an otherwise empty delta. The server
  fixture checks the encoded action and single submission. Normal
  Endless reaches the transition's `STU_DAAE1875` query at frame
  7370. Original-client playback remains open.
- Restore the tracking branch indentation in `BodyWorld` so the
  shared working tree can import its game test suites.
- Use the `91A7C0` missing-local-presentation result in the server
  Junkenstein mode scene. The native fallback writes a successful
  tag-10 entity zero in six starting-output cases. The `180A`
  condition preserves this distinction and node 22 uses its
  `DD856C32` base action. Passed 112 focused tests. Normal Endless
  now starts `1F93` and reaches its node 1 routed-message action at
  frame 7370.
- Route the `1F93` helper's `0F58` message to the mounted `0CBB`
  receiver. Its authored abort plug releases node 89 and the sender
  stops itself. Run the `181D` helper's `7947FBE4` base action and
  route `0669` to its mounted receivers once per component. Normal
  Endless reaches `181D` node 1 (`523EE38D`) at frame 7370. The
  tagged target lifecycle for this placement remains open.
- Run `181D` node 1 through its `DD856C32` base action when the
  authored tag `0044` is absent. The prepared map and script sources
  contain no creation or assignment for that tag. The regression
  confirms the helper stops and leaves an existing tagged target
  unsupported. Normal Endless now reaches `0C90`'s `E72F6348` on the
  player controller at frame 7370. Passed 135 focused tests.
- Resolve Symmetra's `157C` nodes 202 and 203 through the authored
  direction, length, and 0.2 m fallback radius. The scoped scene
  casts model defender capsules and static wall occlusion. A
  manual-fire offline probe passes ray initialization and reaches
  the separate `STU_BA4C2296` contact state at node 143. Beam
  damage and autonomous firing remain open. Passed 211 focused tests.
- Resolve the two `157C` damage parameters through controller `1DD3`'s
  original difficulty profiles `005C`, `005A`, `0065` and `005B`.
  Primary values are 3.2, 8, 12 and 16. Secondary values are 16, 40,
  60 and 80 before the authored charge multiplier. The regression runs
  the primary assignment, evaluates the secondary expression, and verifies
  that removing possession leaves the lookup output unchanged. Passed 114
  focused tests. Damage application, autonomous firing and client acceptance
  remain open.
- Route the authored `157C` beam health state into match combat. Its mode-1
  amount accrues over the state clock, using the live selected enemy and
  authored damage tags. An isolated state replay verifies player health loss
  and that empty targets, allies and dead casters cause no damage. Passed 115
  focused tests. The sibling `026E.053` aura, autonomous firing and
  original-client acceptance remain open.
- Resolve `157C` node 200's `026E.053` aura as an inert player criterion for
  the authored Symmetra NPC with no stats record. The original `0BD9` callbacks
  count active auras by caster. Its only outgoing message reaches `01A3`'s
  criterion gate, which requires entity variable 7059. The headless beam
  test now starts both sibling states and verifies the guard rejects a body
  with its criterion enabled. Passed 115 focused tests. Autonomous fire
  and original-client acceptance remain open.

- Run the Shock-Tire wave state through the original missing-context
  guard for `0CBC` node 52 and the plain State continuation at node 60.
  Native `8EF100` and `979210` replays skip scheduling for null and
  wrong-type contexts and schedule once for the accepted context.
  The offline fixture supplies the existing killer-team query from
  bound body filter bits. The original death receiver sends `06A4`
  for a player kill and skips it for self-damage or another enemy.
  In both Normal modes the first naturally spawned tire reaches the
  gate at 122,080 ms, deals 60 damage once, and retires with its
  controller 127 ms after self-damage. Native present-context behavior
  and live match services remain open.
- Route the Junkenstein wave cues to the bound mode's live `0CBD`
  receiver. This covers both `06CD` senders and the other three wave
  cue messages, plus the root's `06CC` setup message. An explicit host
  route still takes precedence. Both Normal offline runs pass the
  second `06CD` cue and reach 151,999 ms without a strict fault,
  with 35 enemies spawned and 660 gate damage. Passed 213 focused
  tests and Ruff.

- Feed the 104319 Arcade cards' difficulty identifiers into the
  encounter's original switch. All 14 cards use their authored
  identifiers, including Expert for the six challenges. Seed each
  challenge's mode-level rule values before the scene's first frame.
  A match-host test covers the full card set. The extracted Revenge
  and Endless roots also select each of their four difficulty tiers.
  The Three They Were team-level modifier still needs a host binding.
- Preserve the existing Shock-Tire health pool when the authored
  Normal wave modifier is zero. The strict state requires an explicit
  Normal tier and an existing pool. In both offline modes, the first
  naturally spawned tire now passes node 43 and reaches `0CBC` node 52
  at 107,040 ms. Node 52 and the harder tiers' health modifiers still
  need implementation. Passed 170 focused tests and Ruff.

- Give the strict scene host an explicit service for effect-entity
  actions (`STU_E0687628`, native callback `97EA70`). The offline
  encounter fixture handles only its audited audio resources. The
  wave cue `1B29.00D` contains sound `3B44.02C`. Both modes now
  spawn their first Shock-Tire through the authored wave at about
  107 seconds. Its wave-specific health-pool state (`0CBC` node 43)
  reads zero with the fixture's unset difficulty slot, while the
  body already has its 100 HP base pool. The Arcade difficulty binding,
  wave health modifier, live audio and client acceptance remain open.
  Passed 168 focused tests and Ruff on the changed script and test files.

### 2026-11-09

#### Junkenstein and Hero Gallery

- Run `STU_D38D0035` through the PC base action's output flow
  (`DD856C32`, `1B6EBA0`). Both Junkenstein root probes now pass
  `0C8C` node 137 in strict mode and reach `0CBD` node 27, where the
  mode entity filter needs a host binding. Removed the node 137 override
  from the offline probe. All 69 focused script tests passed.
- Feed the Junkenstein scene's session iterator from the current match
  controller roster when a scene host is installed. Preserve slot order,
  omit departed players, and keep a host's explicit roster if supplied.
  The scene iterator still requires an entity binding for each result.
  The native classification bits and default match scene setup remain
  open. All 79 match-scene and strict script tests passed.
- Resolve the authored team-one participant query from the current
  Junkenstein match when the scene host has no explicit participant
  provider. Reuse the controller's replicated team and filter bits.
  Other participant queries, including tagged placements, still require
  their own provider. The mode entity definition `16B2` declares
  components 47, 78, 89 and 114. Their static dependency closure contains
  neither component 25 nor 97, so runtime classification remains open.
  All 79 match-scene and strict script tests passed.

- Enable Halloween when generating a local profile without an existing
  template. The current normal runtime resolves all 14 offered
  Junkenstein cards into matches and produces decodable entry and
  hero-select frames. Existing saved event selections still load as-is.

- Include all 23 named 104319 NPC assets marked non-playable in the
  lobby Hero Catalog when their client metadata is installed. Their
  catalog entries have empty cosmetic lists
  and are separate from career loadouts. Wire round-trip, ownership,
  Arcade, PvE entrance/controller and lobby smoke checks passed.
  Original-client Hero Gallery visibility and preview still need acceptance.
- Extracted build 104319 base pools and body bindings for Zomnic,
  Shock-Tire and Zombardier using the existing external NPC extractor.
- Resolve the authored unfiltered gate query `STU_160F2578` from the
  unique bound map entity's definition tag. Standalone probes of the
  104319 `0C8C` state resolve gate entity `80000032` in both Revenge
  and Endless with flat placeable 50 explicitly bound. Ordinary startup
  now reports unsupported action `STU_D38D0035` at node 137, frame 0.
  Normal Revenge and Endless map resolution now adds the gate to the
  server creates when the 104319 catalog lists it as a mirrored placement.
  Both resolved maps bind `80000032` to definition `16F6` using the
  extracted map-world input. Eight entrance tests passed. Original-client
  acceptance of the additional create is pending. With an explicitly
  supplied message context, the isolated `0CC8` graph registers its two
  persistent receivers in both modes and runs for 180 frames. The root
  `0C8C` still stops at `STU_D38D0035`. Map-backed scene hosts now accept
  explicit entity and hero allocators through their factory.
- Implement the active-only input of `STU_7B9E8909` from the 104319
  hook at `1B97E10`. Isolated Revenge probes manually start authored
  `0C8C` senders 11 and 18. `0CC8` receivers 72 and 64 select those
  senders and activate their authored child states 70 and 65. The
  root startup remains strict. All 35 strict and receiver tests passed.
- In isolation, `0A98` writes the hero parameter to `0CC8` variable
  940. The route stops when state 70 is inactive or the authored guard
  is true. Otherwise hero `0005` selects effect action 5 (`STU_E0687628`).
  Both authored `0C90` senders are client-only. Temporarily bypassing
  `STU_D38D0035` in a diagnostic probe exposes `0C8C` node 240
  (`STU_353AF1A9`) in both modes. This state has a dedicated PC factory.
  Normal startup still stops at node 137.
- Resolve the `STUConfigVoiceDefinition` resource used by `0C8C`
  node 240. The 104319 config evaluator is `1B85C30`. The node targets
  component bit 14, initializes its handle to `-1`, and releases a valid
  handle through `A6E960`. This change models the resource input only.
  All 50 literal, voice stimulus, and startup tests passed.
- Confirm that match definition `16B2` includes `STUVoiceSetComponent`
  with authored default `001D.05F`. The node's `D529E0` path uses
  `BE6830` to install the resolved voice definition into the component,
  set its override flag and give it a separate resource handle.
  `D433A0` uses `BE67A0` to clear the flag and release that handle.
- Model the owner-targeted `STU_353AF1A9` override in the scene host.
  Isolated Revenge and Endless probes execute authored node 240, select
  `013B.05F`, and restore `001D.05F` on exit. A regression test covers
  component retirement. Other targets, concurrent overrides and live
  voice resource playback remain outside this path. Root node 137
  remains strict. All 52 focused tests passed.
- Run both roots with the map, message and voice bindings together.
  With only action 137 bypassed in the diagnostic harness, both modes
  execute node 240 and reach `STU_BF916E6E` at node 272 in frame 0.
  Node 272 supplies global data-flow value `05F2 = true`. The native
  state registers the resource and authored row index (`9FF580`),
  refreshes through `A075B0`, and removes the resource on cleanup
  (`9FF730`). Normal startup still stops at node 137.
- Model the literal `05F2` provider and its cleanup in the scene host.
  The isolated authored state registers `true` and removes the entry
  on exit in both modes. The combined diagnostic with only node 137
  bypassed now reaches node 69 (`STU_1B93D61B`) in frame 0 in both modes.
  Dynamic and multi-row global data flow and its client consumers remain
  open. All 50 scene-host, data-flow and strict-script tests passed.
- Model `STU_1B93D61B` registration and its verified link codec.
  Authored node 69 links and unlinks in order in isolated probes of
  both modes. The rendering consumer remains open. All 20 relevant
  registered-state and strict-script tests passed.
- Run both original mission roots with the forward scope phase and
  actual map placements. The strict run still stops at node 137. The
  diagnostic run bypassing only that action now passes scope registration
  at node 348 and stops at node 231 in both modes. Node 231 uses the
  same class as the gate query, but specifies a filter and no target
  tag. The existing static gate lookup does not model this query.
- Identify the candidates for the node 231 filter. Selector `0x40000`
  reaches `D47730`, whose iterator setup at `6AC390` selects component
  `0x4A` through `BCB900`. This is the match participant component that
  the server adds to player entities. `D47B90`-`D47C35` extracts entity
  IDs and applies a further filter before appending each result. The
  server's team-zero bit matches the authored `0x800000` mask, while
  the remaining predicate and exclusion checks need verification.
- Resolve that predicate through script VM vtable `262C010` slot
  `+150` (`D0DA20`) to `BCAAE0`. For node 231's masks the native
  predicate requires an intersection with `0x40000`, all bits in
  `0x800000`, and no intersection with `0x10`. The enumerator also
  skips participant entries with bit 2 set at `+B4` before applying
  those masks. The live participant binding remains to be connected.
- Implement the authored participant filter for an explicitly supplied
  scene roster. Tests preserve candidate order and exclude other teams,
  rejected filter/participant flags and unbound entities. With an empty
  roster in the map-only diagnostic, both roots pass node 231 and reach
  world query `STU_58AA0A3B` in frame 0. The diagnostic still bypasses
  node 137. All 54 scene and scene-host tests passed.
- Implement `STU_58AA0A3B` as the native `1B778E0` value-presence
  check. Null and failed evaluations return false, while typed false
  and zero remain present. Both diagnostic roots now reach team query
  `STU_D289FA32` at node 6 after bypassing node 137. All 58 literal,
  expression and scene tests passed.
- Resolve `STU_D289FA32` team capacity from the selected Junkenstein
  match ruleset when a scene host is present. With four configured
  slots, both diagnostics pass root node 6 and enter `0C8F`, stopping
  at node 7 (`STU_5E805B5A`). These runs still bypass node 137.
  All 54 scene and scene-host tests passed.
- Model the initialization and inactive input of `STU_5E805B5A`.
  The native begin hook `D43000` resets the history count. An active
  input uses `D4F130` and remains strict. Both diagnostics bypassing
  root node 137 now start `0C8F` and reach its dynamic target query
  at node 2. All 43 scene and strict-script tests passed.
- Inspect both live `0C8F` node 2 inputs at frame 0. Its tag expression
  indexes element 1 of mode-entity variable 8364 and evaluates to null;
  its additional dynamic input 11016 is also null. This follows the
  native list-building route `D4E9A0` then `DB3850`, so the null input
  cannot be treated as a failed unique gate lookup. The map contains
  six placed spawn targets carrying `0310`, the tag root action 12
  later writes at index 0. Empty-list selection still needs verification.
- Model the `0C8F` target-tag list query for bound map placements. Native
  `DB3850` enumerates component `0x4C`, and `DB5310` passes the tag
  predicate when all three lists are empty. The scene uses bound map
  order and supports an optional primary tag with no required or
  excluded tags. Both root diagnostics now reach `STU_A753DC79` in
  `0CBB` after bypassing node 137. All 54 scene tests passed.
- Resolve `STU_A753DC79` from explicitly supplied typed engine settings.
  Native `CF4A60` dispatches the full uint32 key to a typed getter.
  The isolated probe uses three values read from the local 104319
  capture and reaches `0CBB` node 2 (`STU_CD46AF93`, synchronized
  ForCode) in both modes when node 137 is bypassed. The normal match
  does not yet supply these settings. All 54 scene tests passed.
- Honor the ForCode transport role check at `D44E0E`. The captured
  PC VM returns zero, so an explicitly configured local host can run
  authored sync-flagged bindings without transport. Unknown or enabled
  transport remains strict. Both diagnostics now reach `0CBB` node 21
  (`STU_57692020`) after bypassing root node 137. All 35 ForCode and
  scene-host tests passed.
- Route `STU_57692020` through explicit host recipients. With an empty
  route for `0669` and root node 137 bypassed, both mode probes reach
  `0CBB` state 87 (`STU_7F488C3E`). Live recipient selection remains open.
- Register `STU_7F488C3E` as a base State using the 104319 factory winner
  and empty native payload. Both offline mode probes with node 137
  bypassed advance to the `STU_17330930` expression in `0CBB`. Normal
  startup still stops at node 137. All 64 strict VM and scene tests passed.
- Implement `STU_17330930` using the 104319 evaluator at `1B76C90`.
  It converts and reduces the authored candidates to a float minimum, using
  the default when the iterator is empty or a candidate cannot be converted.
  Both offline probes advance into `0CC7` and stop at `STU_0C37A184` with
  root node 137 bypassed. Normal startup still stops at node 137.
- Read `STU_0C37A184` score thresholds from the mode's `013B.054` row,
  preserving array order and replacing targets beyond the selected difficulty's
  limit with `-1`. Both offline probes use the extracted 104319 table and reach
  `0CBD` state 27 (`STU_0A6BE10E`) with root node 137 bypassed.
- Add the `STU_0A6BE10E` array filter path with host entity predicates and
  deferred assignment. Recognize the authored team-one filter at `0CBD`
  state 17. Both offline probes now reach the `STU_BD2D717B` input to
  state 27. Native participant enumeration and the live predicate remain open.
- Add selector-zero `STU_BD2D717B` collection from the host's ordered
  session entity roster. The isolated probes supply an empty player roster
  and now reach state 27's `0x80000` entity predicate. Normal startup and
  live roster and predicate bindings remain open.
- Implement the bit-only array predicate with explicit native component
  inputs, and honor the required `0326.06C` tag on `0CBD` state 18.
  Both offline modes reach `03F2` action 35 (`STU_3D419B63`) under either
  mode-entity classification fixture. The live classification is unverified.
- Add `STU_3D419B63` voice category dispatch with ordered entity targets,
  preserving a null category and the native absent-service exit. With the
  voice service explicitly absent in the offline fixtures, both modes reach
  the `STU_7042F028` expression in `180A`. Live voice dispatch remains open.
- Implement the authored identifier map (`STU_7042F028`) and nested array
  values (`STU_45B0D2B2`) used by `180A`. Both offline modes now reach
  `1B4A` state 0 (`STU_25CBEFB0`) with the existing startup fixtures.
- Reuse the linked-state lifecycle for `STU_25CBEFB0` and base State for
  `STU_0FAD550D`, matching the 104319 factory winners. Both empty-roster
  modes run 3,750 offline frames under both mode-entity classification
  fixtures. No new live entities appear. Strict startup still stops at 137.
- Exercise the authored `0C90` ready senders against the mission's actual
  `068E` receiver in the offline startup probe. With four selected hero
  assets and node 137 bypassed, both modes advance to phase 1 and reach
  `0CBE` action 2 (`STU_22926252`) at 22,016 ms. With three senders the
  four-slot mission remains in its initial phase through 1,500 frames.
- Handle the default `STU_22926252` self-stop event and queue completion of
  the matching parent SubScript. Both four-sender offline modes finish
  `0CBE`, advance to phase 2 and reach `0C8C` action 125's routed message.
  Targeted stop variants, live routing and normal startup remain open.
- Route phase 2 message `06DE` to the four authored `0CA5` body receivers
  in the offline fixture. Register `STU_F7216D4F` through the 104319 PC
  base-State factory. Both modes queue all four receiver entries and start
  the `0CB3` spawn graph. The root then requires gate entity `80000032`
  variable 8571 before the probe observes any enemy spawn.
- Start the placed gate from the extracted `0CA7` graph, the `16F6`
  definition and its instance overrides. Both modes reach gate action 3
  (`STU_0F647E55`) at frame 0 in the four-player offline probe.
- Forward the authored team assignment to an explicit host setter. The
  offline gate setter records team 2, allowing the original gate graph to
  initialize and both probes to reach `0CB3` action 188 in phase 2.
- Mount the team setter for the live `16F6` gate and expose its authored
  team through the scene filter. Both real-map Match replays now pass
  `0CA7` node 3 with no injected team service, then reach its persistent
  message receiver at node 46. Supplying the existing message host in the
  replay advances both modes to the `0C8C` mode voice-set initialization.
  Passed 116 focused tests. Default Arcade mounting remains open.
- Bind the shared persistent-message manager, authored initial voice set,
  typed 104319 settings and score thresholds when assembling a Junkenstein
  match. Route both authored `0669` senders to their mounted receivers.
  Real-map Revenge and Endless replays without injected services now reach
  the `0CBD` mode-entity filter at node 27. Its live classification and the
  default Arcade mount remain open. Passed 116 focused tests and Ruff.
- Bind the mounted `16B2` mode owner as the encounter narrator for `0CBD`,
  and use the explicit absent-manager path for voice categories. Real-map
  one-player replays reach mode readiness, accept a hero pick and run through
  frame 6199 in both modes. The four-player Endless replay reaches `0CBD`
  node 21 at frame 1987, where the conversation stimulus needs a host.
  Read-only 104319 extraction confirms the five conversation stimuli have
  no direct lines in the base or encounter mode voice set. Native filter-bit
  parity and client acceptance remain open. Passed 116 focused tests and Ruff.
- Extract the five `0CBD` conversation stimuli from 104319. The local
  metadata resolves all 291 lines across 135 authored conversations to
  their hero voice sets and enUS sample durations. One conversation offers
  several lines at the same step, and five lines carry a separate hero
  criterion. The four-player replay roster has eligible sequences for all
  five stimuli. Selection and playback are not yet mounted in the match.
- Bind the five authored `0CBD` conversation cues when a Junkenstein scene
  loads the local 104319 enUS metadata. Select sequences from the living
  defender roster and use the voice scheduler to dispatch lines in order
  at their measured durations. The five variants with a separate native
  hero criterion are skipped pending criterion recovery. All four server
  replay connections receive the opening line by frame 1990 and its reply
  by frame 2200. Bind the three `0CA7` gate cues to the encounter narrator
  using the authored `013B.05F` lines, including the Shock-Tire variant for
  the initial gate attack. The replay also receives the initial gate line.
- Use the existing observer death snapshot for `0C89` node 49 contact
  presentation. A four-player Endless server replay without an injected
  contact service queues the active state and its target array for the
  first three exploding enemies by frame 2200. Declare the headless scene's
  tips, UX, and local combat consumers absent. The replay reaches frame
  4200 with the mode still ready and delivers the first boss announcement
  and a later gate cue to all four connections. Passed 157 focused tests
  and Ruff.
  Original-client playback and effect presentation remain open.
- Mount the authored Junkenstein host for both Arcade modes when the
  external runtime contains the encounter inputs in `data/junkenstein`.
  The local `game_graphs_174.json.gz` includes 27 additional graphs and
  preserves the existing 619 graphs.
  Accept forward skips from the live network clock without stepping
  synthetic frames. Offline hosts retain their contiguous-frame check.
  Stop ticking the match after its last player leaves and the host closes.
  Thirteen Arcade cards complete localhost UDP loading, mode
  acknowledgement, and hero selection. Mystery Swap stops in `0C8C`
  node 303 on the unsupported `STU_6EA8533F` query. A real matchmaker queue
  issues four `20600` handoffs for Endless Normal, and all four protocol
  test clients enter play through frame 3582 with nine concurrent enemies
  observed. Passed 146 focused tests and Ruff. Original-client acceptance
  for the new authored host remains open.
- Restore Mystery Swap's opening roster query, weighted candidate count,
  random removal by index, and the challenge narrator's authored enUS
  cues. Route the opening conversation message after the challenge line.
  Mystery Swap completes localhost UDP loading and hero selection. A
  four-player lobby and UDP replay reaches frame 3723 with nine concurrent
  enemies observed and two controllers selected on a swap pass. The
  controller's `0CA2` swap receiver and actual hero replacement remain open.
  Passed 142 focused tests and Ruff on the changed runtime files.
- Queue `0CB3`'s authored `1B29.00D` wave sound as a remote mode action.
  The 104319 resource contains the `3B44.02C` sound chunk. Bind the
  autonomous Shock-Tire's participant lookup to its known absence of a
  player owner so `0234` keeps its original guarded behavior. Both
  four-player idle-defender replays reach frame 12000, with all three
  common enemy types and Reaper observed. Mount the two unconditional
  Endless objective narration cues and queue `0C8C`'s original outcome
  messages for the client mode VM. The new tests verify defeat narration
  eligibility for defeated defenders and outcome callout encoding after
  an ACK. At frame 7600 of the Endless replay, the defeat stimulus has
  submitted and the outcome action is pending for all four transports.
  These transports did not ACK a mode frame in this replay. Passed 160
  focused tests and Ruff. Native outcome presentation and full mission
  acceptance remain open.
- Route `0CB3` wave announcements to the authored `0CA2` controller
  receivers in the offline fixture. Both modes queue all four receivers
  and resolve the spawn location through the single required tag in
  `STU_B3E67A36`. The probe now reaches `0CBA` state 15 (`STU_BA2FCDEB`).
- Resolve the `0CBA` state 15 direction expression from the placed
  marker's forward basis. The 104319 state evaluates the authored search
  inputs at `C82B40` and submits them to an asynchronous service through
  `BC5CC0`. Timer operation 2 publishes the buffered positions and
  follows the finish plug. Candidate generation and result delivery
  remain open. All 69 scene, scene-host and strict tests passed.
- Add the `0CBA` spawn search request and deferred result handling.
  Both four-player fixtures submit the authored 8-unit search with a
  full arc and candidate bounds 10 through 300. The fixture records
  the request without providing positions. Player body graph `0CA5`
  then stops at node 69 (`STU_0FC6DAEA`). The actual search provider,
  candidate subgraph execution and live NPC waves remain open.
  All 80 focused tests passed.
- Apply the inherited PC action flow to the `0CA5` Play of the Game
  metadata action. Both four-player offline roots now run 1,500 frames
  and remain in phase 2 with one pending spawn search and zero new
  entities. Apply the inherited State lifecycle to six more classes in
  enemy controller graph `0C87`. With fixed possession and body pools,
  the extracted controllers now reach the component 86 states at node
  30 for Zomnic and Shock-Tire and node 29 for Zombardier. The probe has
  an `--enemy-controllers` option for reproducing those boundaries.
  All 80 focused tests passed.
- Register the two authored default-priority AI control records on
  explicitly bound component 86 bodies. Preserve insertion order
  among equal priorities and remove each record with its state or
  binding. The isolated controllers now reach `0CF3` node 3 for
  Zomnic, `0CB7` node 1 for Shock-Tire, and `0C87` node 15 for
  Zombardier. AI movement consumers, nondefault priority resources
  and live encounter integration remain open. All 81 focused tests
  and Ruff passed.
- Preserve the caller's output for the `B40ACFBA` config. The 104319
  base factory at `1B7F3E0` selects the no-output evaluator at
  `123CC10`. All three controller fixtures now reach the authored
  `0682` send to the possessed body at 4,000 ms. The combined
  `--enemy-bodies` fixture starts the actual body definitions and stops
  at the `0C89` health-pool state on frame 0. Live body initialization
  and message delivery remain open. All 147 focused tests and Ruff passed.
- Bind the authored `0C89` base health state to the body's existing
  combat pool capacity before running its inherited PC lifecycle.
  A mismatched capacity fails strict startup. The check preserves any
  damage already applied to the pool. With combat Vitals and explicit
  message contexts, all three combined body/controller fixtures pass
  `0C89` startup. Zomnic and Zombardier then reach the modifier state in
  `0CB8`, and Shock-Tire reaches `0C93` node 26. These are offline
  fixtures. All 154 focused tests and Ruff passed.
- Apply the Shock-Tire `97B1B3EC` state to its owner's component 86
  settings. Clamp the authored value at 0.1 and restore the native
  defaults of 5 and false on exit. Resolve `0234`'s tag branch through
  the PC base State and bind the existing component 31 backend for
  the fixture bodies whose definitions declare a character mover.
  The combined fixtures reach the Shock-Tire velocity query and the
  Zomnic/Zombardier body filter. Live consumers and encounter delivery
  remain open. All 155 focused tests and Ruff passed.
- Read the default `309B0570` velocity from the bound mover and reuse
  the three-mask entity predicate for `AC829876`. The combined fixture
  supplies the server's existing team-two bot filter bits. Model the
  successful false written by `4A101787` at `CEF730`. Shock-Tire
  now reaches `0340A42A`, and Zomnic/Zombardier reach `A77AC2AC`.
  These are frame-zero offline boundaries. All 157 focused tests and
  Ruff passed.
- Resolve `A77AC2AC` from the declared mode's Tutorial identity.
  Add the `0340A42A` host lookup for a participant associated with
  an entity, preserving the caller's output and subscribing to the
  environment on a miss. With the isolated fixture's empty participant
  roster, all three bodies now reach the dedicated presentation
  state `DC80F7E6` in `0C18`. Live participant resolution and the
  presentation state remain open. All 159 focused tests and Ruff passed.
- Run the outline state through its native absent-context exit for the
  explicitly headless fixture. Reuse the identical PC ForCode hooks
  for `6A926B21`. The combined fixtures now deliver the controller's
  `0682` message into `0C89`, resolve the authored gate tag against the
  real map placements, and stop at the next position query. Shock-Tire
  reaches it at 4,016 ms and the other two at 4,766 ms. Preserve the
  legacy body snapshot types for the strict-only scene states.
  All 196 focused tests and Ruff passed. Live waves remain open.
- Read current body coordinates through the scene binding, keeping
  placed map coordinates static. The combined enemy fixture starts
  its mover at the authored spawn search marker's center. All three
  bodies measure 39.54 units to the bound gate through `0C89` and reach
  the authored self-targeted ModifyHealth state at node 46. The center
  is a fixture origin. Walkable candidate selection and the live
  health service remain open. All 197 focused tests and Ruff passed.
- In the four-player offline probe, sample wave spawn positions on
  Eichenwalde collision using the Zomnic movement profile. Both modes
  return 172 positions to `0CBA` at 22,032 ms. Run the base lifecycle
  for the three spawn-search branches so the graph can clean up and
  advance to node 56, the enemy participant query. Live spawn candidate
  delivery and the participant query remain open. Passed 211 focused
  tests with the external 104319 runtime. Original-client acceptance is
  pending.
- Execute the `0CBA` team-two participant query and select a wave spawn
  position from its candidate array. Follow the 104319 `D4F130` slot
  history rules for expiry, oldest-slot eviction and wrapped search.
  Both offline modes select a position and reach the authored hero
  creation action at node 7. That action supplies additional configs
  `m_D7F85181` and `m_246C47AF`, which the creation service still needs
  to handle. No wave enemy is created by this probe yet. Passed 212
  focused tests and Ruff on the changed script and test modules.
- Forward optional AI controller and skin-theme resources from hero
  creation, preserving the existing allocator call when overrides are
  absent. In both offline modes the first wave now creates two Zomnics
  at different sampled positions, starts their original body and `16C0`
  controller graphs and delivers `0C95`. The fixture uses target tags
  and default controller links from the body definitions. The second
  body reaches the `0C89` health pool check at 22,128 ms. Live allocation,
  health pool setup, movement and attacks remain open.
- Preserve the component clock when its first update starts partway
  through the current frame. A Zomnic created at 22,132 ms now applies
  its queued 200 HP schema value before the first `0C89` entry runs.
  Both four-player offline modes spawn five Zomnics and reach `0C89`
  node 46, the self-targeted ModifyHealth state, at 27,198 ms. In the
  Revenge trace, the controller sends `0682` from `0C87` node 20 at
  26,432 ms. The combat service and live match path remain open.
  Passed 140 focused tests. The broader script suite passed 878 of
  880 tests. Both crash-replay failures reproduced with the old clock.
- Route the self-targeted `0C89` node 46 damage into the owning body's
  bound health service once on state entry. Both four-player offline
  modes apply the authored 1,000 damage at 27,198 ms. The fifth Zomnic
  reaches zero health, leaves the living roster and then reaches the
  `23A00A53` contact state at node 49. Area damage, contact handling,
  despawn and live combat integration remain open. Passed 170 focused
  tests and Ruff on the changed server and test modules.
- Forward `0C89` node 49's contact-effect request with its authored
  resource and current target array. Model the elapsed-state condition
  at `1B75730`, including its recheck timer. Both offline modes record
  contact set `0015.049` at 27,198 ms and take the empty-victim damage
  path with the gate outside the blast radius. The offline owner records
  the request without resolving or rendering the material effect. Route
  `06CC` to the encounter owner, where `0CBD` reaches its voice stimulus
  at 30,016 ms. Nonempty splash damage, physical contact effects and live
  combat remain open. Passed 179 focused tests and Ruff.
- Apply `0C89` node 38's authored damage to the indexed player body
  through the encounter owner, then finish the state to advance the
  victim loop. Both four-player probes with controlled positions apply
  50 damage at 1 m and approximately 30 damage at 2.25 m. Targets at
  3.9 m and 6 m receive no damage in this branch. The fixture supplies
  target positions and health pools. Gate damage, knockback, live target
  selection and replication remain open. Passed 180 focused tests and
  Ruff on the changed server and test modules.
- Verify the gate's own `06B2` damage route from `0C89` to `0CA7`.
  In both four-player offline modes, placing the fifth Zomnic 1 m
  from the gate adds 20 damage and leaves 98% of the meter. At 4 m the
  meter stays at 100%. Support the null-handle form of the gate's
  animation-stop action and declare the absent headless audio service.
  Both distances advance to the Zomnic's delayed `523EE38D` action at
  30,198 ms. Movement to the gate, live presentation and retirement
  remain open. Passed 181 focused tests and Ruff.
- Queue `0C89` node 43's corpse retirement until the owning scene frame
  finishes, then retire the dead body and its still-associated AI
  controller. Use the base State for the fieldless `0CBB` branch and
  accept its later waves' authored 70 m spawn search. Both offline modes
  spawn 16 Zomnics and two Zombardiers, retire 14 body/controller pairs,
  and reach the controller's `A37A910D` linked-target query at 53,024 ms.
  The probe places one Zomnic near the gate. Live movement, linked target
  production, combat and entity replication remain open. Passed 182
  focused tests and Ruff on the changed script modules and host test.
- Bind host-selected AI targets by controller and slot. Wake the
  `A37A910D` dependency when a slot changes, and clear links when the
  bound entity retires so a reused ID cannot inherit the old target.
  Both four-player offline modes advance to 62,399 ms with empty slots
  and with slot 0 of a Zombardier linked to a test player about 8 m away.
  The fixture selects and places this target. Live target selection,
  aiming, attacks and replication remain open. Passed 205 focused tests
  and Ruff on the changed script module and entity-query tests.
- Drive the first Zomnic group from sampled spawn points toward the
  gate with bounded collision routing and the body mover. The offline
  host supplies route viability to `0C87` and schedules its authored
  `0682` action on arrival. Both four-player modes complete five
  approaches, deal 100 gate damage and leave the meter at 90% by
  38,399 ms. The route is a server reconstruction using static geometry.
  Live host wiring, moving obstacles and the other enemy behaviors remain
  open. Passed 157 focused tests, including routing around a wall.
- Retire Shock-Tire bodies and linked AI controllers through the
  authored `0C93` death timer. In both offline four-player modes, a
  test tire added at a sampled wave spawn drove to the gate, delivered
  one 60-point hit, and retired with its controller 127 ms after
  self-damage. The fixture drives the collision mover and supplies the
  body's death message. In separate natural-wave runs, routing
  `06CD` to the mode owner let both modes reach 107,016 ms, where
  `0CB3` node 127 still needs effect handling. Natural tire spawning
  and original-client acceptance remain open. Passed 157 focused tests
  and Ruff on the changed script and test.
- Handle `066B4605` weapon overrides separately from other component
  86 records. Match the linked controller's component 70 slot and
  identifier before insertion, and order records using the authored
  `.024` priority and tie flag. The offline Zombardier controller uses
  slot 0 and identifier `023A.01C` from `171D.003` and reaches the
  `A37A910D` component 46 query. The records still need live consumers
  for aiming and firing. All 82 focused tests and Ruff passed.
- Port the 104319 `A37A910D` linked-entity query into the shared
  script runtime. Subscribe to environment dependency `0x20` before
  evaluating the entity and selector. A host lookup with no record
  returns a typed zero entity. With either an empty slot or an explicit
  fixture target, the Zombardier probe reaches `0CF3` node 3 alongside
  Zomnic. Shock-Tire still reaches `0CB7` node 1. Both blocked states
  use enter hook `C7DCE0` and the component 88 queue at `BC48D0`.
  Live component 46 record production and component 88 processing
  remain open. All 144 focused tests and Ruff passed.
- Register and refresh the three authored component 88 requests
  `B61E6681`, `CFA338CB` and `600E3C59`. Keep priority ordering
  and retire each request with its owning state. Read the possessed
  body's hero resource for `93DCDDFD` and run two `0CF3` branch states
  through their inherited PC lifecycle. With explicit scene bindings,
  all three offline controllers run to frame 125 and reach the
  `B40ACFBA` condition in `0C87`. Request consumption by the live
  movement and targeting systems remains open. All 146 focused tests
  and Ruff passed.
- Preserve the array result of the `STU_160F2578` state for the
  unfiltered gate query. `0C8C` node 15 now stores a one-entity array
  in variable 8439. Node 231 writes a separate array to variable 8618,
  whose consumers count and index it. The filtered candidate selection
  remains open. Both root diagnostics reproduce the previous boundaries,
  and all 53 scene and scene-host tests passed.
  Mission AI and objective execution remain open.
- Resolve the placed-only tag `0A69` in the position expression of the
  authored `0C8C` create action at node 283. Both mode probes read
  the source transform from flat placeable 145. The requested `3C53`
  entity runs `2B72` and is distinct from the three enemy bodies
  referenced by `0C95`. This verifies the placement input only.
- Export selected NPC bodies' authored AI references, associated
  definitions and their script roots. The isolated 104319 candidate
  initializes all three Junkenstein bodies and serializes their first
  observer frames. The strict `0C87` controller now runs its two entry
  states with the base lifecycle observed in the PC client. With explicit
  possession and live health pools, isolated controllers reach node 27
  (`STU_14611C1B`) for Zomnic and Shock-Tire and node 12 (`STU_200B27C5`)
  for Zombardier. The first two controller definitions override `0x20CC`
  to false, while Zombardier retains the true default. Both blocked
  classes resolve to the base PC constructor. Node 30 (`STU_473549CA`),
  queued alongside node 27, has a dedicated PC constructor at `C7EE20`.
  The strict-script regression test covers the two entry states and
  rejects their use outside `0C87`. Encounter startup and enemy behavior
  remain open.
- Trace the original `STU_473549CA` enter and cleanup hooks. The enter
  hook (`C77F60`) resolves the target entity's component bit 86 and
  registers a record through `BC2F00`. The record carries two floats
  with native fallback π (`C78AE0`) and priority with fallback 9999.
  The component orders records by descending priority, with the new
  record's flag controlling ties. Cleanup (`C78640`) removes the same
  record by identity. `0BE2` and `0CF3` also use this state, so its
  consumer needs to be understood before wiring it into controller or
  body execution.
- Confirm that `STU_CF8C7CC5` (`0C87` node 29) shares those enter and
  cleanup hooks and the component's `+0x290` list. Its record builder
  (`C78CE0`) produces kind 2 without the two floats. The body startup
  state `STU_066B4605` targets the same component but uses separate
  hooks (`C7C650`, `C7CD30`) and list `+0x280` via `BC2E40` and
  `BC2680`.
- Match enemy-body branches in `0C95` against the actual possessed
  entity definition using `STU_1A3FA5B0` and `STU_8556841E`.
  Isolated possession probes select the authored branches for all three
  enemies. Model `STU_6E5C5F66`'s ordinary output flow, verified from
  104319 RVA `1B6EBA0` and the optional trace callback at `97A170`.
  Isolated strict `0CB3` startup now reaches `STU_57692020` at node
  188. Client trace recording and mission behavior remain unverified.
- Resolve current possession from explicitly bound scene entities and
  preserve config groups as arrays in strict SubScript initializers.
  In isolated `0C95` switch execution, Zomnic and Shock-Tire enter
  `0C88`, which reaches an unsupported `STU_25ECB55F` query.
  The Zombardier case executes without a child graph on this branch.
- Extract default NPC target tags and implement `STU_25ECB55F`
  membership queries against explicitly bound bodies. The isolated
  `0C95`/`0C88` probes run 30 frames with the default Zomnic and
  Shock-Tire tags. With the `0A6E` encounter tag they take the other
  path and stop at `STU_9B7648C3` on frame 15.
- Resolve `STU_9B7648C3` from the bound body's current combat pools.
  Tagged Zomnic and Shock-Tire `0C88` probes run 1,500 strict frames
  and change the authored health condition from true to false when
  damage drains the pools. The probes enter through the body switch
  and do not cover controller startup or encounter scheduling.
- Evaluate the authored empty teString and two resource defaults in
  NPC body startup graph `0BE2`. All three strict body probes now
  reach node 7 (`STU_90C3BCEA`) after evaluating the schema. Its PC
  state codec is known; authoritative server behavior remains open.
- Use the base state lifecycle for fieldless `STU_90C3BCEA`, matching
  the 104319 PC registration chain through `B4CD94F4`. Strict probes of
  all three bodies reach the following `STU_066B4605` at node 8.
  Its entity-bound service and mission integration remain open.
- Evaluate the spawn heading config `STU_C8C4C20D` for bound map
  placements. The original `0CBA` node 7 angle expression consumes
  both probed 104319 map transforms and applies its authored 180-degree
  adjustment. The probe does not invoke entity creation.
- Resolve the `STU_71A87E92` position config for bound entities and
  its nonzero vector fallback. In the isolated `0C95` state 7 probe,
  two actual map bindings initialize `0CE2` with their positions and
  headings and run the first frame. Entity allocation remains open.
- Route explicit-definition CreateEntity through a supplied scene
  allocator and publish only a newly bound entity ID to the script.
  Isolated Revenge and Endless probes execute authored `0C8C` node 283,
  bind `3C53` at the original marker, write variable 32557 and queue
  node 314. Enemy/hero allocation and live replication remain open.
- Pass the authored hero, team, heading and opaque creation options to
  the scene's hero allocator. Isolated `0CB3` nodes 108 and 110 create
  Zomnic and Zombardier combat bodies through the existing Match NPC
  allocation in a test harness. The following `0C95` PlayScript target
  query `STU_F7262B36` still requires the controller association.
- Resolve that query using the body's declared component 43 link.
  Retiring either entity invalidates the association across ID reuse.
  The authored `0CB3` node 107 now delivers `0C95` to an explicitly
  bound controller through the scene PlayScript queue in isolation.
  Live controller creation and enemy behavior are still open.
- Attach and retire spawned scene components with their PlayScript
  queues. Isolated `0CB3` create nodes 108 and 110 now install the
  authored Zomnic and Zombardier controller graphs and accept `0C95`
  in the creation frame. Live encounter wiring remains open.
- Roll back pending instances when a spawned component fails after
  startup, so the scene can retry attaching scripts to the same actor.
  The regression test injects a PlayScript queue install failure and
  verifies that a replacement component initializes on the next frame.
  All 64 scene host, startup and PlayScript queue tests passed.
- Read selected live health pools for `STU_783B4CF0` without using the
  body's aggregate health. In the isolated original `0C87` node 8
  probe, the condition flips on pool depletion for all three NPCs.
  This exercises the condition independently of controller startup.

#### Rialto runtime integration

- Run Heavy Assault's 1408 charge phase through the collision mover.
  Actual Rialto probes cover a 175-damage contact, stop in motion and
  pursuit to the lower platform. Charge policy and contact geometry
  are reconstructed. Original-client charge presentation is open.

- Deliver the retained terminal NPC body script to viewers joining after
  a death. Wait for their own live baseline acknowledgement and suppress
  historical kill-feed replay. The bot statescript suite covers the
  ordering. The late-join corpse pose still needs client acceptance.

- Verify direct NPC shortcuts from an isolated original 104319 window:
  open the menu, spawn Trooper, target it, stop its attacks, and remove
  its retained entity 44 seconds after a live Deadeye kill. The client
  showed Trooper and 45 remaining Cassidy health. Corpse pose and the
  other four NPCs remain open for visual acceptance. Reject occupied
  spawn points, including retained bodies, in the server-side console.

- Allow an engaged sandbox NPC to reacquire the closest visible enemy
  player after losing its target. Keep pursuit through temporary cover
  and clear engagement on stop. The fallback policy is reconstructed.

- Add opt-in `--npc-hotkeys` for local retail launches. The foreground
  client PID and its lobby TCP connection select the match session. The
  sandbox menu and command replies are sent to that player in match chat.
  Chat, CLI, NPC control and launcher tests pass. Original-client keyboard
  delivery still needs acceptance.

- Assemble a local 104319 runtime with Rialto's movement cache, mission binding,
  Talon graphs and five authored mover records. Verify runtime preflight and
  collision loading through the normal server paths.
- Exercise all five NPCs from Rialto's authored entrance. The in-process match
  verifies console spawn and acquisition, incoming damage, 100 frames of stop,
  McCree primary and Fan damage, 300 frames of corpse retention and removal.
  Flashbang deals 25 damage and uses Rialto's 107-frame stun deadline.
  Five more in-process cases verify a 4.63 m Combat Roll, a 5-to-6 ammo refill,
  and Deadeye lock, damage and cleanup with preset charge. Each release fires
  01EE/14 and the weapon graph's 63-to-64 branch deducts one round.
- Verify five same-floor pursuits on the Rialto entrance geometry with actual
  McCree movement commands after acquisition. Each actor closes distance and
  damages McCree. Assassin establishes a pin at 2.99 m and `{` releases it.
  Add a one-way server-authored connection through the southern railing
  opening to the lower platform. All five NPCs select it in the same Rialto
  pursuit fixture, descend about 6 m using their character mover and reach
  combat range. Other cross-level routes remain open.
  Client presentation and native keyboard delivery remain pending.
- Add a local in-game chat entry for the NPC sandbox. The .npc command uses
  the existing console actions and sends its result to the requesting player.
  The original 104319 client reached the Rialto first-person Cassidy HUD via
  the isolated test host. Live chat commands and NPC presentation remain open.
- Execute Sniper graph 142C's fixed-target MoveTo through the NPC mover.
  The Rialto diagnostic verifies arrival, wall abort, stop and corpse
  retention from a forced state activation. A reconstructed close-range
  trigger starts a 4 m retreat in the Rialto match, with a 6 s cooldown.
  Thirteen navigation tests and Sniper's ordinary lower-platform pursuit
  pass. The original trigger and client presentation remain unresolved.
- Cancel active and queued Sniper repositioning on stop-all, including
  a stop and renewed attack command before the next host tick.
- Cancel unsent start-attack commands when the web console receives stop-all.
  An attack already sent completes before stop is sent, and a new start
  command entered after stop retains its place in the queue.
- Accept bare console keys in local match chat after opening .npc.
  Closing the console or joining another match restores normal chat input.
- Allow the NPC console to spawn closer when the five-metre point is
  blocked. Seven sampled headings at the Rialto entrance now resolve to
  walkable floor before a wall. Ten NPC control tests and five Rialto chat
  lifecycle cases pass. The live client's spawn still needs retesting.

#### McCree Flashbang accelerated flight and range-end blast (in progress)

- Resolve01E9 node7's authored gravity20 and0.05 upward launch bias, speed30
  and range7. Production gravity/launch helpers pass320 original-code cases;
  velocity comparison stubs only subtype lookup, launch comparison uses no stubs.
- Store accelerated projectile velocity/gravity/expiry policy in causal server
  snapshots. Fixed16ms substeps preserve trajectory across skipped host ticks.
  Declare velocity-before-sweep and the existing range/speed expiry clock as
  server reconstruction; native full collision/phase equivalence stays open.
- A scoped Flashbang range/lifetime-end blast now applies its radius3 damage/
  control rather than silently disappearing. Keep other projectiles' default
  linear/expiry paths. Pass30 actual-five-NPC contact/airburst/floor/wall/ally/
  outside-radius cases and5 new flight/causal tests. All 1187 related tests
  pass, including 13 stored server snapshot tests.
- Actual inputs pass three resource10-second cooldown paths: stale early
  release, held reactivation and late buffered press, without timer injection.
- Native bounce, defenses/immunity, complete cast/cooldown and original-client
  projectile/impact/stun acceptance remain open; full hero goal stays active.

#### McCree Fan damage-ray scatter (in progress)

- Apply the authored0..6degree cone to actual McCree01D2 node37 damage rays.
  Generate the two native random tables from algorithms, with32768 exact
  captured-value matches. Pass512 original-code seed/sampling comparisons
  and140 original scatter/rotation cases against production helpers (libm
  stubs, aspect1). Preserve the native near-pole normalization threshold.
- Declare the server entity/instance/node/activation mapping for unresolved
  native seed identities, and the scoped uniform-radius mode binding. Pure
  immutable table caches and event-derived seeds add no advancing RNG state.
- Pass40 actual-five-NPC cases/240 rays, including10 off-crosshair hit cases,
  near/far damage, walls/allies, duplicate input and retained Fan-kill corpses.
  Revalidate15 held-fire Roll,15 Deadeye and five incoming/lifetime cases.
  Explicitly isolate the separate70-case critical/falloff matrix with a
  command-ray adapter; it is not evidence of unmodified Fan accuracy.
- Kill all five console-spawned NPC types through held Fan/automatic reload,
  including Heavy4000 health. Retain each corpse and its position for300
  further frames, then remove with minus; no health/damage/death injection.
- Pass1170 final-source related Python tests, including9 new scatter checks
  and the server causal mutation scenario. No new persistent fields are added;
  the prior13-test snapshot run remains evidence for the unchanged layout.
- Native seed parity, recoil/muzzle transforms and client impact/tracer
  presentation remain open. Full static/native-client goal remains active;
  keep this partial work uncommitted under the user's full-goal commit gate.

#### Weapon volley normalized spread (in progress)

- Model239B571E normalized spread from captured104319 instructions. Bake the
  ramp on activation, preserve float32 arithmetic and retain the final output
  when unlinked; zero ramp returns1 rather than freezing at its initial0.
  Include the baked ramp in causal snapshots.
- Pass120 native/model comparisons and20 native angle interpolation cases
  with declared config/type-lookup stubs. Five actual Talon/RMB scenarios
  produce30 shots with normalized1 and authored0..6 degree inputs.
- Recover the seed lookup and sampling arithmetic with384 original-code
  comparisons, and regenerate both16,384-entry random tables from algorithms
  and seeds with exact captured-value matches. Firing argument/mode mapping
  and ray integration remain open; no copied tables enter the source tree.
- Pass128 original scatter/rotation comparisons at aspect1 with only scalar
  libm stubs, covering both sampling modes with maximum component error7e-8.
- Pass1173 related Python tests, including13 server snapshots and6 new
  spread-state checks. The captured Soldier76 crash-frame regression passes;
  its optional between-shot decay remains outside this no-decay model.
- This fixes the VM spread value only. Combat rays still use command aim;
  Fan sampling, native RNG, recoil, muzzle transforms and original-client
  acceptance remain open. Full hero goal remains active and uncommitted.

#### McCree view height and primary critical policy (in progress)

- Recover02A3 first-person standing1.425/crouched0.9975 from pinned104319 XML.
  Apply those offsets to combat ray origins and target descriptors. Standing
  and crouching low-cover fixtures expose the earlier generic1.55/1.15 error.
- Declare implicit primary2x critical damage only for the owner's McCree01D2
  node31 when the config is absent. Honor explicit values, including Fan's1x.
  This is a scoped server reconstruction, not a recovered global default;
  capsule critical zones and original bones/muzzle transforms remain unproven.
- Pass1154 related Python checks and70 actual-five-NPC gun cases covering
  body/head, falloff, walls/allies/misses. Revalidate five incoming/lifetime,
  fifteen held-fire Roll and fifteen Deadeye scenarios. No new state layout;
  full hero/client acceptance remains open. Fan spread/recoil is still absent.

#### Roll refill handoff and canceled notifications (in progress)

- Queue outgoing Ability resource cleanup before releasing its arbitration
  link, so held primary samples the authored refill before starting its volley.
  This server cross-object ordering is a declared reconstruction; complete
  native ordering remains open. Do not add a special WeaponVolley ammo setter.
- Clear canceled CHECK/CHANGED coalescing markers when a state ends, and do not
  notify ending states of variable changes. Re-entry previously retained a
  stale marker, permanently blocking the empty-magazine reload condition.
- Actual commands now restore partial/empty-magazine Roll primary fire and all
  six secondary rounds. Fifteen actual-NPC cases pass: primary70 with ammo5 at
  frame25; Fan up to300 with ammo0 at frame65. Corpse bodies remain retained.
  Add two notification lifetime regressions. Full static/client scope remains
  open; no new persistent VM fields or arbitration phase are introduced.
- Pass1151 related Python checks and the causal server mutation test, plus
  actual five-NPC15 held-fire, five catalog lifetime, Assassin12, Enforcer4 and
  Deadeye15 cases. The stored VM layout is unchanged; no original client run.

#### Authored Roll steering restrictions (in progress)

- Apply movement properties17/18/19 to split forward/backward/lateral throttle
  magnitudes before acceleration; restore lateral sign and clamp as captured
  104319 C33960..C33A8D does. Existing records previously had no physical effect,
  allowing ordinary input to turn Roll velocity. Preserve raw input bytes and
  next-frame modifier start/end boundaries. Jump/crouch restrictions also pass.
- Pass1147 related Python tests, including10 Roll and47 mover checks, plus120
  isolated original instruction-prefix comparisons with a declared scalar
  modifier-query stub. No state layout changes; previous13 causal snapshots
  remain schema evidence. Revalidate all five actual NPC Roll/combat cases.
- Diagnose further interlocks/air behavior without claiming native equivalence.
  Holding primary through Roll still loses the refill despite an ammo53=6
  authored write at its end; active volley output/cache and native ordering
  remain the next investigation. Full static/client goal remains active.

#### McCree Roll velocity and buffered cooldown input (in progress)

- Connect authored01F0 velocity actions8/11/17 to sampled next-frame physical
  movement. Keep resource direction/duration/refill/end/cooldown, clear pending
  work on control/death/retirement, and include it in both causal snapshots.
  Static104319 instructions support one-frame desired-minus-current velocity
  scheduling; the horizontal end clamp and basis/phase behavior remain declared
  reconstructions. This is not a general native velocity backend.
- Independent40-frame input changes from0m to about6.15m with no throttle and
  still refills5->6. Exercise direction, yaw, diagonal, wall, duplicate frames,
  control cancellation, retirement and cooldown behavior in source tests.
- Fix shared Ability early-press handling: retaining a press while gates fail
  must preserve its original timestamp. Rewriting it each frame previously
  caused released early presses to cast automatically at cooldown expiry.
- Pass1098 related Python tests,13 causal server snapshot checks and3 frontend
  key checks (1111 Python total), plus five actual NPC Roll/combat cases and
  existing Assassin12/Deadeye15 matrices. Snapshot layout remains unchanged by
  the final early-press fix. All five NPCs can damage McCree during/after Roll;
  primary fire after recovery deals70 to each. Full hero/static, cross-hero and
  original-client acceptance remain open; no commit or merge.

#### Collision-aware manual NPC pursuit (in progress)

- Add bounded floor/headroom/capsule-width A* routing and physical Mover pursuit
  for engaged manual NPCs. Use2.5m Assassin contact and8m ranged standoff as
  explicit policies; replan reachable24m prefixes for distant targets. Preserve
  paused/duplicate/catch-up boundaries, stop/death/corpse/removal behavior and
  final-yaw movement input. Include navigator/mover/path/goal in causal snapshots.
- Correct strict contact arrival and final-waypoint retirement;105 original
  Rialto regional forward/reverse movement routes pass with actual mover data.
  Split runtime A* into retained4-pop-per-update slices, including catch-up;
  cancel pending work on stop/control/death/body/world invalidation and export
  its frontier in causal snapshots. A real Heavy search formerly taking3.37s
  now stays within4 nodes per update in a120-update fixture (13.6ms observed
  maximum); this is not a global timing or reachability guarantee. Sampled-goal
  latency for moving targets remains a documented reconstruction limitation.
- Recover five omitted Talon mover records from existing104319 XML into a
  separate43-entry local runtime. The original38-entry table lacks these bodies;
  earlier fallback-dimension probes are not original NPC geometry acceptance.
  Preserve all normal inputs and keep extracted data out of Git. The task
  runtime's real-map collision cache is not populated, so it is not deployment.
- With real mover data, pass five default5m spawn/engage/damage/stop/corpse/remove
  cases, five chase/speed/stop cases and two actual Assassin obstruction cases.
  The079F original movement-cache spawn-area probe reaches contact/25 damage
  in10 frames under isolated rules; full PvE/native-client acceptance is open.
- Real dimensions expose Deadeye shooting over the short Assassin; constrain
  reconstructed target hardpoint to the upper capsule. Pass the15-scenario
  actual-resource ultimate matrix after the fix. Native animated bones remain
  unproven. Range/body changes can release then legitimately reacquire via pursuit.
- Thirteen navigation/locomotion and one short-target regression are added.
  Current incremental-source broad regression passes1090 tests and3 frontend
  key checks;13 causal server snapshot checks also pass (1103 Python total).
  No original client was run; full AI/navigation/specials,
  hero/cross-hero and native presentation remain open. Keep the goal active and
  changes uncommitted pending the user's complete static-acceptance gate.

#### Resource-backed manual Assassin pin (in progress)

- Route declared manual Assassin slot0 to1157 button36 and supply a scoped,
  data-only1650 target context for target536. Resolve owner/current-target health
  from the match. Enforce an explicit3m contact/LOS policy; automatic approach
  and native controller allocation remain open.
- Add an explicit StateModifyHealth world service. The scoped graph supplies
  amounts/delay; reconstructed default mode applies once and mode1 integrates
  amount/second over VM time. Retain victim control across pin scope23, release
  held input and stop running abilities through authored exits. Track source/
  victim body identities separately from timed Flashbang stuns in Combat.pins.
- Retire control and old target state on stop, geometry/team/range loss, source
  stun/death/removal, target death/replacement and script failure. Preserve
  corpses and independent stun deadlines. Include context, clock and pin registry
  in causal snapshots. Manual reengagement interrupts unresolved release Anim31
  through authored end plugs; its original asset duration is still unknown.
- Eight new source tests and12 actual-resource scenarios pass damage clock,
  interruption/control release and reengagement checks. In the tested base
  resource configuration contact deals25 and continuous damage100/second.
  No target/controller injection or native-query override is used in those
  actual-resource cases; death fixtures use authoritative damage directly.
  Pass1116 Python tests (1089 broad,13 server snapshot,14 console/API) and
  three frontend key tests. Enforcer4 and Deadeye15 actual-resource scenarios
  also pass again. Ruff/diff checks pass; no original client was run.
- No original client was run. Native health-mode/clock/immunity/controller/wire,
  full release/cooldown/counterplay, AI/navigation/special presentation and
  complete McCree/cross-hero acceptance remain open. Goal stays active and this
  partial hero work remains uncommitted.

#### Declared manual Enforcer control context (in progress)

- Declare4B-present/5C-absent controller components for manual Enforcer bodies.
  Resolve only13EB owner B96D3A98 eligibility and9B7648C3 aggregate health from
  explicit state. Synchronize initial NPC script health after all pools exist.
  Preserve unknown foreign/controller services and other NPC/placement behavior.
- Include declared controller components in VM/server causal snapshots. Six new
  policy/query/snapshot tests and an initial pool-sync regression pass. Eight
  offline original predicate-tail/bitset cases match Python with controller
  lookup/output adapters; full native controller allocation remains unproven.
- Four actual-data console/input scenarios pass open/restarted attacks, static
  wall obstruction/recovery, allied rejection, Flashbang interruption/recovery,
  stop with100 damage-free frames, actual primary kill, corpse retention and
  explicit removal. Native queries are not overridden in these combat probes.
  Pass1094 related tests:1081 combat/script/VM/bot tests and13 server snapshot
  checks. Ruff and diff checks pass; no original client was run.
- This remains a resource-backed server reconstruction. Native controller/entity
  wiring, pellet/projectile/animation equivalence, full AI/navigation/specials,
  Assassin attacks, client presentation and complete hero acceptance remain open.
  Keep the full goal active and changes uncommitted.

#### Deadeye per-target bridge (in progress)

- Add scoped McCree022F target queries and431F3FCC ownership of external01EE
  target effects. Supply message parameter92 as target536 and direct authored
  volleys toward that target. Keep the original01EE charging/damage graph;
  reconstruct target geometry and health lookup explicitly. Preserve baked
  target arrays until the authored ability exit; encode target IDs with age0.
- Retire owned effects on target loss/death/removal, scope exit, invalid owner
  and body retirement. Include target queries and owned instance IDs in causal
  snapshots. Missing external01EE produces no targets and an explicit warning.
- Pass15 actual-input offline matrix scenarios and1087 related source tests,
  including10 new bridge tests and13 full server snapshot checks. Ruff and
  diff checks pass. Original-client acceptance was not run.
- Starting Q charge is explicitly filled and visibility uses an adapter in the
  external matrix. Native filters/immunity/cone/aging/effect-manager semantics,
  charge economy, complete cross-hero behavior and presentation remain open.
  Keep the full hero goal active and changes uncommitted pending complete static
  acceptance. No hero lane is marked complete or merged from this partial work.

#### Native state-input joins and Deadeye timing

- Implement1113EBD5 distinct-input joins from the104319 input handler rather
  than permissively following output. Track producer/plug arrivals, ignore
  duplicates, request sibling completion checks, clear registrations before
  output and abort active referenced states only after accepted output. Resolve
  states after callbacks; missing states are not allocated as a side effect.
- Include pending arrivals and current traversal context in VM/server causal
  snapshots, restore nested traversal context and clear arrivals on teardown.
  Update the snapshot storage contract test for these new fields.
- Pass945 relevant tests (932 script/VM/NPC/projectile/McCree plus13 server
  snapshot), including10 new join and actual Deadeye command tests. Forty
  offline native-handler arrivals match Python return values, registry order,
  completion checks and aborts; engine lookup/output/event services are adapters.
  Ruff and diff checks pass. No original-client acceptance was run.
- Deadeye now survives warmup, retains the resource's six-second window and
  supports repeated secondary cancel without normal ammunition loss. Test charge
  is explicitly filled. Target acquisition/per-target charging/damage and the
  full ultimate remain open; no replacement damage formula is installed.
- Manifest-verified research resolves the per-target effect053/0056 to01EE in
  an external bundle. Normal runtime data/services and original working changes
  remain unchanged; no complete hero lane merged. Full PvE AI/navigation/specials,
  McCree/cross-hero and original-client combat acceptance remain open.

#### Resource-backed Flashbang control reconstruction

- Preserve authored hit-effect IDs and route Flashbang's053/0079 effect to an
  explicit server control policy. Resource-derived mode flag13408 chooses0.8s
  or1.7s; exclusive deadlines use world ticks. Release held/buffered input, stop
  running abilities through their authored exit paths, suppress player movement
  and attacks, pause NPC routes without catch-up and consume suppressed shots.
- Retire control on expiry, death, body replacement and manual NPC removal.
  Retained corpses remain present. Include deadlines in server snapshots and
  verify that they change the causal digest. Splash now checks static impact-
  to-capsule visibility before applying damage and control through cover.
- Pass138 relevant tests:125 combat/NPC/projectile/route/McCree and13 server
  snapshot checks, including8 new actual-input/control/lifetime methods. Ruff
  and diff checks pass. Fix a test fixture's shared-spawner mutation discovered
  by the combined regression; subsequent fresh-process regressions pass.
- Actual-five-Talon offline probes show25 Flashbang damage and input release
  for all five; Trooper/Sniper/Heavy resume damage after expiry. Console stop
  during control prevents automatic recovery attacks. Enforcer/Assassin incoming
  attacks remain unresolved. Fixtures use adapter transport/permissive VM.
- This policy does not execute the complete native224E status manager. Native
  immunity/cleanse/stacking/barrier interactions, dynamic mode status, status
  replication/HUD/animation/audio and original-client acceptance remain open.
  Deadeye/full hero combat and NPC AI/navigation/specials remain open; no hero
  lane merged. Normal runtime/services and original working changes preserved.

#### McCree melee static-wall occlusion

- Prevent quick melee from damaging targets through static walls: retain the
  authored melee sphere and viewed capsule, then check eye-to-capsule-surface
  visibility. Geometry is an explicit server reconstruction, not native hitbox
  equivalence. Shared quick melee uses the same check for players and NPCs.
- Pass83 McCree/combat/NPC/projectile tests, including3 new real-input methods
  covering visible and wall-blocked player/NPC hits, allies and range refusal.
  An external actual-five-Talon probe passes all10 visible/wall cases. Ruff and
  diff checks pass. Native-client acceptance was not run.
- Record the actual McCree input frontier and recovered Flashbang status resource
  route. The current VM does not execute its complete stun path; Deadeye still
  lacks target/charged damage acceptance. Roll motion, complete skills/cooldowns,
  five-NPC AI/navigation/specials and original-client combat remain open. Normal
  inputs/services and original working changes are preserved; no hero lane merged.

### 2026-11-08

#### Native array selection for PvE difficulty configs

- Implement STU_4BD39CFD with scalar index evaluation and collecting container
  evaluation, array-only bounds checks and successful-null fallback. Preserve
  nested value types and watched index/container updates; unknown child configs
  still fail strict execution. No mission difficulty is invented.
- Execute the original104319 selector/conversion/lookup offline:15 cases match
  the Python runtime. Config providers and value storage/copy are adapters.
  Pass178 relevant tests, including5 new array selection/watcher/failure checks;
  Ruff and diff checks pass. Native-client acceptance was not run.
- Resolve a zero-damage cause in Enforcer's authored weapon. An external
  forced-controller experiment now emits resource-defined damage; its controller
  assumption is unverified and is not production code. The ordinary five-body
  probe still only proves Trooper/Sniper/Heavy damage; Enforcer/Assassin control,
  navigation/specials and full McCree/client combat remain open. Normal inputs,
  services and original working changes remain untouched; no hero lane merged.

#### Authored NPC weapon component mounting

- Share body weapon-root allocation between player and NPC scripts: preserve
  sparse slots, seed slot bindings and allocate manager/weapons before entries.
  This restores the Sniper body's omitted manager and two weapon graphs without
  replacing authored attack damage or timing.
- Pass107 relevant tests (23 NPC script,15 NPC control/lifecycle,27 driver,
  5 body-script and37 projectile), Ruff and diff checks. The new test exercises
  sparse-slot firing and decodes the NPC observer baseline with mounted roots.
- Actual five-body offline data now yields Sniper damage100 against McCree225;
  Trooper20 and Heavy Assault5 still work. All three stop damage for80 further
  frames after stop. Enforcer and Assassin remain unable to damage in200 frames.
  The adapter omits NPC observer projectile transport; native visuals, autonomous
  AI/navigation/specials and complete McCree acceptance remain open. No client
  launched, normal data/deployment unchanged, no completed hero lane merged.

#### Companion NPC console and locked server API

- Add a dark companion NPC console linked from the dashboard Server page. Its
  page-local keys and buttons call the real loopback API; account text input does
  not trigger shortcuts. Serialize rapid menu/selection requests, show refused
  commands and never automatically retry mutations.
- Resolve the chosen account's Match and execute commands under GameServer.lock.
  Reject invalid keys/menu state, absent players, missing catalog and frozen-clock
  mutations. Load an explicit external ORPHEUS_NPC_CATALOG and optional startup
  ORPHEUS_GRAPH_BUNDLE without replacing normal runtime data.
- Pass51 Python HTTP/dashboard/NPC tests and5 JavaScript request tests (56 total),
  Ruff and diff checks. Real HTTP fixture requests complete all25 five-body menu,
  spawn, engagement-command, stop and removal operations. This fixture has no
  native client and no running game clock; it does not establish actual attacks.
- Browser preview initialization fails waiting for Statsig configuration. Visual
  and real keyboard acceptance remain open. The isolated fixture closes with no
  NPCs remaining; normal services/data and original working changes are preserved.
  Full enemy navigation/specials/McCree skills/client combat and normal deployment
  remain open. No complete hero lane is merge-ready. Publication helper is absent.

#### Manual NPC console commands and engagement input

- Implement console command semantics for menu/selection, explicit removal,
  crosshair-selected engagement and stop-all. Spawn requires visible floor;
  selection/aim uses reconstructed sandbox distance and static-visibility policy.
  No native console hook, keyboard frontend or production mounting is installed.
- Drive actual slot0 input, target-player yaw/pitch and input release on target
  loss/occlusion. Stop cancels pending/consumed input and owned projectiles;
  idle manual VMs advance while damaging reports are suppressed. Track queued
  input separately to cancel a press before its first VM update. Preserve new
  target/input/pitch state in snapshots and movement output.
- Pass136 related and13 server-snapshot tests (149 total), including9 new control
  tests, Ruff and diff checks. Actual body data emits primary damage for Trooper
  and Heavy Assault with no later damage in the80-frame stop probe. Enforcer,
  Sniper and Assassin emit no shots and retain unresolved query/behavior gates.
- A separate original104319 console-option probe fails relay loading with Windows
  access denied and times out login. No console window or grave-key overlay is
  observed on that screen; post-login console availability remains unknown.
  Full navigation/specials/McCree skills/ultimate/client combat remain open.
  No normal deployment; mandatory publication helper remains missing.

#### Prepared PvE enemy base-pool catalog

- Add an external XML catalog extractor that resolves actual NPC HealthPool
  type and directly wired schema setters, defaults and body overrides. Preserve
  source fingerprints and list unapplied difficulty/conditional pool nodes.
  The NPC body's variable221 routes to type2 shields; legacy armor labels are
  not used. Validate selection keys, full GUIDs and finite explicit pool values.
- Pass three extractor and six NPC runtime/catalog tests (nine total), Ruff and
  diff checks. Prepare all five local enemy definitions outside Git. Extend the
  validated external script bundle by33 graphs with no new missing references.
- In a fresh in-memory Match, all five actual body scripts load, McCree primary
  input deals70 damage to each, body creates encode and removals complete. Flat
  collision, adapter transport and permissive VMs remain explicit probe inputs;
  this is not enemy AI, complete skills/ultimate or original-client acceptance.
- Console keys/menu, production mounting, navigation/specials and full combat
  remain open. Normal runtime data is unchanged. See PVE_COMBAT_SANDBOX.txt.
  The required publication helper remains absent; no manual push is performed.

#### Manual NPC combat body lifecycle

- Add validated explicit NPC definitions and match-thread spawn/removal APIs.
  Fresh entities join combat with supplied health/armour/shield pools, retained
  corpses, creation boundaries and queued body creates for spawned viewers.
- Explicit removal selects only manual NPCs, ends their scripts/projectiles
  without explosions, clears attacks/respawns/combat state and queues destroys.
  NPC projectile retirement no longer assumes its source has a player client.
- Pass five real-Match lifecycle tests, 37 projectile tests and 28 combat tests
  (70 total), Ruff and diff checks. No fresh original-client run or deployment.
- The five Talon definitions, pool routing, navigation/AI/specials, console keys,
  McCree abilities/ultimate and complete sandbox acceptance remain open. Parallel
  hero goals require complete executed static acceptance before serial integration.
  See docs/PVE_COMBAT_SANDBOX.txt. The required publication helper is still absent.

#### Optional persistent NPC corpses

- Add an opt-in Bot.retain_corpse policy for the requested Rialto combat sandbox.
  Death still sends normal notices and advances the bounded terminal script;
  retained bodies receive no respawn deadline and reject stale replacement calls.
  Keep the policy in passive server state. Existing training bots still respawn.
- Pass 28 combat tests (including retained lifetime, dead-target exclusion and
  terminal callbacks), 22 NPC script/transport tests and 13 server snapshot tests.
  Ruff and diff checks pass. No fresh client or normal deployment is claimed.
- Manual five-enemy spawning, console keys, navigation, specials, McCree combat
  and visual corpse persistence remain open. See docs/PVE_COMBAT_SANDBOX.txt.
  The complete combat sandbox remains unaccepted. Publication uses the required
  helper; its existing absence still prevents synchronization.

#### Native persistent receiving message State

- Mount strict9D6CF8AC through explicit message contexts. Preserve dual receiver
  channels, the native nonzero-key/flags clearing rule, selection generations,
  filter scopes, three parameter modes and separate message/filter/cache
  dependency epochs. Restore deferred begin, forced/non-forced refresh, tick
  routing, context outputs and allowed idle/receive/retrigger subgraph changes.
- Retain per-row output links and duplicate targets, in-place refresh and old
  destinations for baking. Restore live best-source getters without watchers,
  cached array getters and failed-output fallback distinct from successful null.
  Bound variable recursion exposes the lower value and releases guards on faults.
  Context/physical retirement drops rows quietly and refuses replacement-context
  borrowing. Native keyed type12/indexed paths and linked array checkpoints remain strict gaps.
- Encode sender identity/kind and stacked payloads. Preserve dynamic/frame-cache
  binding policy in runtime links, driver snapshots, wire output and diagnostics;
  the previous always-false binding policy could not represent receiver links.
  Extend passive VM storage without invoking getters or claiming shared restore.
- Pass3268 original production-control comparisons (384 invalid selected scene
  owners remain outside SceneWorld),1728 getters,1288 binding operations,360
  variable resolver cases,4864 writer/4864 reader cases and256 binding-policy
  reader suffix cases.16628 total comparisons use declared service/storage
  adapters; actual authored subgraphs and the complete binding reader are not
  run by these probes. No game code is patched. Add25 behavior tests; final1086
  related tests pass in26.003s and33 server tests in249.063s (1119 total), with25
  matching frozen source hashes and Ruff/diff checks.
- All535 extracted receiving nodes complete1605 isolated empty-source/pre-init
  registration/cleanup fixtures under three declared policies. No ordinary
  initialization or authored plugs execute. Full-controller fixtures now need
  explicit message contexts: without one they retain0F44/node7; with declared
  role/frame/generation plus earlier hero/team inputs, all three profiles retain
  0C90/node41's unknown mode component. Failed-helper rejection/cleanup passes.
- Fresh ordinary/placed/real-Match probes retain81A9AB10,50/123 completed first
  frames and rootD38/node106 before controller execution. Native engine roles,
  generation/filter policy, ordinary mode mounting, actor lifetimes/transport,
  original-client receiver acceptance, full story/cinematics/five enemy AI and
  extraction/results remain open. No fresh client run or normal deployment is
  claimed. See docs/MESSAGE_RECEIVER.txt. Publication helper remains missing;
  no GitHub push is performed.

#### Persistent message parameter providers and receiver caches

- Share native parameter providers across one component's instances. Preserve
  reverse ordering, null barriers, GUID0 lookup and destinations written by
  failed providers. Native Entry selection and legacy delivery use scoped VM
  providers; legacy per-instance providers remain the outer compatibility layer.
- Add a sender-backed scope with builtin owner/source/subject identities, first
  full-key matching, missing-row success/int0 and missing-config fallthrough.
  Evaluate in the source instance with the receiver watcher, live-context guards
  and a shared cross-component budget. Keep scalar success separate from value.
- Add the three native receiver cache modes, retaining ordered key/value rows,
  duplicate senders/keys, stacked unmatched caches, iterator versus whole-value
  array handling and different null/failure rules. Map/type13 stays scalar.
  Native keyed type12 storage, live output bindings and lifecycle are still open.
- Pass936 original scope/provider-chain and624 cache comparisons with declared
  engine/storage adapters and unchanged game code. Re-pass1350 Entry binding,
  24 Entry scope (including zero-ID),3024 selection,60 subject,2688 lifetime,
  4626 sender,3456 outgoing-action and1296 hero-iterator comparisons. Add26
  behavior tests. Final1061 related tests pass in25.205s and33 server tests in
  243.748s (1094 total), with20 matching frozen source hashes and Ruff/diff.
- Receiving-State channel/epoch integration, live getters, output application,
  context variables, idle/receive subgraphs and codec remain unimplemented.
  Fresh ordinary/placed/real-Match and explicit controller/Entry probes retain
  their previous frontiers:81A9AB10,50/123 first frames and rootD38/node106 before
  controller execution. Full story/cinematics/enemy-AI/extraction acceptance,
  original-client verification and normal deployment remain open. See
  docs/MESSAGE_PARAMETERS.txt. Publication helper is still missing; no push.

#### Native persistent sending message State

- Connect strict38EE1100 to the persistent manager through explicit per-component
  Contexts and a shared Host. Restore scalar message/priority-resource guards,
  native target policies, channel flags, frame/sequence reuse, watched targets,
  refresh/cleanup and once-only VM timer notification. Parameters remain lazy
  for receiving States. Native frame/role/priority/notification services stay
  explicit; unknown services remain strict. See MESSAGE_SENDER.txt.
- Preserve each component's budget and binding lifetime. Discard detached/failed
  State rows without callbacks or touching other owners; invalidate callbacks
  interrupted by terminal discard. Retain source caches in passive State layouts;
  complete shared-manager export/restore remains unsupported.
- Fix the owner-frame sender reply encoder: preserve low16 sequence bits, emit
  presence plus variable-width unsigned16 for nonzero values. Match768 native
  writer and768 reader cases across width and word boundaries. Also pass4626
  native registration,396 initialization-flag and16 timer cases with declared
  adapters and unchanged game code. The manager's39394 original comparisons
  pass again after terminal discard support.
- Resolve1B72510 to EntityInstance's known null virtual callback; do not repeat
  transition actions after registration. Add22 sender tests and two manager
  cleanup tests. Final1035 related and33 server tests pass (1068 total), with
  matching frozen source/native hashes and Ruff/diff checks. Superseded runs from
  before the null-callback correction remain archived as intermediate evidence.
- Isolated actual-data fixtures cover47 senders in five mode/controller/placed
  graphs under three declared role profiles.44 complete all profiles; three keep
  strict unknown queries. No ordinary initialization or authored plugs run.
  Fresh controller/placed/Match probes retain81A9AB10,50/123 first frames and
  rootD38/node106 respectively; the receiving State and full mission remain open.
- No fresh original-client run, deployment, complete story/cinematic/enemy-AI or
  extraction/results acceptance is claimed. Publication helper remains missing;
  no GitHub push is performed. Normal inputs and unrelated launcher work remain.

#### Native persistent message-State manager

- Restore the standalone persistent sender/receiver manager: exact native channel
  keys, local/global lookup, float32 priority and flag/frame/sequence arbitration.
  Preserve duplicate receivers, metadata-copy upserts, swap removal, frame-based
  sequence allocation and dirty-notification order. Counted selection filters all
  candidates; uncounted selection skips weaker candidates. Collection keeps order
  and duplicates. See MESSAGE_MANAGER.txt.
- Require explicit owner validation, shared budgets and dirty callbacks. Reject
  unknown filters and unsupported callback mutation. Terminal retirement clears
  storage without graph callbacks; a missing receiver in an existing channel is
  refused instead of reproducing an invalid native memory operation.
- Pass17920 original single-selection,17920 collection and3554 mutation comparisons
  with declared storage/descriptor/filter/notification adapters and unchanged game
  code. Add19 behavior tests, including an actual VM operation's budget/fault;
  all1011 related tests pass in24.643s with frozen hashes, plus Ruff/diff checks.
- This backend is not yet mounted by SceneWorld or the sending/receiving States.
  Native identity/channel/frame/filter policies, variable bindings, subgraphs,
  replies and complete State lifetimes remain open. Existing mission frontiers
  are unchanged; no fresh client run, deployment, story/cinematic/enemy-AI or
  extraction/results acceptance is claimed. Publication helper remains missing;
  no GitHub push is performed.

#### Native game-message entry reception

- Preserve full ordered packet parameters, repeated keys and separate caller/
  instigator identities in shared-scene delivery. Select authored entry-array
  nodes in context0 with scalar messages, one-shot indices and explicit filter
  services. Unknown filter engines remain strict; no policy default is installed.
- Queue native parameter/context assignments before Entry events at the receiver
  clock. Match named/positional rows in incoming order; missing inputs keep old
  values. Preserve Dynamic-only context casts, typed invalid identities and the
  source-current-object getter's forward-possession/fallback behavior.
- Add transient parameter scopes with builtin9/A/B and first-full-key lookup.
  Remove scopes after selection/binding, including faults. Check source/receiver
  lifetimes and shared budgets. Passive VM export includes disabled entry indices,
  packets, scopes and queued writes without callbacks. Legacy transport and the
  independent sending/receiving States remain outside native entry acceptance.
- Pass1350 original queue/binding,3024 entry-selection,15 scope and60 subject
  comparisons, plus one native null-namespace fault probe, with declared engine/
  storage adapters. Fix actual named message entries retaining idle transient
  scripts;2688 original lifetime cases also pass with the extracted class name.
  Add25 behavior tests;992 related and33 server tests pass with
  frozen hashes, plus Ruff/diff. See MESSAGE_RECEIVE.txt.
- Actual100B's15 entry nodes pass isolated pre-init queue fixtures, including
  caller bindings10110/10111/10112. Ordinary mode initialization and entry plugs
  are not executed by those fixtures. Three explicit controller profiles still
  retain the unknown06FF receiver; ordinary controller retains81A9AB10; real Match
  retains rootD38/node106. Placed50/123 and failed-receiver cleanup remain unchanged.
- No fresh original-client run, deployment or full story/cinematic/enemy-AI
  acceptance is claimed. Normal inputs and unrelated work remain intact.
  Publication helper missing; no GitHub push is performed.

#### Native outgoing game-message construction

- Restore strict ActionSendGameMessage scalar message selection, generic target
  collection and guard/evaluation order. Preserve duplicate external targets,
  coalesced self delivery and distinct owner/inherited/overridden source inputs.
- Collect every parameter into a typed array, including empty arrays. Retain
  ordered full keys and duplicates in the request. Actual0C90/node41 parameter
  008D is now tuple(0,), correcting the earlier scalar parameter while preserving
  the team query's scalar0. Unknown mode receiver still stops delivery.
- Preserve scalar destination and success separately: empty hero iteration writes
  int0 with failure, so source overrides retain their inherited source. Existing
  scalar-value callers keep their behavior. Bind new services to actual component
  lifetimes and shared budgets. Unsupported instigator/repeated-key delivery stays
  strict; non-strict compatibility and the separate sending State are unchanged.
- Pass3456 original action construction and1296 hero-iterator comparisons with
  declared engine/storage/status adapters. Add18 behavior tests;967 related and33
  server tests pass with frozen hashes, plus Ruff/diff. See GAME_MESSAGE_ACTION.txt.
  PC code constructs external target lists but only dispatches self; it does not
  establish server forwarding or complete native message consumers.
- Ordinary controller retains81A9AB10; real Match retains rootD38/node106 before
  controller execution. Placed50/123, failed-receiver rejection and cleanup remain
  unchanged. No fresh original-client run, normal deployment or complete story,
  cinematic/enemy-AI acceptance is claimed. Normal inputs and unrelated work remain
  intact. Publication helper missing; no GitHub push is performed.

#### Native entity team query and filter dependencies

- Implement65ABFCCC with native no-output versus signed-1 behavior, uint32
  entity conversion, first-pass dependencies and a fresh second lookup. Decode
  five team bits with lowest-bit priority, ignoring unrelated/spectator flags.
  Context, lookup and observer services remain explicit; unknown data stays strict.
- Bind contexts to actual component lifetimes. Preserve callback retirement,
  stale-component isolation and shared lookup budgets. Do not infer a team from
  ownership or install a normal-world service/default for unresolved queries.
- Pass1600 original query comparisons and128 full filter-decoder comparisons
  with declared engine/pointer/storage adapters. Two additional null-namespace
  probes fault natively and remain unsupported. Add21 behavior tests;949 related
  and33 server tests pass with frozen source hashes, plus Ruff/diff checks.
- Three explicitly supplied controller profiles now prepare0C90/node41's06FF
  hero-list/team parameters and retain the unknown mode receiver. Delivery is
  unaccepted. Ordinary controller still retains81A9AB10; real Match still retains
  rootD38/node106 before controller execution. Placed50/123 and failed-receiver
  cleanup remain unchanged. See ENTITY_TEAM_QUERY.txt.
- No fresh original-client run, deployment or complete story/cinematic/enemy-AI
  acceptance is claimed. Normal inputs and unrelated work remain intact.
  Publication helper missing; no GitHub push is performed.

#### Native controller hero-catalog iteration

- Implement1AAB4B4F scalar-first, collected-value and nested-group interfaces.
  Preserve typed integer0 when scalar iteration yields no item, ordered Assets,
  duplicate/zero handling, selector watches and dependency kinds3/37. Unknown
  engine lookup, catalog and availability policies stay strict owner services.
- Bind services to the actual script component lifecycle. Old instances cannot
  borrow a replacement's context or retire it on failure. Detach/fault/unbind and
  callback retirement close the owned iteration path; rejected rows share budgets.
- Pass1296 original iterator/wrapper/traversal comparisons with declared engine
  and storage adapters, including one iterator/vector release per case. Two
  missing-environment probes confirm null-scratch behavior; no empty-success
  result is fabricated. Full catalog construction and availability remain open.
- Six retained graph references include actual0C90/node55 and node147 configs:
  the former receives all supplied assets, the latter reads the first. The
  ForCode State and independent5E805B5A list State remain unaccepted. With explicit
  role/catalog inputs, all three controller profiles now retain65ABFCCC. Ordinary
  execution still retains81A9AB10; real Match still retains rootD38/node106.
- Add21 behavior tests;928 related and33 server checks pass, plus final native/unit
  and Ruff/diff rechecks. Final lint/docstring corrections preserve executable
  ASTs, with earlier sources retained locally. Placed50/123 and failure cleanup
  remain unchanged. No fresh original-client run, deployment or complete story,
  cinematic/enemy-AI acceptance is claimed. See CONTROLLER_HERO_ITERATION.txt.
  Normal inputs and unrelated work remain intact. Publication helper missing;
  no GitHub push is performed.

#### Collected config-array values in variable assignments

- Correct SetVar and SetVars to use the native +28 value interface. Config groups
  now assign all collected values, including typed empty arrays. Preserve direct
  dynamic arrays, nested iterator order, null-member handling and strict faults.
- Match SetVars pointer rules: skip missing targets before evaluating values;
  write integer0 for missing/failed values, while successful null remains null.
  Earlier pair writes remain visible to later values. SetVar retains its different
  rule of skipping either absent pointer. Indexed/keyed store routing is preserved.
- Pass216 original execution cases, including212 value comparisons across both
  actions and four guard/order cases. Replay100 real config inputs with declared
  dynamic values; the635-graph bundle has108 direct array assignments, including
  30 in the static Rialto closure. Adapters and full-engine limits are documented.
- Add13 behavior tests;907 related and33 server tests pass, with Ruff/diff. The
  isolated placed catalog remains50/123 first frames complete,73 strict faults.
  Normal controller still retains81A9AB10; Match retains rootD38/node106 before
  controller execution. Failed receiver/queue cleanup remains verified.
- Original PC loader/cache and BooleanSwitch probes establish81A9AB10's no-output
  client fallback, not its server meaning. No guessed default is installed.
  Three explicit input profiles reach1AAB4B4F; its iterator remains open. No fresh
  original-client session, normal deployment or full story/cinematic/enemy-AI
  acceptance is claimed. See VARIABLE_ASSIGNMENTS.txt. Normal inputs and unrelated
  work remain intact. The publication helper is missing; no GitHub push occurs.

#### Native entity existence and current-possession queries

- Implement E72F6348/0AC15F78 with explicit owner namespace/environment, complete
  lookup and dependency inputs. Preserve no-output failure, Bool false and typed
  Entity(0) as distinct outcomes, nested variable watches and callback ordering.
  Retire contexts on detach/fault/unbind; do not infer forward current possession
  from the reverse primary-possessor catalog or map bindings.
- Pass1680 original-instruction comparisons with declared engine/storage adapters,
  including112 unchanged current-object getter calls. Two earlier read-only
  original-client hero-switch captures agree with component44+D8. No fresh client
  session, full engine timing or complete mission acceptance is claimed.
- Actual000E/0F44 with explicit created controller/body and query inputs now creates
  0C90/1194 and retains81A9AB10/frame0. Failed bound controller messages still fail
  closed. Real Match still prepares148 components/queues and retains rootD38/node106
  before controller execution, then retires bindings. No readiness or deployment.
- Add19 behavior tests;894 related and33 server tests pass, with Ruff/diff checks.
  Full controller/body/actor lifetimes, engine services/phases, cinematics, enemy
  AI and mission/results remain open. See ENTITY_QUERIES.txt. Normal inputs and
  unrelated working changes remain intact. Publication helper remains missing;
  the required synchronization cannot run and no GitHub push is performed.

#### Declarative shared-variable State and original-client acceptance

- Model9D7BF987 with common State lifecycle and strict agreement between Dynamic
  declarations, both compiled node sync groups and graph sync metadata. Preserve
  an empty codec and passive snapshot storage; no variable evaluation or writes.
- Execute24 original allocation/binding cases with the captured parent registry
  record and no replaced callbacks. All278 real nodes/1494 declarations agree;
  the production validator accepts all278 without allocating variables or states.
- Two independently created original-client matches verify the actual0F44/node33
  common State object, three on/off cycles, counter reset, unchanged typed v940,
  phase ACKs and retired native bindings. This is an isolated owner-frame fixture,
  not complete controller execution. Client closed normally; owned server stopped.
- Five former placed9D7 stops now complete frame0:50/123 nonempty components pass
  in the unchanged isolated catalog, with73 strict stops. Actual000E/0F44 now
  retains world query E72F6348/frame0; failed controller messages still fail closed.
  Shared rootD38/node106, global phases, full body/actor lifetimes, cinematics,
  five enemy AI types and mission/results remain open. No normal deployment.
- Add12 behavior tests;875 related and33 server checks pass, with Ruff/diff.
  Passive VM storage covers35 State models. Normal inputs and unrelated working
  changes are preserved. See SHARED_VARIABLE_STATE.txt. Publication helper missing;
  required synchronization cannot run and no GitHub push is performed.

#### Preserved entity script component definitions and controller hosting

- Retain complete entity/hero script components, including empty defaults,
  schemas, policy flags and graph dependencies through shared XML references.
  Distinguish unknown legacy/missing data, known absence and existing components.
  Reject ambiguous ownership, conflicting records and unsupported definitions.
- Add SceneHost.add_entity_scripts for already-created entities in its initial
  catalog, using existing strict startup/override/scheduling and owned cleanup.
  Unknown data cannot publish an empty substitute. Preserve sealing and reject
  overrides/values on known absence. Add22 behavior tests;863 related and33 server
  tests pass, with Ruff/diff checks. No normal input or default Match policy change.
- Actual000E plus explicit mode0025/team0 root0F44 retains9D7BF987/node33 during
  controller startup. Its bound failed receiver still rejects0EC6/node22 after
  parameter41; failure is not treated as absence. A literal16-graph scan does
  not establish all native/dynamic message consumers. Full startup remains open.
- Real Match prepares146 placements, mode100B and one actual controller with148
  queues, retainingD38/node106 before controller execution and retiring bindings.
  The external bundle changes only000E component metadata. Native mode mounting,
  body/controller/actor lifetimes, services/phases/replication, cinematics, enemy
  AI and complete mission results remain unaccepted. No new client run or
  deployment. Preserve unrelated working changes. See ENTITY_SCRIPT_COMPONENTS.txt.
  Required publication helper missing; no GitHub push.

#### Native unkeyed array insertion and typed clear actions

- Restore strict4C3509FB append/insert/unique behavior and1C2CC6D5 fresh typed
  empty-array assignment. Preserve int-zero gaps, float32 index conversion,
  ordered providers, self-reference termination and normal clear notifications.
  Permissive player/body components retain their previous output-only policy.
- Verify880 original insertion comparisons and64 clear comparisons with declared
  storage/iterator/notification adapters.2 additional cases retain the explicit
  native-limit diagnostic gate. Keyed rows and linked insertion/checkpoints
  remain strict. Add25 behavior tests;825 related and33 server tests pass,
  with Ruff/diff checks.
- Actual0F45's isolated voice39->array40/41->voice35->clear42 chain completes
  with typed array1839 empty, no fault, queued events or voice registrations.
  Authored flags/plugs are unchanged. Source42 is uninitialized and backend/
  clock responses remain explicit fixture inputs; full startup/audio is open.
- The separate helper still stops at controller-message component/node22 before
  voice polling. Shared Match retainsD38/node106 and retires147 queues. Complete
  actor/services/replication/phases, cinematics, enemy AI and mission results
  remain unaccepted. No new original-client run or deployment. Normal inputs
  and unrelated working changes are preserved. See ARRAY_ACTIONS.txt.
  Required publication helper missing; no GitHub push.

#### Shared voice stimulus lifecycle and separate polling

- Implement40E05F6B shared begin/poll/timer/failure callbacks behind explicit
  component voice contexts, global clocks and backend services. Preserve delay,
  target deduplication, failure timeout, retries, float32 duration conversion,
  part queries and custom output plugs. Ordinary ticking does not poll voice.
  Unknown consumers remain strict; permissive spawn-bark policy stays passive.
- Verify973 original-instruction cases and both constructors with declared
  adapters. Ten scalar caches enter passive VM storage across34 concrete State
  models. Contexts detach/retire on end, unbind and failure; stale component
  faults preserve replacement services. Add24 behavior tests;800 related and33
  server tests pass, with Ruff/diff checks.
- Actual0F45/node48 now begins voice node39 and executes0EC6 parameter array41
  before the controller-message component/node22 stop. A separate actual voice
  State fixture uses explicit backend responses, keeps authored plugs, finishes
  and retains4C3509FB/node40. Actualnode39 has both client/server-only flags false;
  remote index-1 does not classify it server-only. Full startup remains open.
- Shared Match still retainsD38/node106 and retires147 queues. Complete native
  poll phases, real audio/submission services, replication/readiness, cinematics,
  enemy AI and full mission results remain unaccepted. No new original-client
  run or deployment. Normal inputs and unrelated working changes are preserved.
  See VOICE_STIMULUS_STATE.txt. Publication helper missing; no GitHub push.

#### Component PlayScript queues and transient graph lifetimes

- Route authored requests to actual scene components through explicit resource
  providers and owned queues. Preserve skip/replace/reuse order, immediate and
  reverse flush, resource/startup waits, native1500 boundary and real queued
  schema/initialization/start bindings. Reentrancy, active self replacement and
  lost ready namespaces remain strict boundaries. Normal host policy is unchanged.
- Verify277 original submit/flush cases, including reverse batches, and2688
  automatic-lifetime cases with declared adapters. Request byte0 sets Instance318
  bit11's automatic retirement policy. Events, enabled entries, frame age and
  active States govern retirement; passive VM storage records its three fields.
- Actual0F45/node48 now creates0EC6 through its installed queue and queues array17
  for variable41. The caller's following path retains strict40E05F6B/node39 before
  helper update. Separate isolated service submission assigns array41 and stops
  at controller-message component/node22. No manual loaded-core handoff is used.
  Fixture body/controller/input/resource services do not establish full startup.
- Real in-memory Match configures and retires147 queues, retaining rootD38/node106.
  Failure, leave and stop cancel pending work. Fix stale source failure clearing
  replacement engine services; revalidate identity around request callbacks.
  Add25 behavior tests;770 related and33 server tests pass, with Ruff/diff.
- Full allocator/loader/physical deletion, native phases, actor/body/controller
  lifetimes, live replication/readiness, cinematics, enemy AI and mission results
  remain open. No new client run, deployment or full mission acceptance. Normal
  inputs and unrelated working changes are preserved. See PLAY_SCRIPT_QUEUE.txt.
  Publication helper missing; no GitHub push.

#### Native PlayScript source and entity-instance context

- Derive live SceneWorld entity-instance caller/owner from its actual component
  and inherited instigator from native builtin001B/+234 cache semantics. Verify
  the own entity-instance getter table; detached/stopped sources fail lifecycle
  checks before or after effective-value callbacks.
- New loaded-core allocations accept an explicit instigator, seed typed001B
  before defaults and retain native zero's owner fallback. Start-entry caller
  bindings stay separate. Skip/reuse retain the existing source. Passive VM
  storage includes the uint32 source cache without running its getter.
- Compare 294 original getter/setter cases, seven allocation-source branches
  and seven owner-identity cases with declared storage/owner adapters. Add 13
  behavior tests; 745 related and 33 server tests pass, with Ruff/diff.
- Actual0F45/node48 derives its request context through the bound component.
  An explicit0EC6 loaded-core handoff sets001B and array variable41, then retains
  strict message-target component/node22. Automatic submission still stops before
  success. Body/controller bindings, allocation source and input17 are fixtures;
  full body/controller startup, helper execution and transport are unaccepted.
- Real shared Match remains147 startup preparations and strict100B/D38/node106.
  Native allocator/loader/flags, dynamic actors, full services/replication,
  cinematics, enemy AI and mission results remain open. No new client run or
  deployment. Normal inputs and unrelated working changes are preserved.
  See PLAY_SOURCE_CONTEXT.txt. Publication helper missing; no GitHub push.

#### Initial Match-owned shared scene scripts

- Add an explicit GameServer/Match scene factory for the initial mode/placed
  component catalog. Bind all components before startup and share live foreign
  variable slots, effective links, dependency notifications and queued messages.
  Retirement removes both dependency endpoints. Failed live mode components
  cannot fall back to immutable initial values. Unknown strict message transport
  or receiver components stop execution before the following success plug.
- Match checks map, mode, clock and actual server creates after collision
  readiness. It owns ordinary frames, terminal failure and last-player cleanup;
  server stop also closes owned hosts. Duplicate frames are idempotent and gaps
  require a new lifecycle. Prepared entrance readiness stays blocked pending live
  scene replication. Shared-runtime stored export is explicitly unsupported.
- A real in-memory GameServer probe prepares 146 placed components plus mode
  root 100B in the explicit 371-create research catalog. It retains strict
  D38D0035/node106/frame0, ends the Match and retires all bindings. Later
  components do not run after root failure. Collision is an explicit fixture.
- Add 27 behavior tests; 732 related and 33 server tests pass, with Ruff/diff.
  Preserve a prior server result invalidated by a concurrent source edit;
  authoritative final runs use fixed source. Independent component counts
  remain 45 completed first frames and 78 strict stops, not shared acceptance.
- Initial clock/order is explicit owner policy. Native scene phases, dynamic
  actors, complete services/replication, cinematics, enemy AI, extraction and
  results remain open. No new client run, deployment or full mission acceptance.
  Normal inputs and unrelated working changes are preserved. See SCENE_SCRIPT_HOST.txt.
  Publication helper missing; no GitHub push.

#### Placed data-flow mapping and typed provider callbacks

- Implement native23A661BD ordinary begin/cleanup/dependency and its separate
  typed answer provider with explicit component47 registry/counter/position
  services. Preserve cache-before-register, remove-before-clear, target Handle
  tags, unchanged-GUID target refresh and missing-namespace status4 behavior.
- Own factory/vtables and2070 original State/provider comparisons pass, with
  declared engine adapters. Twelve original A82CD4B2 literal cases verify typed
  unkeyed DataFlow assets including zero; keyed availability remains explicit.
- Two actual0E61 components now pass State allocation and reach the later strict
  action0F647E55/node13 before mapping activation. Separate authored-node fixtures
  verify061D global mapping registration/removal, float answer1 and four38/37-bit
  codec checks. Full component first frames are not accepted by these fixtures.
- Add19 behavior tests;668 related and15 server checks pass, with Ruff/diff.
  Passive VM storage covers33 concrete State classes. Scene contexts are bound
  to existing entities and revoked on retirement/failure.
- The unchanged scene still completes45/123 nonempty first frames with78 strict
  stops:66 control contexts,3 alias components,1 model-look scope,3 action0F647E55
  and5 State9D7BF987. Full100B remainsD38/node106. No unknown-service shortcut.
  Complete data-flow services, production hosting/lifetimes, story/cinematics,
  enemy AI and results remain open. No new client run or deployment. Normal
  inputs and unrelated working changes are preserved. See DATA_FLOW_MAPPING.txt.
  Publication helper missing; no GitHub push.

#### Original-client model-look scope and restoration sample

- Verify actual144E/raw11 in two isolated Story/Normal/Reaper matches, sending
  all authored remote States with no source override. Eight phase frames are
  ACKed after create ACKs and two streams retire. Eight accepted native captures
  verify28 transmitted variable values/tags and three on/off cycles.
- Observe native component47's specialized VM/scope helper registering and
  dispatching the ModelLook interface. State caches/flags, component4's authored
  look override/restoration and the engine look stack agree. Fresh native entity,
  instance, State and target identities reset counters in the second match.
- Correct the inspector's identity association: nativeEntity+AC differs from
  networkEntity+B0. Preserve17 earlier captures whose model/scope fields had
  already settled; no activation frame is resent or pending timing inferred.
- Five successive codec checks and36 focused State/codec/statescript tests
  pass. Prior649 related+15 server checks cover unchanged production code.
  Client closes normally; owned isolated servers stop and release ports.
- Accept this exact native scope/model transition sample with declared server
  services and diagnostic off. Visible appearance, complete engine services,
  phase/clock mapping, production hosting/lifetimes, rootD38, story/cinematics,
  enemy AI and results remain open. Normal inputs and unrelated working changes
  are preserved; no deployment. See MODEL_LOOK_STATE.txt.
  Publication helper missing; no GitHub push.

#### Placed model-look scope and tick callbacks

- Implement native7D71FDF3 scope enter/exit and tick with explicit namespace,
  target policy, global entity lookup, capability and model consumers. Preserve
  cache commits before writes, failed apply, old-target gates, queued abort and
  exit bit6 suppression. Ordinary begin/cleanup/dependency hooks remain passive.
- Verify the class's own factory/vtables and compare4320 original callback cases,
  with explicit engine adapters. Twelve literal cases confirm typed unkeyed
  ModelLook resources. Nonzero-key availability and complete engine services
  remain open. The explicit ForwardHost accepts the verified null+18 interface.
- Actual144E/node26 completes authored frame0 and requests look09800000000080D0
  apply/removal using declared host/model services, without a source override.
  Two187/186-bit on/diagnostic-off codec checks preserve all remote States/values.
  The unchanged strict scene still completes45/123 nonempty first frames with78
  stops; this sample now requires scope registration instead of unknown State code.
- Add19 behavior tests;649 related and15 server checks pass, with Ruff/diff.
  Passive VM storage includes both caches and covers32 concrete State classes.
  Context lifetimes are bound to existing entities and revoked on retirement.
- Root100B remains strictD38D0035/node106. Normal inputs and unrelated working
  changes are preserved. No new original-client acceptance or deployment.
  Rendered model changes, production hosting/lifetimes, full story/cinematics,
  five enemy AI types and results remain open. See MODEL_LOOK_STATE.txt.
  Publication helper missing; no GitHub push.

#### Original-client animation-alias request and selection samples

- Verify all three actual 0D32 alias States in two consecutive original-build
  Story/Normal/Reaper matches. Initial frames omit source001B; native tag10/self
  is observed before each connection's activation. Other active States remain
  outside this sample. Server services and diagnostic aborts are explicit.
- All 24 phase frames are ACKed after create ACKs; six streams retire on leave.
  Eight accepted captures cover 24 native subject samples and 348 transmitted
  variable values/tags. They verify lazy State allocation, handle retention,
  request rows/counters and current-alias selection/restoration. Fresh native
  entities and instances restart counters in the second match.
- Preserve two additional early off captures with cleanup complete but current
  selection still pending; later reads settle. Transport ACK does not establish
  engine completion. No engine phase mapping or latency bound is inferred.
- Fifteen successive codec checks and 34 focused alias/codec/statescript tests
  pass. The preceding 630 related and 15 server checks cover unchanged production
  code; documentation diff checks pass. Client closes normally, owned servers
  stop, and normal runtime inputs and unrelated working changes are preserved.
- Exact sample request/selection is accepted. Visual animation playback, native
  true-mode timing, complete allocator/services, production hosting/lifetimes,
  rootD38, story/cinematics, enemy AI and results remain open. No deployment.
  See ANIMATION_ALIAS_STATE.txt. Publication helper missing; no GitHub push.

#### Native placed animation-alias State

- Implement strictB1FA9C2A begin/cleanup with explicit component55 storage,
  allocation and notification services. Preserve sampled/wrapping handles,
  failed allocation, reverse removal and last/current notification gates.
  True mode notifies then queues ABORT; successful removal retains the handle.
- Verify the class's own factory/vtable and execute966 native State/registry
  comparisons, including original request instructions with explicit event/clock
  adapters. Sixteen native literal comparisons verify typed AnimAlias resources,
  including zero. Keyed availability and complete engine playback remain open.
- Three actual0D32 components complete frame0 with declared animation service
  fixtures; six authored-on/diagnostic-off codec round trips preserve all remote
  States and configured variables. No engine selection/playback is simulated.
  The unchanged strict scene still completes45/123 first frames, with78 stops;
  three now require actual animation components instead of unknown State code.
- Add17 behavior checks;630 related and15 server snapshot/research-injection
  tests pass, with Ruff/diff checks. Read-only VM storage adds the State handle
  and covers31 concrete State classes. Permissive body policy remains passive.
- Normal inputs and unrelated working changes are preserved. No new original-
  client acceptance or deployment for this State. Production host/lifetimes,
  rootD38, full story/cinematics, five enemy AI types and results remain open.
  See ANIMATION_ALIAS_STATE.txt. Publication helper missing; no GitHub push.

#### Original-client active entity-control sample

- Two authorized isolated Story/Normal/Reaper matches verify actual120E raw
  State2 with explicit observed source binding and declared server services.
  Eight phase frames are ACKed after create ACKs; both streams retire on leave.
  Diagnostic abort frames cover three on/off cycles, including a fresh match.
- Read-only native inspection confirms State identity/caches and repeatable
  State/model flag changes with restoration. Runtime component1/model250 exist
  despite no explicit serialized model component. Correct the first inspector's
  active-mask annotation from preserved raw bytes/native bit0 instructions.
- Five codec round trips, eight native comparisons and the transport/lifetime
  aggregate pass. All39 focused State/codec/transport tests pass with external
  runtime configured; the initial invocation omitted that setting and failed.
  The earlier613+15 checks remain applicable to unchanged production code;
  documentation diff checks pass. Client closes normally; owned servers stop.
- Normal runtime and unrelated working changes are preserved; no deployment.
  Exact sample/native model transition is accepted. Complete engine services,
  allocator/host/lifetimes, rootD38, story/cinematics/enemy AI/results remain open.
  See ENTITY_CONTROL_STATE.txt. Publication helper missing; no GitHub push.

#### Native placed entity-control State rules

- Implement strict33A46033 cache/type-list lifecycle, ordered rule aggregation
  and guarded engine dispatch. Retain capability/query inputs across callbacks.
  Require explicit engine services; unknown context/consumers still fault.
  Bind contexts to actual entities and revoke dependent bindings on retirement.
- Original instructions match4514 rule,448 cache and512 dispatch cases with
  declared pointer/config/spatial/engine adapters; eight further native cases
  inspect recursive model-bit updates. See ENTITY_CONTROL_STATE.txt for scope.
- Actual120E/node9 (raw State2, remote1) completes frame0 with declared service
  fixtures, requests entity/model changes and passes a73-bit active-state codec
  round trip. Engine effects and new original-client activation remain unaccepted.
- Add22 behavior checks, including sampled-input regressions and retirement;
  pass613 related and15 server checks, Ruff/diff. VM storage includes seven
  cached fields; wire formats and permissive body policy remain unchanged.
- All146 selected components configure; the strict actual-scene first-frame
  probe still completes45/123 nonempty components. Sixty-six stop on missing entity-control
  context;12 retain other State/action faults. No absent-context shortcut,
  deployment or full mission/cinematic/enemy-AI/results acceptance. RootD38
  stays strict. Publication helper missing; no GitHub push.

#### Typed literal configs for placed script startup

- Evaluate unkeyed VoiceStimulus, Animation, Hero, entityDef and SkinTheme as
  typed resource references; preserve signed32 TeamIndex. Nonzero resource keys
  still delegate availability to context and fault in the strict base world.
- Original factory/vtable links and evaluator/setter instructions match3096
  scalar cases without executed service stubs. Availability services and owning
  destination disposal remain outside this scope. See CONFIG_EVALUATION.txt.
- All146 selected components now configure in the unchanged isolated371-create
  catalog:23 empty,123 nonempty,124 graphs and542 queued writes. Independent
  first frames complete45/123 nonempty components;78 retain strict State/action
  stops. Full root100B still stops at D38D0035/action106.
- Add six behavior checks;591 related and15 server snapshot/research-injection
  checks pass, with Ruff/diff checks. Normal inputs unchanged; no new client
  acceptance or deployment for this code change. The preceding two-sample client
  acceptance covers frozen graph baselines only. Mission hosting, cinematics,
  enemy AI/results remain open. Publication helper missing; no GitHub push.

#### Two actual placed graph baseline samples

- An authorized isolated original-client session completes two consecutive
  Story/Normal Rialto entries as Reaper and settled-menu returns. Actual0F65 and
  120E descriptors and frozen schema values are queued after entity create ACKs;
  both graph streams are acknowledged and retired on leave in each connection.
- Read-only native inspection in both matches confirms the two exact graph/ID1
  instances and all eight authored values/type tags. Native builtin sources also
  match owners, without deriving the server allocator. Two offline codec round
  trips, both native comparisons and the transport/lifetime aggregate pass.
- Client closes normally; isolated server stops and releases ports. Normal
  runtime inputs unchanged; candidate not deployed. Production code remains
  a8234f4 with its585+15 regression results. Documentation diff checks pass.
- Scope is two frozen baselines with remote States off and no authored server
  execution. Match hosting, live State replication, full entity lifetimes,
  rootD38, complete story/cinematics/enemy AI/results remain open. Publication
  helper missing; no GitHub push.

#### Explicit placed component graph startup

- Add an owner-selected starter for fresh components and loaded graphs. Queue
  public/definition values, first-match instance overrides, then additional
  graphs. Prepare all pending graphs at the first update clock before due events.
  Keep manual init=False inert and discard pending work on destroy/failure.
- Match108 original schema/evaluation cases and36 original initialization cases
  with declared allocator/resource/role/event-storage adapters. Full native
  allocation, source bindings, async resources and Match policy remain external.
- Strict actual-scene probing with an explicit isolated371-create catalog:
  137/146 components configure;114 nonempty components create114 graphs and432
  queued writes. Nine unknown configs stop startup. One frame completes43/114
  configured nonempty components;71 stop on four unknown State classes.
- Add19 behavior checks and a read-only pending-snapshot check; pass585 related
  and15 server snapshot/research-injection checks, Ruff and diff checks. VM
  storage includes initialization_pending; wire formats unchanged. Normal runtime
  inputs unchanged. No new client/replication acceptance or deployment; rootD38,
  full story/cinematics/enemy AI/results remain open. Publication helper missing.

#### Rialto placed script creation and initialization boundary

- Identify that the required-loading create list omits every nonempty placed
  script component: 123 components / 124 definition graphs are unbound. The
  twelve bound script components have empty initial graph lists.
- Ninety original executable cases verify definition graph creation, first-match
  instance overrides, additional graphs and the once-only guard, with explicit
  engine/allocation/evaluation adapters. Empty overrides preserve defaults.
- An authorized isolated client loaded a 134-extra-create candidate, entered
  Rialto as Reaper, returned to a settled menu and closed normally. Two sampled
  entities have the expected native component47/owner, but zero graph instances.
  No placed graph descriptors/frames were sent; script execution is unaccepted.
- Document the missing creation/graph-host boundary and its remaining work.
  Normal runtime inputs unchanged; candidate not promoted. Documentation diff
  checks pass; production code remains the 565+15-tested 428fd13 version.
  Full mission, cinematics, AI and rootD38 remain open. Publication helper missing.

#### Ordinary auxiliary scopes before deferred notifications

- Add an explicit ForwardHost frame runner that processes all VM due times,
  drains auxiliary history once, then notifies ForCode channel1 once. Edges
  created by that notification wait for the next ordinary auxiliary phase.
  Preserve the manual/legacy APIs and explicit native clock ownership.
- Original D0D350/1B8C910 place +48/+58 inside ordinary +50, before channel1.
  Thirty native executable cases verify bounded ordering/clock writes; six
  two-frame comparisons execute native history writes from the deferred boundary
  and match the production runner's delayed begin/end scope callbacks.
- Eleven behavior checks cover actual ForCode notifications, authored timers,
  queued/direct edges, lifetime, both failure phases and a shared work budget.
  Actual0F45->0EC6 starts through the runner and reaches frame500 with supplied
  services/clocks, effect creation/retirement and three States still active.
- Passed565 related checks,15 server snapshot/research-injection checks, Ruff
  and diff checks. No new persistent VM fields or wire schema. Full100B remains
  D38D0035/node106; full clock/phase mapping, Match hosting, engine consumers,
  complete story/cinematics/enemy AI remain unaccepted. No deployment/new client;
  required publication helper remains missing.

#### Normal-forward auxiliary scope history

- Add an explicitly selected per-Component ForwardHost. Record native +100/+118
  history before active-bit changes, then dispatch pending parity at the owner's
  explicit frame/phase boundary. Preserve manual Registry and knownNone policies;
  unknown frame, clock rewind and undecoded self-unregister remain strict gates.
- Preserve first-edge snapshots, stored frame/payload, cold registration,
  live pending cleanup/swap removal and callback mutations. Bound repeated scans
  to the VM work budget; terminal teardown/failure discards local history without
  more authored callbacks. No State storage fields or wire schema are added.
- Original writer/wrapper/drain/unregister instructions match the production host
  in 386 cases, including 26 callback-mutation cases, with explicit adapters.
  Correct the earlier +220 inference: A0A2E0 queries; A087E0 marks history dirty.
- Actual 0F45 -> 0EC6 reaches frame500 using the production host, with no injected
  interface callbacks or VM transition wrappers. Its descriptor is created at
  frame0 and retired at frame46; states10/15/16 remain active at frame500.
  Clock/service inputs and the post-update drain boundary are still supplied.
- Passed 554 related checks, 15 server snapshot/research-injection checks,
  Ruff and diff checks. Full100B remains D38D0035/node106. Match hosting, native
  phase placement, rollback, engine consumers, cinematics and enemy AI remain
  unaccepted. No deployment/new client; required publication helper is missing.

#### Auxiliary effect state callbacks and routes

- Register 582E0D5F with explicit scope enter, refresh, matching observer and
  non-orientation exit callbacks. Native owner/context, component-43 targets,
  instance flags and global fallback lists are declared inputs. Unknown services
  remain strict; begin/end/tick do not invent host dispatch or reconstruction.
- Bind descriptors before initial evaluation and discard their local effects on
  fault, object or entity retirement. Preserve unaffected sources in shared lists
  and reject stale instance callbacks. Passive VM storage covers 29 State models.
  Live SceneWorld/effect storage and native orientation cleanup remain unsupported.
- Original routing/callback instructions match 416 cases with 156 allocations
  and matching retirements, using explicit lookup/allocator/constructor adapters.
- Actual 0F45 -> 0EC6 now passes entry and reaches frame 500 with supplied services
  and clock mapping, draining its 750/1500/2250ms timers. No interface dispatch is
  injected into that path; three states remain active. A separate actual node4
  test explicitly enters, refreshes and retires its concrete effect State.
- Passed 533 related runtime/expression/VM/body/bot/entrance/replication/replay
  checks, 15 server snapshot/research-injection checks, Ruff and diff checks.
  Full 100B remains D38D0035/node106. Native dispatch/history, engine consumers,
  complete story/cinematics/enemy AI remain unaccepted. No deployment/new client.
  Required publication helper remains missing.

#### Auxiliary effect list ownership and initialization

- Add explicit effect descriptors and native serial-sorted list membership.
  Retirement clears a live bit while retaining the entry and observer; it
  does not imply deletion, callback dispatch or consumer completion. Preserve
  uint32 wrap and unsigned ordering; unresolved serial ties fail before mutation.
- Add initial authored writes before parameter refresh. F8/FC keep the first
  scalar evaluation while F4 can take a separately evaluated second value.
- Original allocation/reference/sort/retire instructions agree on192 allocation
  and76 retirement operations; initialization/refresh/casts agree on192 cases
  and7488 field comparisons. Allocator/constructor/engine inputs are adapters.
- Establish specialized component262C010 from its constructor, with non-null
  scope registration/removal slots. Seventeen original cold register/removal
  cases confirm append/swap removal. Pending-history dispatch remains open.
- Actual0EC6/node4 builds an isolated descriptor with supplied route inputs,
  then retains it after retirement. No authored VM State or engine object is
  constructed. Helper remains582E0D5F/node4; full100B remainsD38D0035/node106.
- Passed513 related runtime/expression/VM/body/bot/entrance/replication/replay
  checks,15 server snapshot/research-injection checks, Ruff and diff checks.
  Mission/cinematics/enemy AI remain unaccepted. No deployment/new client.
  Required publication helper is still missing.

#### Auxiliary effect parameter updates

- Add 582E0D5F's isolated existing-effect parameter core: native f32 defaults,
  scalar/asset/vector casts, angle conversion, MAXSS edges and ordered entity
  list replacement. Pass the calling State through config iterator reads so
  dynamic dependencies retain watcher and shared VM work-budget behavior.
- Original x64 parameter instructions/casts match 192 cases and 6,336 field
  comparisons with explicit engine/config/iterator adapters. Another 144 native
  callback-gate cases establish pointer/presence/active-bit conditions, using
  stubbed creation/release/refresh bodies. Neither proves host trigger timing.
- Actual 0EC6/node4 parameters independently resolve to 0/0.75/5/0. Creation,
  target routing, consumers, native +88 phase and reconciliation remain open;
  the state remains unsupported. Helper entry still stops at 582E0D5F/node4,
  full 100B at D38D0035/node106. No mission/cinematic/enemy AI acceptance.
- Passed 503 related runtime/expression/VM/body/bot/entrance/replication/replay
  checks, 15 server snapshot/research-injection checks, Ruff and diff checks.
  No deployment or new original-client session. Publication helper is missing.

#### Auxiliary subgraph interfaces

- Model BD02E168's enter/exit interface separately from ordinary state hooks.
  Register after insertion into the instance and release on object retirement,
  including never-begun states. Explicit calls share VM budgets and cancellation.
- SceneWorld requires an explicit per-entity registration service or known no
  service. Missing declarations stay strict errors. Ordinary begin/end do not
  invent interface dispatch. Retirement, ID reuse and failure clear stale calls.
- Isolated original x64 callbacks agree on 256 argument-preparation cases with
  explicit node/follow/exit library stubs. Native authoritative trigger timing
  is not derived. Client/library component registration slots are nullsubs;
  this is not silently made the server-host policy.
- Actual 0F45 -> 0EC6 with declared context now begins states0/2 and produces
  five numeric rows, then stops at 582E0D5F/node4. Three registered interfaces
  remain inactive; no interface dispatch was injected into the helper probe.
- Passed 489 runtime/expression/VM/body/bot/entrance/replication/replay checks,
  15 server snapshot/research-injection checks, Ruff and Git diff checks.
  Full 100B remains at D38D0035. Complete helper/host behavior, cinematics and
  enemy AI remain unaccepted. No deployment or new original-client session.
  The required publication helper remains missing.

#### Numeric property modifier records

- Implement the numeric component-31 subarray: native f32 priority ordering,
  in-place updates versus reinsertion, exclusive uint32 frame windows and six
  arithmetic operations. Preserve signed-zero and SSE unordered min/max rules.
- Support 316CFEF2's numeric rows on an explicitly declared SceneWorld backend
  and source clock. Scalar values retain native defaults on failure and watch
  their variables. Per-frame records use distinct identities and timed expiry.
  Typed/filter rows and undeclared components remain strict failures.
- Retire rows at cleanup, remove declarations on entity retirement and discard
  numeric effects when strict execution poisons the owning component. Store the
  state's per-frame flag; SceneWorld storage remains unsupported.
- Isolated original x64 emulation agrees on 3,030 arithmetic and 4,900 insertion
  cases. Direct activation of actual 0EC6 state2 resolves its five rows and
  retires them at the supplied frame. Source clocks are explicit, not derived.
- Actual 0F45 -> 0EC6 entry execution next stops at BD02E168/node33 before
  queued states0/2 begin. Full 100B stays at D38D0035. No full helper, mission,
  cinematics or enemy AI acceptance; no candidate deployment or new client run.
- Passed 476 runtime/expression/VM/body/bot/entrance/replication/replay checks,
  15 server snapshot/research-injection checks, Ruff and Git diff checks. Property
  names/bases, native clocks, collection, rollback, gameplay consumers and mission
  hosting remain open. The required publication helper is still missing.

#### Registered state lifecycle and successor links

- Implement 9028E035's authoritative per-type component registry, in begin
  order across graph instances. Clean up after class end hooks and before
  authored end plugs; preserve order on removal and clear failed VM membership.
- Native +1C8 names the successor. Skip server-only successors and retain
  explicit links in owner delta and remote full/delta frames using the linked
  graph's raw state/remote indexes and widths. Reject unknown link metadata.
- Read-only VM storage now includes the registry and concrete state type,
  without invoking payload callbacks. SceneWorld storage stays unsupported.
- Actual 0F45 -> 0EC6 retains parameter (17,), constructs state 0 and queues
  its begin. Next is 316CFEF2/node2, before that begin dispatches. Lifecycle and
  codec tests do not establish helper completion or native gameplay acceptance.
- Preserve standalone World.native queries without an Instance; real strict
  instances still reject unknown services. This fixes two existing mode tests
  found by expanding the regression group.
- Passed 462 runtime/expression/VM/body/bot/entrance/replication/replay checks,
  15 server snapshot/research-injection checks, Ruff and Git diff checks.
  Full 100B still stops at D38D0035. Prediction/link reconciliation, mission
  host/routing, cinematics and enemy AI remain open. No candidate deployment or
  new original-client session. Publication helper remains missing.

#### Primary possessor entity queries

- Implement DB742151 using an explicitly known SceneWorld possession catalog:
  direct component 44 first, then reverse primary-possession lookup. Return a
  typed invalid Entity for absent results. Keep unknown catalog availability
  distinct and clean both ends of relations before an entity ID is reused.
- Evaluate the input through native scalar +20, including first-config failure.
  Preserve strict failures for unknown services. Correct the swapped entity/AI
  predicate comments in the legacy driver's trusted-query list.
- An authorized original client entered Rialto Story Normal as Reaper, switched
  to Genji, left and closed normally. Read-only component/registry observations
  confirm the controller and old/new body relationships. This researches native
  semantics on the accepted entrance service, not candidate mission behavior.
- Actual 0F45 -> 0EC6 passes the query and stops next at state 9028E035. Actual
  121D node 5 -> 119F resolves its target controller. Context/catalog/handoff
  remain explicit. Full 100B startup still stops at D38D0035.
- Passed 246 related runtime/expression/VM/bot/entrance/replication checks,
  15 server snapshot/research-injection checks, Ruff and Git diff checks. Mission
  host, component observers/routing, cinematics and enemy AI remain unaccepted.
  No candidate deployment is claimed. Publication still requires the missing
  work/sync_orpheus_publication.py helper.

#### Native PlayScript request construction

- Collect valid typed target entities in native order, retaining duplicates.
  Skip context/parameter services when targets are empty. Keep caller, owner
  and inherited instigator explicit; distinguish scalar source failure from
  successful null/nonentity values and retain the native caller fallback.
- Collect every request parameter as an array, including one-item and empty
  arrays. Retain ordered duplicate keys, allocation policy and the wire byte.
  World backends must provide context and submit real requests before output
  follows. Scene query bindings alone do not grant routing or transport.
- An authored 0F45 node 48 probe supplies caller variable 10334 = 17, constructs
  parameter (17,), and explicitly hands it to loaded 0EC6. Its start entry writes
  variable 41 = (17,) before stopping at DB742151. This verifies the request/core
  boundary, not automatic context derivation, target routing or running AI.
- Passed 237 related runtime/expression/VM/bot/entrance/replication checks and
  15 server snapshot/research-injection checks, Ruff and Git diff checks. Full
  100B startup remains at D38D0035. Mission host, component lifecycle, context,
  resource readiness, transport, cinematics and enemy AI remain unaccepted.
  No candidate deployment or new original-client acceptance is claimed.
  Publication still requires the missing work/sync_orpheus_publication.py helper.

#### Map entity identity and UUID queries

- Add an isolated SceneWorld query service using native client_id identities
  for mode-selected client placements and explicit existing server-create IDs.
  Keep definition/instance data separate. Bind and retire UUIDs explicitly;
  missing positions and unavailable foreign component variables stop strict
  callers. The service does not activate components or attach itself to Match.
- Preserve native EntityReference no-output failure without confusing it with
  successful null. Keep empty TargetTags typed as Asset(0). All 23 actual
  PlayScript resource configurations now resolve; queued public initialization
  succeeds for 121D (8 assignments), 1412 (8) and 119F (4).
- Native construction and an authorized original-client read-only probe agree
  on 10 waypoint identities. The client entered Story Normal as Reaper, left
  and closed normally. This verifies identities, not candidate mission behavior.
  The selected mode has 2,303 query bindings (2,066 client and 237 server).
- Passed 226 related runtime/expression/VM/bot/entrance/replication checks and
  15 server snapshot/research-injection checks (256.667 seconds), Ruff and Git
  diff checks. Full 100B startup still stops at D38D0035 node 106. Mission
  scheduling, component execution, cinematics and enemy AI remain unaccepted;
  no candidate deployment is claimed. Publication requires the missing
  work/sync_orpheus_publication.py helper.

#### Played resource selection and schema initialization

- Resolve primary/fallback PlayScript resources and ordered inline overrides
  with native low-key map replacement, bucket enumeration and growth. Keep
  empty ordinary graph resources typed. Distinguish collecting array values
  from the resource fallback's first-config evaluation, including failure.
- Queue callee public defaults, then caller-evaluated overrides before new
  instances' ordinary entries; retain reused-instance event order and separate
  start bindings. Failed defaults are skipped; failed inline overrides use int 0.
  Keep world routing, context, resource readiness and wire policy explicit.
- Passed 208 related runtime/expression/VM/alias/bot/entrance/replication checks,
  15 server snapshot/research-injection checks (253.208 seconds), Ruff and Git
  diff checks. 21 of 23 actual resource configurations resolve in isolation;
  two need EntityReference. Actual 121D node 5 -> 119F binds four supplied caller
  variables. World-dependent target schemas remain strict failures.
- Full 100B startup still stops at D38D0035. World instantiation, full story,
  cinematics and enemy AI remain unaccepted. No candidate deployment or new
  original-client acceptance claimed. Publication still needs the missing
  work/sync_orpheus_publication.py helper.

#### Loaded script invocation core

- Add the loaded-graph PlayScript core: skip/create/reuse/replace policies,
  ordered native parameter and source assignments, BB4AC733 start entries and
  one-shot entry suppression. Preserve pending assignments and disabled entries
  in read-only VM storage. Strict PlayScript actions now require an explicit
  world backend before following their output; legacy bodies remain passive.
- Passed 162 related runtime/expression/bot/entrance/replication/VM checks,
  15 server snapshot/research-injection checks, Ruff and Git diff checks. The
  authored 0F45 node 48 -> 0EC6 start-entry mapping receives a supplied value in
  variable 41 before stopping at unsupported STU_DB742151.
- World target/resource resolution, source-context derivation, schema overrides,
  asynchronous requests and native deferred deletion remain open. Full 100B
  initialization still stops at STU_D38D0035. No mission deployment or new
  original-client acceptance is claimed; cinematics, enemy AI and full story
  playthrough remain unaccepted. Publication requires the missing helper.

### 2026-11-07

- Fixed local startup of a DevReg client on a machine whose Battle.net registry
  retains the CN region: derive the asset region from installation tags and pass
  `--tank_Region=US` for RDEV data. Pass the selected text language as the audio
  language too, without changing the shared registry. Explicit region arguments
  and installations without recognized tags retain their existing behavior.
- Launcher regressions: 33 tests, Ruff and Git diff checks passed. An original
  build-104319 client logged into the local lobby after the region override;
  Practice Range and Soldier: 76 gameplay acceptance is still in progress.

#### Complete map component research inputs

- Add an external map-world exporter that correlates ordered ENTITY/XML inputs,
  exact transforms, immutable STU V1 component type hashes and full definition
  component maps. Retain nested map keys, component-local references and source
  hashes. Keep defaults and placed overrides separate; reject inconsistent or
  incomplete sources and output paths within the repository.
- Rialto exports 2,464 entities, 2,750 matching component instances and 186 full
  definitions with 454 components. The earlier independent transform audit agrees
  with all placed fields. Correct the older AI extractor's DUTS format comment:
  its +4 field is an instance count, not a version number.
- Passed 42 extraction checks, Ruff and Git diff checks. The export is research
  data, not an executable world. Mission services, full startup, cinematics and
  enemy AI remain unaccepted; no deployment or new client acceptance is claimed.
  Publication still requires the missing work/sync_orpheus_publication.py helper.

#### Empty resource evaluation and assignment

- Preserve the observed empty STU_7BD2CA19 evaluator's no-output failure:
  SetVar assigns int 0, while a ForCode read retains its current destination.
  Skip assignment when the SetVar target or value pointer is absent and retain
  its output-plug behavior. Successful null values still assign null. Nonempty
  resource keys and unknown native configs remain unsupported in strict mode.
- Passed 149 related expression/runtime/bot/entrance/replication/snapshot tests,
  Ruff and Git diff checks. The isolated authored 100B node 322 writes integer
  zero; full-root initialization advances to unsupported STU_D38D0035 node 106.
- A separately authorized original client entered Story Normal as Reaper, exposed
  the cached native evaluator for inspection, returned to the difficulty menu and
  closed normally. This researches config behavior on the accepted entrance
  server: the candidate is not deployed, and full story, cinematics and enemy AI
  remain unaccepted. The required publication helper remains unavailable.

#### Native mission value bindings

- Implement the verified zero-sync-flag ForCodeSynced path for strict mission
  execution: first-match live reads, native swap removal, begin/reentry/end
  ordering and immediate/deferred observer notification with callback identity
  deduplication. Preserve binding registries and pending notifications in read-only
  VM snapshots. Legacy player/bot bodies keep their passive default behavior.
- Passed 126 focused runtime/bot/entrance/replication/snapshot tests, 30 server
  snapshot/runtime checks, Ruff and Git diff checks. An isolated probe of authored
  100B node 158/state 49 reads updates and removes its native binding correctly.
- Full initialization remains closed at the next unsupported resource config;
  nonzero ForCode sync flags, the mission host, cinematics and enemy AI remain
  open. No new original-client mission acceptance or deployment is claimed.
  Publication still requires the absent work/sync_orpheus_publication.py helper.

#### Retribution mission dependency and execution diagnostics

- Include placed map script roots, graph order and component overrides in
  optional external graph extraction. Resolve DragonML IDs per component and
  require generated map inputs outside the repository. A local Rialto candidate
  retains 145 script placements and adds their 16-graph closure without new missing
  graphs; it has not replaced the accepted entrance runtime.
- Add optional strict runtime diagnostics for unmodelled nodes/states, missing
  plug/SubScript targets and unsupported base-world queries. Stop queued work on
  failure and preserve the policy/diagnostic in read-only VM snapshots. Existing
  body prediction keeps its permissive default. The real 100B startup now exposes
  its unimplemented ForCodeSynced state at node 158 instead of treating it as a
  generic state. Registered handlers are not proof of complete mission semantics.
- Passed 158 focused extraction/runtime/expression/bot/snapshot/fault tests and Ruff.
  Full story progression, native code bindings, cinematics and enemy AI remain
  open. No new client acceptance or mission deployment is claimed. Required
  publication synchronization remains unavailable while its helper is absent.

#### PVE entrance acceptance and local deployment

- All 47 Archives/Junkenstein cards passed original build-104319 client menu,
  map load, hero selection, actual-world entry and settled-menu return. This
  covers 24 Archives difficulty cards, nine Archives challenges and 14
  Junkenstein difficulty/challenge cards. The final client completed 39 cards
  consecutively and closed normally without reproducing earlier cleanup crashes.
- Tutorial passed five consecutive fixed-Soldier entry/return cycles, followed
  by Practice Range and normal closure. Both entrances also passed after local
  deployment, alongside Retribution All Heroes Normal in the same client.
- Promoted the two accepted external map/graph inputs with hashes and backups,
  restarted the normal local service, and enabled Archives and Halloween for
  existing profiles and the new-account template. The usual local launcher
  logged in and completed all three deployment smoke checks; the service remains
  available after normal client closure. Game assets and detailed evidence stay local.
- The implementation's 141 focused tests, Ruff and 47 independent offline frame
  checks passed. This acceptance covers entrances only: mission AI, objectives,
  challenge effects, Tutorial guidance and story hero restrictions remain open.
  Long-term stability and the complete causes of earlier crashes are unproven.
  GitHub synchronization remains blocked by the absent required publication helper.

#### Tutorial entry and world delivery on leave

- Route the native Training > Tutorial request to its authored solo red team,
  Tutorial map and fixed Soldier: 76 controller. Wait for controller creation ACK
  before body creation and possession; keep the shared hero picker closed.
- Stop sending queued, in-flight or newly produced world records once a client
  leaves. Preserve reliable message ordinals, retransmissions and packet ACKs,
  including when the leave packet is lost. Clock draining uses the same cleanup.
- Passed 141 focused tests, Ruff and Git diff checks. All 47 PVE card/map loading
  and controller frames still passed independent offline decoding.
- Eight activity cards and Practice Range have original-client entry/return
  evidence. The current Tutorial candidate completed five consecutive world and
  menu cycles in one original-client process, followed by Practice Range and
  normal client closure. Earlier candidates had intermittent cleanup crashes;
  this observation does not establish their complete cause or wider stability.
- The remaining 39 activity cards and normal-service deployment remain open.
  Tutorial guidance, mission AI and objective execution are outside this entry
  acceptance. Publication remains unavailable because the required
  work/sync_orpheus_publication.py helper is absent; assets and evidence stay local.

#### PVE controller and loading states

- Preserve the mode/team script associations in external graph bundles. Replicate
  Archives and Junkenstein controller wrappers with their authored SubScript
  parents, and keep the shared hero-selection assembly countdown.
- Recognize build 104319's native scripted-loading readiness state on the real
  mode graph. Support map-scoped configured mission graphs while retaining the
  primary mode root; unavailable or ambiguous readiness data stays closed.
- Passed 69 focused tests, Ruff and Git diff checks. Separate local inputs now
  contain 619 graphs, the Storm Rising mission binding and authored, ground-checked
  entrance markers on four PVE maps. All 47 card/map choices and their loading
  frames passed offline selection and independent decoding.
- In the separately authorized original-client session, Retribution All Heroes
  Normal and Legendary and Storm Rising All Heroes Normal entered their actual
  starting rooms with Soldier: 76 and returned to the difficulty menu. Junkenstein
  Normal entered the world but crashed after leaving; its return remains open.
  Other cards, Tutorial, Practice Range regression checks and normal-service
  deployment remain pending. Mission AI and objective execution are not covered.
- Publication was not run because the required work/sync_orpheus_publication.py
  helper is absent. Generated assets, captures, logs and runtime inputs stay outside Git.

#### PVE entry preparation

- Allow simultaneous, validated Archives and Halloween event groups so their 47 PVE difficulty and challenge cards can be offered together. Keep event updates atomic and deduplicate repeated groups.
- Include mode, controller and body script roots in the optional 0C5 graph export; retain missing graphs explicitly. Bound plug ownership traversal through non-node reference cycles without dropping alias paths.
- Passed 67 targeted tests (including an external-runtime event fixture), Ruff and Git diff checks. Local research prepared 581 graphs and authored spawn candidates for three previously spawnless PVE maps. These are prerequisites: scripted loading, deployment and original-client entry across all 47 cards remain unverified. No client was started or controlled.
- Publication was not run: this checkout lacks the AGENTS.md-required work/sync_orpheus_publication.py helper. Research assets and candidate runtime inputs remain outside the repository.

### 2026-11-05

#### Project setup

- Named the project ORPHEUS. Added architecture, local startup, and development instructions, plus persistent rules for Conventional Commits, review, and GitHub synchronization.
- Created `leafall903/ORPHEUS` with `main` as its default branch. The original local Git history retains the research material for development.

#### Baseline

- Integrated local login, lobby, match handoff, collision movement, statescript and encrypted UDP replication for build 104319.
- Added controlled input and packet replay, registered server state comparisons, and collision data readiness. Earlier offline real Practice Range evidence covers movement, bot damage, elimination, and respawn.
- Fixed bot creation ordering and latest health delivery after ACK, terminal script recovery on deliberate same-hero reselect, and the repeated self-reference of a Stack modifier.

#### Verification and acceptance

- The baseline at `5ce3414` passed 1086 Python tests. Ruff and Git diff checks passed.
- The manual test of the earlier `aeb2d57` copy still had gaps in animation and HUD, target feedback, names, kill feed, audio, void death, and hero skills. Complete Soldier: 76 and Practice Range client acceptance remains pending.

#### Fixed

- Retired a player's old health, hit history and respawn timer when the body is replaced or the player leaves. A second body now waits for its own death timer, even if an earlier body was replaced before its timer expired.
- Passed 55 targeted Python tests covering the two-death regression, body recovery, repeated switches and reentry, encrypted server replay, and bot notices. Ruff and Git diff checks passed. Client acceptance for the change is pending.

#### Repository checks

- Kept the CI relay compilation check and removed its artifact upload. Verified the workflow diff and checked that the build and regression steps remain in the workflow.

#### Combat fixes

- Swept the final fraction of projectile flight before expiry. Soldier: 76's Helix Rockets now detect impacts in the final part of their configured range and report the time they actually flew.
- Used the volley timestamp for hitscan notice attribution. Shots caught up after missing input report their own frames. Their aim, position, and target rewind still use the available command sample.
- Passed 36 targeted projectile, combat, command epoch, and timing tests. Client acceptance for the changes is pending.

#### Standalone server

- Added an external runtime directory for protocol tables, graph and map data, the lobby signing input, Battle.net descriptors, and prepared collision. The preparation tool copies the required files from a local research checkout and writes a SHA-256 manifest.
- Made server-only modes load collision caches without searching for a client installation. Startup reports missing runtime files before binding, and the map loader reports missing collision.
- Kept upstream notices and references, added the project contributor list, and documented the separate publication history and GitHub synchronization workflow.
- Passed 69 targeted Python tests, including lobby wire vectors and collision readiness, plus Ruff and Git diff checks. An isolated Windows deployment completed a signed lobby handshake and served the Battle.net WebSocket, dashboard, and UDP match. The Practice Range loaded its prepared collision and spawned 15 bots. Manual client acceptance is pending.
- Passed all 1091 Python tests for the standalone server change in the prepared development checkout.

#### GitHub synchronization

- Published the audited standalone server source on GitHub `main`. Verified the public branch head, the complete reachable object audit, and the clean checkout startup with external runtime data.
- Rehearsed the local synchronization command through history export, strict audit, fast-forward verification, and isolated startup. Documented the command for future tested commits.
- Configured the repository to credit new commits to `leafall903` using the GitHub noreply identity. Codex assistance is recorded in the `Assisted-by` trailer.

#### Biotic Field

- Replicated Soldier: 76's field skin theme to the caster and observers, including the Grillmaster theme. Shared the normal entity creation and movement encoder for the parented and world-space field records. The default field records retain their original wire bytes.
- Passed 72 targeted tests covering the theme, the caster's canister binding, observer placement, healing, expiry, and server replay. Ruff and Git diff checks passed. Client rendering and target-build canister placement are pending acceptance.

#### Statescript vectors

- Preserved the XYZ coordinates of vector constants in the build 104319 graph export. Biotic Field's launch and target-centre offsets now evaluate to their configured values in the shared interpreter. Lowercase coordinates remain supported.
- Passed 83 tests for expressions, abilities, body replication and graph extraction. Live behavior and the Biotic Field launch and collision path remain pending.

#### Match handoff

- Rejected UDP handshakes for expired or cancelled match seats immediately, even when the scheduler receives a packet before the tick that releases the seat. A valid handshake can still claim its seat until the deadline.
- Passed 93 tests covering the production scheduling loop, encrypted handoff, cancellation replay, matchmaking, and leaving. Broader scheduler replay and manual client acceptance remain pending.

#### Target list replication

- Encoded ordered entity and age entries supplied to the shared TrackTargets owner payload. Empty lists keep their existing wire representation.
- Passed 66 tests covering the client-derived codec, a Tactical Visor owner delta, body replication and server replay. Target selection, age calculation, authoritative aim and client acceptance remain pending.

#### Scheduler replay

- Ran finite UDP datagrams, timeouts and receive errors through the production game scheduler in memory. Replay checks clock reads, skipped ticks, socket calls, encrypted sends and ordered join and leave callbacks.
- Exercised controlled callback reentry using the existing seat cancellation and player removal methods. Invalid scripts and scheduler or callback failures reject the journal. Stored-state mode compares stopped boundaries around the loop.
- Passed 53 primary tests and the isolated snapshot regressions. A real 0688 Practice Range replay matched 74 receives and 26 encrypted sends, including Soldier: 76 spawn and a callback-driven seat cancellation. Live thread interleavings and manual client acceptance remain pending.

#### Collision fingerprint validation

- Compared derived collision cache entries directly before encoding the geometry fingerprint. The comparison retains exact types, finite numbers and signed zero checks.
- Passed 29 final collision fingerprint and tape tests. Ten A/B samples on a warmed 0688 world produced identical descriptors, with approximately 21% less median CPU time for the diagnostic fingerprint. Client acceptance remains pending.

#### Practice Range HUD initialization

- Enabled the initialized shared-variable state in the Practice Range HUD graph `20E4`, matching its entry in the 104319 graph. The owner frame size and PvP reference packet are unchanged.
- Passed 91 tests covering owner-frame decoding, selection, body replication, abilities and notices. Client HUD color, sprint animation and the full sprint presentation remain pending.

#### Predicted projectile timing

- Assigned predicted projectile leases and shot records to the statescript volley frame. A Biotic Field cast that finishes during a missed command window now confirms the scheduled canister ID when input resumes.
- Passed 38 projectile, combat, hitscan and ability regressions. The catch-up path still uses the available aiming and position sample. Canister placement and client prediction remain pending acceptance.

#### Match mode HUD initialization

- Started `0CB6 st21` in the match mode's initial and countdown frames, matching the shared-variable entry in the 104319 graph. Existing countdown values still decode from those frames.
- Passed 90 primary regressions and decoded the active mode HUD state from an encrypted 0688 Practice Range frame. A separate real-cache test decoded 47 controller full frames across 23 Soldier: 76 body lifecycles, including ten hero round trips and ten rejoins. HUD rendering and notices remain pending client acceptance.

#### Practice Range bot notice delivery

- Kept the old bot entity available to a connection until its combat notices, any earlier reliable messages, and its last health update are acknowledged. This covers a lost kill datagram, a gap before acknowledged notices, and terminal health sent in a separate datagram. The replacement bot can spawn independently.

- Bounded the old entity's lifetime by the existing transport silence budget of 625 server ticks. Passed 90 tests covering encrypted bot delivery, packet budgets, lifecycle changes, journal replay, and state snapshots. Ruff and Git diff checks passed. Client hit markers, overhead health bars, and elimination names remain pending acceptance.

#### Project-wide restoration checklist

- Reorganized the README around build-wide goals for heroes, maps, modes, online features, presentation, audio, and deployment. Listed completed server foundations separately within the open milestones and described the current Practice Range validation group.

- Added a development rule to mark milestones complete once their evidence and required client acceptance are recorded. Checked README links, checklist structure, and the Git diff.

#### Early player death events

- Marked recent client-only pulses after the first instance frame as fresh. The player death graph now sends the first pulse to the owner and observers when death occurs within the first 500 ms. The first-frame Tracer pulse and the expiry window retain their tested behavior.

- Passed 72 targeted tests covering pulse encoding, runtime, codecs, snapshots, and body replication. Ruff and Git diff checks passed. The original server's freshness policy and client kill feed rendering remain unverified.

#### Kill feed attribution

- Applied instance-variable exclusions from each script's own graph in owner and observer frames. This preserves the killer and critical-hit fields for the player death graph `01CF` when unrelated scripts exclude variables with the same IDs. The existing entity-level filtering stays in place.

- Passed 84 focused tests and decoded startup frames for all 32 hero definitions. Decoded the player death event with killer, critical flag, loadout, and an empty assist list. Also checked that a recreated Reaper child script keeps its own exclusions. The real-cache Practice Range replay passed three lifecycle and ammo checks. Assist attribution, the bot death path, and original-client rendering remain pending.

#### Additional entity graph extraction

- Added optional entity roots to the existing statescript extraction tool. Additional definitions and their referenced graphs go into a separate local bundle using the same parser as the hero graphs.

- Passed 15 extraction and graph analysis tests. A build 104319 extraction included eight additional entity definitions and 13 new graph records, with identical hero definitions and shared graphs. An isolated VM probe encoded and decoded the death pulse and attribution for six bot body definitions. Bot runtime activation and the client name lookup remain pending.

#### Training bot spawn and death statescript

- Loaded the optional bot definitions from the prepared graph bundle. The authoritative death stimulus now reaches the bot's own graph, including `0C18`, and shares the existing body frame encoder. A death in the same world tick as creation runs after the script's initial frame so its pulse can be delivered.

- Sent each connection the initial script after its entity create is acknowledged, then a resendable terminal frame after the initial script is acknowledged. Shooter and observers receive their own delivery sequence. Replacement bots can spawn while the old entity waits for acknowledgement, with the existing 625-tick retirement limit.

- Prepared initial bot scripts one per ready loading tick. Added a runtime preparation option for the separate local graph bundle.

- Passed 110 final targeted regressions, Ruff, and Git diff checks. With the original 0688 collision cache and extended 104319 graph data, two encrypted peers decoded identical death attribution, and a separate battle replay matched 101 controlled steps and 18 sends through a kill and respawn. The stored-state probe verified pending death delivery. Original-client name lookup, kill feed, and audio rendering remain pending.

#### Command clock handoff

- Applied each admissible command in order through the last frame whose two projectile lease windows fit in the wire format. At a fresh command beyond `FF7FFFFF`, or a forward serial wrap, the old link now uses the existing reliable leave flow. ACKs and FIN remain available during the leave grace period.

- Used the initialized body frame to filter stale or ambiguous first packets when the input queue has no frame yet. This keeps movement and the body script on the same input history.

- Passed the 99-test command and handoff group and the 117-test simulation group. All three encrypted handoff cases also passed with the original 0688 collision cache and extended 104319 graph bundle. A controlled replay of an unsafe first input before hero selection matched all nine sends. Ruff and Git diff checks passed. Original-client clock re-anchoring and the independent server-wide tick boundary remain unverified.

#### Shared game message recipients

- Routed each valid entity in a resolved target list through the existing local or world message path in list order. Single-target messages and the implicit self target retain their tested behavior.

- Passed 163 focused tests, including the `00BA` and `00BB` graph actions, script runtime, snapshots and replay. With the original 0688 collision cache, hero switches, rejoins and ammo checks passed, and a separate battle replay matched 101 steps through a bot kill and respawn. Production recipient selection and cross-entity delivery remain pending.

#### Global server clock rollover

- Checked the candidate server frame, including skipped ticks, in the common scheduler and replay entry point. Before the global clock reaches the projectile lease boundary, the server freezes old matches and drains their links within a fixed frame budget.

- Kept the original reliable message order, including leave retransmissions, while dropping stale world records from old links. Reserved handoffs can still authenticate and leave through the same protocol. Once those links, reservations and lobby callbacks finish, the next server clock starts from its initial frame with fresh handoffs.

- Kept waiting queue tickets and live Practice Range requests during the admission pause. Reopening retries the waiting rosters and Practice Range requests. A delayed Game Found callback checks that its reservation is still valid.

- Passed 158 targeted tests. The original 0688 collision and extended 104319 graph pack passed the encrypted mixed active and pending rollover, ten hero round trips, ten rejoins, and a 101-step combat replay. Ruff and Git diff checks passed. Original-client clock re-anchoring and the menu experience remain pending acceptance.

#### Timed bot death statescripts

- Advanced due events in the dead bot's original statescript up to its respawn deadline. The immediate `0C18` attribution and the `0C17` pulse from the graph's 50 ms wait each retain their own frame, including when the server skips ticks.
- Sent each delta after the receiver acknowledged its preceding frame. Lost frames can be resent in order, the old body remains available while delivery is pending, and late observers receive only the baseline for that death.
- Passed 82 focused tests, Ruff, and Git diff checks. The original 0688 collision cache and extended 104319 graphs passed the two-peer encrypted death sequence, a stored-state probe with two pending death frames, three Practice Range lifecycle and ammo tests, and the 101-step combat replay.
- The production audience query, victim name lookup, and original-client kill feed and audio remain pending. The audio listener list was verified on the wire with a controlled input.

#### Player death with idle input

- Dispatched the authoritative player death event as soon as combat registers it. Observers now receive the kill feed pulse and its attribution even when the victim stops sending commands. The victim's command frame stays at the last processed input.
- Passed 89 focused tests, Ruff, and Git diff checks. In an encrypted test using the original 0688 collision cache, the observer decoded the death pulse, killer, critical flag, and loadout at the next send while the victim sent ACKs only. The three Practice Range lifecycle and ammo tests and the timed bot death wire probe also passed.
- Original-client presentation, bot name lookup, and native multikill event production and eligibility remain pending.

#### Directed messages between player bodies

- Routed explicitly addressed statescript messages between current player bodies in the same match. Dispatch uses a bounded FIFO before observer snapshots, preserves the recipient's command clock, and drops entries whose body lifetime ended. Messages emitted during dispatch enter the next batch.
- Verified that killing a Soldier: 76 who is using Tactical Visor delivers `064A.025` to the killer's `0C7D` instance, including the numeric and text-reference fields. A retired body or a body in a different match cannot receive the queued message.
- Passed 119 gameplay and transport tests, 55 storage and replay tests, Ruff, and Git diff checks. An encrypted rifle kill replay matched 55 roots and eight sends. A separate 0688 probe with the extended build 104319 graph bundle verified that pending deliveries affect the registered match state.
- Native scoring, Play of the Game, and original-client presentation remain pending. NPC, controller and mode entity recipients still require their own lifecycle and query evidence.

#### Score event data extraction

- Added a local export for the target build's `003F.054` event labels and score scalers. It reuses the DragonML reader, preserves ordered aliases and resource references, and records the source hash. The generated catalog is kept outside the repository.
- Verified that the existing `064A.025` receiver's `2041.01C` event resolves to the localized Ultimate Shutdown label. The original client graph has a separate award presentation entry. Its transport binding, natural On Fire thresholds, decay and credit rules remain pending.
- Passed 97 focused tests, Ruff, and Git diff checks. Two exports of the original build 104319 file produced identical bytes with 23 labels and 20 scalers. The existing scoreboard export also passed a separate CLI fixture.

#### Initial mode entity variables

- Added an optional local graph bundle section for the typed initial variables in build 104319 mode assets. Statescripts can read the explicit values from the mode entity by its GUID, independently of schema defaults. Bundles without the section retain their previous lookup behavior.
- Verified 25 mode records and 21 explicit values. With original Hanamura and Practice Range collision data, the isolated `0BA4` objective branch counted two events in modes `0014` and `0067`. The same branch saw an unset member in mode `0018`. Normal objective script activation, mode entity replication, and client acceptance remain pending.
- Passed the same 157 focused tests with each bundle format, plus Ruff and Git diff checks. The new bundle passed 800 hero and mode VM boot and input checks, three original Practice Range lifecycle and ammo checks, and the encrypted bot death sequence. Synthetic bot fixtures are isolated from optional real NPC data.

#### Scripted bot health and Biotic Field

- Synchronized nonlethal damage and healing to the shared body health input for players and scripted bots. Kept the NPC death script's ordering for the terminal health change and death event.
- Fixed a failure that dropped Biotic Field from server tracking on its first heal of a scripted friendly bot. In the original 0688 map, an encrypted cast healed two injured bots from 205 to 225 health each. The encrypted stream contained both final health values and both destruction records from normal field expiry.
- Passed 101 focused tests with the extended 104319 runtime and repeated the two-peer bot death sequence. Ruff and Git diff checks passed. Original-client field effects and overhead health bars remain pending acceptance.

#### Bot movement after creation

- Wait for each connection to acknowledge a bot's current create before sending its movement. Initial spawns and respawns use the same acknowledgement as bot health and notices. The existing movement cadence applies once the create is acknowledged.
- Passed 149 tests with the default data and 130 with the extended 104319 runtime. On the original 0688 map, a simulated observer lost four respawn creates and received movement after acknowledging the retry. A second observer received movement while the first waited. The three Practice Range lifecycle and ammo checks, the timed bot death wire probe, Ruff and Git diff checks also passed.
- Original-client movement, name lookup, and audio remain pending acceptance.

#### Terminal bot health before respawn

- Queue dirty health before processing respawns so a tick that skips past the respawn deadline still sends the old bot's zero health. When a connection has acknowledged the old bot's create, the server waits for pending health before its destroy, within the existing retirement grace. This also covers bystanders without a kill notice or an NPC statescript. The replacement create is queued on schedule.
- Passed 148 tests with the default data and 129 with the extended 104319 runtime, plus Ruff and Git diff checks. On original 0688 collision, two encrypted peers received zero health after a 194-tick skip. The passive peer lost the first terminal health packet, received the retry and timed death frames, then received the old body's destroy. The Practice Range ammo, lifecycle, Biotic Field and bot movement replay checks also passed.
- Original-client death presentation, overhead health bars and hit audio remain pending acceptance.

#### Map AI placement graph extraction

- Added `--ai-spawners` to include `.01B` graph roots from a local map spawner table in an external graph bundle. The exporter follows each root's references through the existing graph traversal and reports missing assets. Without the option it keeps the existing root set.
- Extracted 19 additional graphs from the original Practice Range and Tutorial placement data, including `0B8E` patrol and `0B92` firing. All 386 earlier graph records stayed equal, both exports produced identical bytes, and a new runtime directory loaded all 19 roots. The existing missing `0F9C` reference remains reported.
- Passed 139 tests with each data pack, Ruff and Git diff checks. Original 0688 ammo, lifecycle and terminal-health replay checks passed, as did the 800 hero and mode VM controls. Production AI graph execution, bot projectile replication and original-client behavior remain pending.

#### Statescript random float ranges

- Evaluate `STU_BE0BD267` from its float32 bounds using the component's existing seeded random stream. Wait states now schedule the sampled duration.
- Verified 126 ranges from 68 build 104319 graphs. With controlled selection of the original `0B92` behavior, six phases alternated within 1.75 to 2.5 seconds. The `0013` reset branch resumed eligibility after 2.75 seconds, and the fire state then followed the selected firing phases. The previous evaluator exhausted the event budget at one timestamp.
- Passed all 1,170 Python tests with the default data and 176 focused tests with the AI-roots runtime. Ruff, Git diff checks, the 800 hero and mode VM controls, and the original 0688 ammo and lifecycle tests also passed. Retail random sequences, production AI selection and projectile replication, and original-client acceptance remain pending.

#### Observer projectile delivery

- Send the observer's projectile creation before its ch2 launch event. Wait for positive acknowledgements of both the creation and the matching volley state in the shooter's current body stream. Retries use the original launch frame and projectile ID.
- Hold an ordinary explosion release until the launch is acknowledged, with up to 64 server ticks of grace after flight ends. A short flight can finish before the first send and still arrive in order. On timeout or shooter body replacement, clean up the projectile and cancel stale launch retries.
- Verified the original 0688 collision cache with two encrypted peers. After independent loss of the first create and the first launch, the observer received the create, launch, and release in order. A replay matched 305 controlled roots and 68 encrypted sends, and a stored state export included the pending delivery. Original-client projectile effects and the NPC firing path remain pending.
- Passed 125 default-data tests including stored snapshots, 123 tests with the AI-roots runtime, and the 15-test projectile group with both packs after adding the body replacement case. The original Practice Range ammo, lifecycle and Biotic Field probes, Ruff and Git diff checks also passed.

#### NPC weapon bodies and projectiles

- Advance the weapon body on the server clock for AI placements with the firing graph. Consume its weapon volleys through the shared collision and damage path. Use the bot's current lifetime entity for damage and death attribution.
- Replicate live NPC weapon state on the existing body stream before the projectile launch. Wait for the matching state and projectile creation to be acknowledged, retain the newest waiting live snapshot, and deliver terminal frames in order. NPC projectiles share the observer encoder and use server entity IDs.
- In the original 0688 map, a controlled logical weapon input fired the configured `1476` projectile through the production combat tick. Two encrypted peers verified 19 direct damage, lethal attribution to the firing bot, and ordered creation, launch and destruction after deliberate loss. Passed 168 tests with default data and 155 with the AI-roots runtime. The original Practice Range ammo, hero switching, rejoin, Helix, timed and skipped bot death, and Biotic Field probes also passed, along with Ruff and Git diff checks.
- The test supplies the weapon input. Native AI selection and input production, animated muzzle position, projectile impact effects, NPC name lookup and original-client acceptance remain pending. Projectile origin currently uses the server body pose.

#### NPC projectile delivery during body setup

- Keep an NPC projectile for a registered observer while the source body's initial state is still in flight. Queue the projectile create after the source baseline is acknowledged, then wait for the projectile create and exact volley acknowledgements before sending its launch.
- Discard a waiting projectile when the source lifetime retires or its delivery deadline expires. A replacement that uses the same entity ID cannot receive the previous body's launch.
- Passed 18 projectile tests with default data and with the build 104319 runtime. Encrypted regressions cover a lost source create, a lost volley delta, same-ID replacement, and expiry. The original 0688 damage and attribution replay also passed. Original-client projectile presentation remains pending.

#### Authored AI weapon input

- Extract logical-button bindings from the associated AI weapon control definition into the external graph bundle. Resolve the slot and button from the authored values and reject ambiguous duplicate slots. The six original bot body records resolve slot 0 to logical button 20. Two independent exports were byte-identical and retained the previous 405 graphs and eight entities.
- Route the self-targeted `0B92` fire action through the existing logical-button queue. Its state starts the hold at the VM event time and releases it on completion or abort. Bundles without the binding keep their previous behavior.
- On original 0688 collision, all three firing placements reached `0BA3` and launched `1476` after a controlled selection and reset. The first firing phase lasted 1,941 ms. Cancelling the next phase released the input, which remained released for 200 frames. Verified stored state export, the original Soldier ammo, switch and rejoin probes, and the encrypted NPC and Helix projectile replays.
- Passed 223 tests with the extended build 104319 runtime, including graph extraction, VM storage, and encrypted server replay. Ruff and Git diff checks passed.
- The control supplies the selection and `0013` event. Normal map activation, the native reset producer, and original-client acceptance remain pending.

#### Automatic Practice Range robot fire

- Start the original `0B92` graph once per lifetime at the authored Practice Range firing placements when the external graph and weapon binding are available. The server selects the single placement behavior on entry and sends one `0013` reset to that instance at creation. Other body graphs keep their existing initialization.
- Advance the original wait and weapon states on the shared clock, seeded per entity. Replicate the weapon state and projectiles while keeping the private placement graph in server storage. Retire the behavior, held inputs, and pending shots before running death callbacks. A respawn initializes a fresh graph under the new entity ID.
- In a headless original 0688 match, all three firing robots used the encrypted projectile path without injected input. A robot killed during a firing phase stopped launching and its replacement resumed after initialization. In a 64-second idle-match run, the three robots each launched at least 103 projectiles. The Soldier: 76 ammo, switch and rejoin probes, bot death and Biotic Field probes, and the Helix replay also passed.
- Passed 184 default-data tests and 216 with the build 104319 runtime. The 11-test bot statescript group, including the added same-frame death regression, passed with both packs. Ruff and Git diff checks passed.
- The spawn reset and single-candidate selection use a server reconstruction policy. The exact original scheduling, reset producer, animated muzzle and aim, displaced return movement, and original-client presentation remain pending.

#### Projectile travel on skipped ticks

- Sweep a projectile through the elapsed server ticks up to its remaining flight bound. A repeated world tick no longer moves it twice. A projectile received from player input starts with one simulation step when the scheduler first advances it.
- In the original 0688 map, an automatically fired robot projectile hit the same stationary target after about 0.129 seconds of flight and dealt 19 damage with either 13 regular ticks or one update after 12 skipped ticks. The same sweep checks static collision and the current target capsules. Historic moving targets and skipped AI input transitions remain pending.
- Passed 91 focused tests with each data pack, plus the original 0688 automatic firing lifecycle and encrypted Helix replay. Ruff and Git diff checks passed. Original-client projectile effects remain pending acceptance.

#### NPC weapon simulation after skipped ticks

- Replay up to the latest 64 combat frames when a live NPC weapon body is active. Sweep admitted projectiles before advancing the NPC weapon graphs in each frame, and consume volley reports before their state advances again. A player projectile accepted just before the scheduler resumes still takes its first step at the current frame.
- Use the simulated collision frame for NPC death. On original 0688, regular and skipped runs produced identical launch frames, volley counters, configured muzzle sequence, and 57 damage to a stationary target. A second run matched an NPC shot at frame 1455, its death at 1465, and cessation of later shots.
- Passed 107 focused tests with each data pack, Ruff and Git diff checks. The replay uses the latest poses and caps long gaps. Delivery of intermediate launches to a backlogged observer and original-client presentation remain pending.

#### NPC launch delivery through an observer backlog

- Retain the weapon activation required by each NPC launch while the observer catches up. Wait for the projectile create and matching activation acknowledgements, then wait for the launch acknowledgement before installing a conflicting activation. Other live state keeps its newest values. Expiry and source retirement release the dependency.
- In an encrypted original 0688 replay, one scheduler jump queued four shots at frames 1436, 1455, 1474, and 1493. The previous observer path received the first and fourth. All four now arrive in order with their matching activations. Verified a server state export while the launches were pending and an encrypted regression with deliberate loss of the first launch.
- Passed 207 focused tests with each data pack, Ruff and Git diff checks, and the original 0688 damage, NPC death, and player Helix replay controls.
- Original-client projectile presentation remains pending acceptance.

#### Soldier Sprint across missing commands

- Advance the body statescript after each reconstructed movement frame in the mover's existing bounded command window. Both use the same continuous input and subsequent neutral frames. Synthetic frames omit the previous command's one-shot action and refresh movement modifiers for the next frame.
- On the original 0688 map, a 40-command gap matched the explicit fallback sequence in position, velocity, and correction frame. The encrypted owner stream cleared Sprint variable 699 in both runs. Retrying the received frame left movement unchanged.
- Passed 199 default-data tests and 198 tests with the build 104319 pack, which skipped one King's Row test because that cache was absent. Ruff and Git diff checks passed. Long-gap policy and original-client animation and HUD appearance remain pending acceptance.

#### Command acknowledgements before the first movement correction

- Keep the owner's replay input while a Soldier body create or its first movement correction is awaiting delivery. When no correction has been sent, cap command ACK at two frames after the newest eligible movement snapshot, or after the packet tick if there is no eligible history. Selected and previously sent corrections retain their existing limit.
- In an encrypted original 0688 match, the first datagram's budget excluded the correction. Its ACK stayed at 1089. The next datagram carried the correction for frame 1090 and ACK 1092, retaining the inputs the client needs to replay from 1091.
- Passed 211 focused tests with each data pack, Ruff and Git diff checks. The original 0688 Sprint, ammo, ten hero switches and ten rejoin controls also passed.
- Original-client correction and replay remain pending acceptance.

#### Combat across reconstructed input frames

- Resolve weapon and melee reports after each reconstructed movement frame, using its pose and the mover's existing fallback input. Repeated controls retain the last sampled ordinary aim and view delay. One-shot actions and click-only aim stay on the received command. Newly admitted player projectiles still advance with the world tick.
- In an encrypted original 0688 replay, losing 22 held-fire frames and turning away at the endpoint now produces the same four 20-damage hits as contiguous input, at frames 1053, 1059, 1066, and 1073. Both paths leave 26 rounds in the owner stream. Regression coverage includes a genuine click aim, retransmissions, and a Biotic Field cast timer expiring in the gap.
- Passed 242 tests with each data pack, Ruff and Git diff checks. The original 0688 ammo, switch, rejoin, Sprint, Helix and Biotic Field controls also passed.
- The comparison covers a stationary target and the mover's bounded reconstruction window. Longer gaps and original-client feedback remain pending acceptance.

#### Scheduled reports for every weapon round

- Use the weapon's rounded shot time to decide when to report a round, matching the timer that ends the volley. The ammunition output retains its existing calculation. A round due at the finish time is reported once.
- Verified Soldier: 76's full 30-round magazine through the original 0688 collision and encrypted owner stream. The controlled target received thirty 20-damage hits at the authored frames, including the last round at frame 1254. Server and owner ammo both reached zero.
- Passed 243 tests with each data pack, Ruff and Git diff checks. The original 0688 command-gap, Sprint, lifecycle, Helix, Biotic Field and automatic NPC firing controls also passed.
- Original-client hit markers, impact effects and audio remain pending acceptance.

#### Combat notices after body creation

- Keep hit and elimination notices behind the recipient's acknowledgement of the target body. A death notice with an attacker waits for that attacker's body. Players and NPCs share the same delivery path.
- Queue the current visible player's body if combat references it before the next match update. Keep the old body available while its already queued notices wait for reliable delivery, up to the existing retirement deadline. A late acknowledgement for an old creation cannot release a new lifetime's queued notices.
- Passed 173 tests with each data pack, including encrypted replay and stored state checks. In the original 0688 collision scene, two encrypted peers lost their first remote creates and received each notice after the corresponding acknowledgement. Regressions also cover a hit immediately after a hero switch and a lost notice that delays destruction of an old body. Ruff and Git diff checks passed.
- The original localization data resolves the Training Bot and Friendly Bot labels in 13 languages. Those bodies share a voice set. The client-side entity name lookup, combat presentation and audio remain pending.
- A recycled body ID can still conflict with a notice that already entered the reliable stream. The generation check covers notices waiting on creation.

#### Owner ammunition when fire restarts

- Send the new volley’s starting ammunition when its activation differs from the last acknowledged volley. The client reads that starting value when it starts firing. Later frames for the same activation carry the remaining ammunition.
- In an encrypted replay on the original Practice Range collision, the owner acknowledged the first burst, lost the stop packet, and received the second burst with 29 starting rounds. The previous delta gave it 28. The regression also checks that the next frame reports 28 without starting another volley.
- Passed 83 tests with each data pack, including body frame decoding, abilities, combat, projectiles and repeated lifecycles. Original-client prediction, animation and the reported trigger behavior remain pending acceptance.

#### Training bot nameplate graph

- Resolve the original self-filter used by the four stock Practice Range robot definitions so their existing body graph mounts the original nameplate child. Keep the authored child arguments. The filter exception applies to this Practice Range call site. The full native filter semantics remain unknown.
- Two encrypted peers on the original 0688 collision received one nameplate child after creation for each of the 15 initial bots, and one for the replacement after respawn. Tests cover the alternate nameplate path, another mode and other filter arguments. Passed 44 tests with each data pack and the repository lint and diff checks.
- Original-client overhead health and name rendering, elimination name lookup, kill feed and audio remain pending acceptance.

#### Entity lifecycle and missing-input test controls

- Give the transport fixture an empty match roster and verify that the rifle stops at the first neutral fallback frame. The test also verifies the restart delay and that late input does not duplicate the intervening hits. Passed 11 tests with each data pack.

#### Predicted projectile confirmation before release

- Wait for the owner to acknowledge each projectile create before sending its explosion release. The server retries lost creates and keeps a 64-tick delivery window after the release becomes due. If simulation finishes after the input-frame deadline, the window starts at the completion update.
- At expiry, remove unconfirmed entities without an explosion. Replacing the shooter's body also retires its pending creates. The existing projectile lease selection remains in place.
- Passed 48 projectile and combat tests. On original 0688 collision, the first owner Helix create was lost at frame 1104, its retry arrived at 1110, and the release followed at 1113. The pending confirmation was stored in a server snapshot, and replay matched 231 input events and 39 sends. Original-client right-click presentation remains pending.

#### Public collaboration

- Document the supported build, known limits and evidence behind the current server behavior. Publish the M0–M6 roadmap and explain how developers, researchers and players can contribute.
- Add GitHub forms for bugs, feature requests and gameplay verification, plus a pull request checklist for testing, redaction and AI-assisted changes. Preserve contributor authorship through the audited publication workflow.
- Add a public source workflow for Windows, Python 3.12 and Node.js 24. The current source-only selection runs Ruff, 51 Python tests and two JavaScript tests without runtime data. Prepared-data regression and original-client acceptance remain separate.
- Resolve the graph export test's temporary repository path to match the real CLI, including on Windows runners that supply an 8.3 short path.

#### Player body ID retirement

- Reuse a player body ID only after each connected peer that saw the old body acknowledges its destruction, the 30-second retirement interval elapses, and old reliable combat notices clear the delivery queue. Measure the interval on the monotonic clock so missed simulation ticks cannot shorten it.
- If all 255 body IDs are occupied or reserved, keep the current body. Automatic respawn retries until an ID becomes available.
- Passed 73 tests with each data pack, including four encrypted regressions for delayed notices, lost destroy acknowledgements, simulation catch-up and ID exhaustion. The original 0688 collision replays also passed 23 Soldier body lifecycles and two-peer combat notice delivery with packet loss. Ruff and Git diff checks passed. Original-client acceptance remains pending.

#### Collision readiness regression fixture

- Forward the movement step's keyword arguments so the test can verify that a single input packet keeps its pinned collision world while the provider changes.
- Passed all 10 collision readiness tests, both dashboard JavaScript tests, Ruff and Git diff checks. This test fixture change does not require client acceptance.

#### Rifle recovery after an input gap

- Release held input before advancing the body through skipped frames for which the mover has no pose. Advance graph timers and movement modifiers, and consume the skipped combat reports before applying the next real command. Short gaps still replay movement and combat together.
- In an encrypted replay on original 0688 collision, a 65-frame command interval previously produced nine old rifle hits aimed with the next neutral command. After the fix, a neutral command left the bot at 200 health and the rifle at 29 rounds. A real press produced one 20-damage hit at the new frame, and the server and decoded owner ammunition then agreed at 28.
- Passed 147 tests with each data pack, 14 encrypted journal tests, the original 0688 short-gap rifle and Sprint controls, Ruff and Git diff checks. The preceding baseline passed all 1,214 Python tests. The observed in-client firing and prediction issues still require investigation and acceptance.

#### Mode UI delivery before elimination and death notices

- Wait for each peer to acknowledge the mode entity before sending its first `0CB6` UI frame. Keep only the latest countdown while the create is pending.
- Elimination and death notices wait for the receiving peer's UI frame acknowledgement and any referenced body's create acknowledgement. Ordinary hit notices still depend only on the target body. Preserve the existing retirement deadline for bodies referenced by deferred notices.
- On original 0688 collision, the first UI packet was lost. The hit still arrived at frame 1053, the UI retry at 1056, and the elimination notice at 1059 after the retry acknowledgement. Four consecutive mode-create losses also recovered with the UI sent after creation.
- Passed 197 tests with each data pack, including eight new encrypted cases for mode startup, packet loss, countdowns, independent peers and expired references. Stored-state replay, original 0688 body-create loss controls, Ruff and Git diff checks passed.
- The kill feed's separate body pulse can still precede the mode UI under loss. Training bot name lookup and original-client presentation remain pending.

#### Kill feed pulses after mode UI acknowledgement

- Gate the authored NPC `0C18` and player `01CF` kill feed pulses for each recipient. Health, death attribution and other body states still reach the client while the mode UI is pending.
- Use the existing 500 ms freshness policy on the death's world clock for the first send. Preserve the same active count and freshness in queued or cumulative frames until acknowledged.
- Encode NPC death snapshots against each viewer's acknowledged body frame so a deferred pulse can arrive after the rest of the death state. Preserve the layout of historical frames when the live graph has since removed an instance.
- On original 0688 collision, losing the initial UI packet left the lethal hit, zero health and attacker attribution at frame 1053. The independent timed death pulse arrived at 1059 and the kill feed pulse at 1062. Losing the UI beyond the freshness window suppressed the unsent feed pulse.
- Passed 212 tests with each data pack, plus stored-state replay and an exact-build NPC snapshot check. Ruff and Git diff checks passed.
- Original-client kill feed rendering, NPC names and actual sound playback remain pending. Owner corrections still use real command frames.

#### Player possession after world creation

- Send an observer's team script after the other player's controller create is acknowledged. Send that player's component 44/75 association after both controller and body creates are acknowledged.
- Cancel outstanding possession updates when a new one supersedes them or the observed body retires. A lost current association still retransmits. The owning client keeps its existing body-create and possession send order.
- In original 0688 encrypted replay, both controller-create and body-create loss recovered before the dependent association. Separate owner and observer controls verified that a lost old association cannot be resent after a body switch.
- Passed 178 tests with each data pack, stored replay and the original 0688 Soldier fire, reload, hero-switch and rejoin controls. Ruff and Git diff checks passed.
- Human combat notices still need to wait for the association itself. NPC identity and original-client presentation remain pending.

#### Remote player identity before combat presentation

- Keep elimination and killed-by notices out of the reliable queue until the receiving peer acknowledges the remote player's body association and mode UI. The hit notice remains independent.
- Apply the same identity check to remote attackers and victims named by the kill feed. Terminal health and other body state still go out while an association is pending.
- Discard unnumbered notices for an unconfirmed retired body or a superseded association. A confirmed old body may still resolve an earlier notice while its association remains current on that peer. Pending feed pulses also stop referring to a retired local body or starting during leave.
- On original 0688 collision with independently lost association packets, ordinary hits arrived at frame 1062. The elimination arrived at 1080 after the attacker's ACK, and the killed-by notice at 1086 after the victim's ACK. Each arrived once.
- Passed 203 tests with each data pack, stored replay, the original 0688 timed NPC death controls, Ruff and Git diff checks.
- Native NPC name lookup and original-client presentation remain pending.

#### Fixed world-target ability movement

- Run a resolved, fixed world target and explicit speed from a player body graph through the shared mover and map collision. Each posed frame, including bounded recovered frames, advances by the configured speed up to the remaining distance. Arrival finishes the state, blocking aborts it, and ordinary movement resumes without carrying the forced velocity.
- In offline controls with the authored Genji `01DB` and Mercy `006E` nodes, both bodies reached a supplied three-metre target on original Practice Range collision and stopped before a full-height wall. Synthetic controls cover vertical targets, descent against walkable ground, explicit aborts, bounded gaps and invalid targets. A controlled encrypted session reproduces active motion, final pose and registered server state.
- Passed 214 targeted tests with each runtime data pack, eight offline movement controls, Ruff and Git diff checks.
- Native target and speed resolution, entity and bone targets, duration-based movement, simultaneous request priority, and sub-grid travel remain open. Original-client ability prediction, animation and presentation still require acceptance.

#### Shared static collision rays

- Use one static ray traversal for combat occlusion and geometry queries that need a hit position, a ray-facing normal, and the triangle's category and surface flags. Retain the combat caller's distance-only interface and existing mover category.
- Add public source checks for category separation, first-hit ordering, two-sided normals, exact segment endpoints, and vertical rays. The query works with the triangles in its supplied world. Authored ability filters, dynamic targets and the original-client ray behavior still require validation.
- On the original Practice Range and Kanezaka collision caches, 5,790 offline queries returned the same distance or miss as the previous traversal. Passed 169 tests with each runtime data pack, an encrypted stored-state replay, Ruff and Git diff checks.

#### Unit body scale during graph initialization

- Resolve the owned player's standard body scale from the same unit value encoded in entity creates. The graph can read it during initialization, including before the first input frame. Foreign, missing and non-unit size inputs remain unresolved.
- Genji's first Shift reaches the authored cast action with a 15 m range and evaluates the movement speed to 50 m/s. In an offline replay of 57 original commands on Kanezaka collision, the position and velocity still match the recorded session while the cast endpoint is unresolved.
- Passed 172 tests with each runtime data pack, including encrypted stored-state replay, and Ruff and Git diff checks. Offline bootstrap and input checks exercised all 32 playable bodies over 320 command poses. Original aim origin, cast filtering, non-unit body scale and client acceptance remain open.

#### Expanded static ray geometry

- Add optional per-map ray caches with all nonzero geometry masks from the original core chunk and supported indexed static props. Retain original prop mesh surface flags and mode-specific placements for ray queries.
- Load these caches explicitly with the map and source chunk identity checked. Missing or mismatched geometry fails the load. The existing character and weapon paths continue to use the original movement caches.
- Include a selected map's optional ray cache in the prepared runtime and its SHA-256 manifest. Public fixture tests cover separate loading, category and mode selection, surface flags, and runtime preparation.
- On original Practice Range and Kanezaka collision, the existing cache hashes stayed identical and 3,000 movement-category rays returned the same distances. Expanded queries recovered previously omitted core and prop hits on both maps. The original 57-command Kanezaka movement replay and two encrypted Soldier rifle controls still match their baselines.
- Passed 173 targeted tests with each reference data pack, Ruff and Git diff checks.
- Broader prop indexing, analytic native shape behavior, dynamic targets, authored filter resolution and original-client acceptance remain open.

#### Authenticated static root props

- List unindexed client-made map root definitions and export their authenticated local definition and model records with pinned OWLib. Check direct records, bundle containers and slices before emitting the local catalog.
- Resolve extra root model references from the original STUv2 definitions. Add supported static shapes to the separate ray cache in placeable order, retaining mode restrictions and the existing rules for client-only breakables.
- Record placement and catalog provenance in the expanded cache. A missing record fails the build before replacement. The runtime loads the prepared cache from its data pack.
- On original 104319 data, resolved 35 omitted definitions and 27 model records. The Practice Range gains 31 static placements and Kanezaka gains one. Found a previously missing hit for each of the four added definitions. Both original movement caches kept their hashes, and 3,000 movement-category queries kept their prior distances.
- Passed 195 targeted tests with each runtime data pack, Ruff and Git diff checks. The final rebuild reproduced the validated cache hashes.
- Attached child geometry, dynamic and server-generated objects, original ability filters and client acceptance remain open.

#### Analytic static rays against round props

- In expanded static ray scenes, intersect uniformly scaled sphere and capsule props against their authored round surfaces. Retain each prop's original mask and mode selection, and choose the closest hit across round props and triangles.
- Resolve the first positive surface in range, including an exit for an origin inside the shape. Keep existing movement and combat queries on the legacy geometry.
- Original Practice Range controls reproduce a sphere hit at 0.1549701543 m and remove a prism-only hit. On Practice Range and Kanezaka, 3,000 movement-category ray distances still match. All 95 original movement cache hashes matched after the local expanded builds.
- Passed 199 targeted tests with each runtime data pack, Ruff and Git diff checks.
- Existing ray caches retain the authored round primitives. Gameplay filter selection and original-client acceptance remain open.

#### Local raycast filter and receiver metadata

- Export build 104319 raycast filters and receivers from pinned OWLib XML. Preserve complete asset IDs, rule order, repeated references, unset results, explicit zero flags and source hashes.
- Validate typed rules and linked filters before replacing the external JSON catalog. Public checks use synthetic XML fixtures.
- The local build 104319 export contains 66 filters and 19 receivers, including 44 override rows and 146 reference slots. Repeated exports match byte for byte.
- Passed 27 extractor tests, Ruff and Git diff checks.
- Native filter execution, the meaning of receiver result flags and original-client acceptance remain open.

#### Owner graph removal before create acknowledgement

- Send graphless removal records when a transient body subgraph has already been sent and disappears before its create is acknowledged. Keep the removal in cumulative frames until it is acknowledged.
- The Soldier body regression covers receivers that applied or lost the create. Both continue applying owner frames and enter the rifle volley after the removal. The previous server threw an exception while building the removal frame.
- Passed 89 targeted tests with each runtime data pack, Ruff and Git diff checks. The original-client effect and the cause of the earlier live weapon symptoms still need separate verification.

#### Match body positions in statescript expressions

- Resolve entity position reads from the match's current body pose, including the owner's initial create and visible player and bot bodies. Retirement detaches the old script from the match.
- With controlled ray inputs, the authored Genji graph keeps the hit point on a hit and uses the current body position to build its miss endpoint. The existing 57-command Kanezaka replay still matches the recorded poses.
- Passed 158 targeted tests with each runtime data pack and the original Practice Range wire-model lifecycle controls, including ten hero round trips and ten reentries. Native aim anchors, filters and original-client acceptance remain open.

#### Resolved raycast results in authored actions

- Allow the shared raycast action to consume a completed query for a world-space type-0 cast without a radius. Forward the authored filter and ordered ignore list to the query provider. Write validated hit and miss outputs before following the authored link.
- An unavailable query preserves the previous values and the fallback path. Live matches still need a verified aim anchor and filter interpreter before providing results.
- On original Kanezaka geometry, controlled queries feed a wall hit and an unobstructed miss to the original Genji action and move the body about 0.8 m on the next frame. The supplied origin and mask are test inputs. Original-client movement remains pending.
- Passed 163 targeted tests with each runtime data pack, 132 script tests, Ruff and Git diff checks. Public source checks use synthetic raycast fixtures.

#### Biotic Field healing across missed world ticks

- Settle an active field's elapsed healing once within the existing 64-tick combat catch-up window. Clip healing to ticks before expiry and use the most recent target poses for retained ticks.
- On original Practice Range collision, the encrypted replay gives each of two stationary friendly robots 2.8 health over five consecutive ticks or one update spanning all five. Both fields expire and send their destroy records.
- Passed 85 targeted tests with each runtime data pack, Ruff and Git diff checks. Regressions also cover duplicate ticks and skipping past expiry. Original placement, moving targets during a gap, and client effects remain open.

#### Unkeyed membership in statescript expressions

- Evaluate unkeyed `45EDF12D` with the same value equality as the existing condition node. Keyed queries retain the existing native fallback.
- A paired original `017B` graph uses both forms with identical operands. Controlled checks with the original `0254` graph distinguish rifle and Helix damage tags. The shared `01C7` hit feedback graph selects its authored gain for the supplied tags.
- Passed 137 script tests with each runtime data pack, including all five membership cases. Public checks cover the source-only cases. The production hit-event producer and original-client audio remain open.

#### Owner snapshots after confirmed packet loss

- Retire snapshots for owner deltas whose datagrams the transport has retired without acknowledgement. Keep cumulative changes by wire key and preserve the latest projected death pulse. An older acknowledgement cannot discard keys carried only by newer lost chunks.
- On original Practice Range collision, 120 lost rifle deltas left zero pending snapshots. The next delivered release cleared the retained keys and agreed on 22 rounds between the server and the decoded owner stream.
- Passed 116 targeted tests with each runtime data pack, including death-pulse delivery after a lost carrier, lifecycle and stored-state coverage. Ruff and Git diff checks passed. Unresolved transport delivery and original-client acceptance remain open.

#### Entity updates after reliable packet trimming

- Fit reliable messages, unreliable messages, and the ordered entity prefix in priority order when the combined frame exceeds the datagram budget. Consider entity updates after reducing the reliable batch.
- An encrypted Soldier fixture on original Practice Range collision sends the oldest reliable card and the current rifle delta in one datagram. The second card stays queued and the acknowledgement advances the exact owner chunk.
- Passed 71 targeted tests with each runtime data pack, including genuine budget deferral, send failure, correction and combat notice cases. Ruff and Git diff checks passed. Owner updates queued across sustained pressure and original-client acceptance remain open.

#### Projectile reports from transmitted owner chunks

- Record a projectile's owner-state report after the containing datagram is successfully sent. Use the transmitted chunk's command frame and carried keys, including when the body has advanced while the record was queued.
- Budget deferral and send failure leave the report unregistered. Positive acknowledgement of the transmitted chunk still confirms the predicted Helix lease. The original Practice Range replay retries a lost create before releasing the projectile and matches 231 recorded inputs and 39 sends.
- Passed 132 targeted tests with each runtime data pack, Ruff and Git diff checks. Repeated confirmation aliases from already transmitted frames and original-client presentation remain open.

#### Exact owner acknowledgements for projectile confirmations

- Use each report's own datagram delivery outcome for predicted projectile confirmation. Cumulative body acknowledgements still advance the snapshot baseline. A lost report cannot supply a projectile ID even if the baseline later advances past it.
- In the original Practice Range Hanzo input replay, a short loss sequence now gives two IDs, for the original shot and the one acknowledged report frame. The old path gave seven IDs and included six dropped reports. Without loss the replay still gives one ID.
- Passed 30 projectile tests with each runtime data pack. Encrypted cases cover mixed delivery, multiple positive acknowledgements and original-frame fallback when every report is lost. The original Practice Range Helix replay retained its create retry and release order. Original-client prediction and aliases from multiple acknowledged frames remain open.

#### Coalescing unsent owner body frames

- Replace an unsent owner delta in its existing queue position with the newest cumulative projection. Drop its unused snapshot once the replacement is encoded. Keep in-flight deltas, reliable full frames and observer streams on their existing paths.
- While the first owner frame waits for space, keep its non-correcting mode and retain an admitted death pulse. The settling interval uses the command frame of the first transmitted projection.
- Original Practice Range checks cover a blocked initialization, sustained fire and release. Recovery sends the latest frame with the rifle stopped and 27 rounds. The repeated hero switch, rejoin and reload controls also pass.
- Passed 152 targeted tests with each runtime data pack, Ruff and Git diff checks. Original-client prediction and presentation remain open.

#### Death update order under packet pressure

- Keep a replacement owner delta after earlier queued updates for its body. With a deferred neutral delta, component 51 now sends zero health before the replacement sends the death pulse.
- Passed 122 targeted tests with each runtime data pack, Ruff and Git diff checks. The encrypted regression exercises both the deferred case and its normal-order control. Original-client death presentation remains pending.

#### Projectile confirmation by volley activation

- Freeze each shot's volley counter and start time at emission. Use only matching volley data carried by the owner datagram, including inactive single-shot states. Two activations of the same state can now confirm their own projectiles independently.
- In the encrypted Hanzo rapid-fire regression on original Practice Range collision, the two arrows keep distinct confirmation IDs. The captured single-arrow replay still confirms one ID in normal delivery and two after simulated loss. The Helix confirmation retry and release replay still matches all 231 inputs and 39 sends.
- Passed 98 targeted tests with each runtime data pack, Ruff and Git diff checks. Alternate IDs shared by multiple shots of one activation and original-client presentation remain open.

#### Shot arguments during command handoff

- Pass volley activation by keyword so the shot time remains in its existing positional argument. The full local run caught the argument change in the encrypted command-handoff regression.
- Passed 76 targeted tests with each runtime data pack, including the last valid shot before a fresh command-clock handoff. Ruff and Git diff checks passed. Original-client acceptance remains pending.

#### Practice Range nameplate initialization

- Wait for each viewer's acknowledgement of the mode UI before replicating the training bot's `0D24` presenter. The initial body frame still carries the bot's other graphs and weapon state. A later death timer keeps the nameplate projection from the original death.
- Replace a pending presenter-only chunk with a cumulative body update when live or terminal state needs to send. The superseding death chunk follows zero health and carries the required presenter data. A late acknowledgement cannot roll back the terminal baseline, and a presenter alone does not hold body retirement.
- On original Practice Range collision, two-viewer runs with three and eight lost mode datagrams preserve all 15 initial bot delivery ticks and the critical hit, terminal health, and death timing. Separate loss and delayed acknowledgement of a presenter-only datagram preserve the next terminal send and its feed pulse. An expired feed and a dead target's withheld presenter stay retired when the mode arrives late.
- Passed the three encrypted nameplate regressions with both runtime data packs. The original shooting robot retained its projectile creation, launch retry, and destruction sequence for lethal and nonlethal hits. Ruff and Git diff checks passed. Original-client HUD, elimination names, kill feed presentation, and audio remain pending.

#### Ownership delivery before world creation

- Wait for acknowledgement of the reliable prefix through `20302` before creating the local controller and the initial world. An acknowledgement of the ownership datagram alone can leave the message parked behind an earlier reliable response.
- The original Practice Range replay keeps the normal controller create at tick 1038. After losing either the ownership datagram or an earlier response, ownership applies at tick 1044 and the controller follows at tick 1047.
- Updated the loopback and replay fixtures to acknowledge actual startup datagrams and seed the rifle model from the delivered owner frames. Passed 93 targeted tests with each runtime data pack. The encrypted Soldier: 76 check selects the hero, fires, and sees 29 rounds in both the server and decoded owner state. Ruff and Git diff checks passed.
- Original-client presentation remains pending. A separate replay still delivers the controller's hero-select graph before its entity when the controller create datagram is lost.

#### Local controller initialization after creation

- Wait for acknowledgement of the current local controller create before sending its hero selection and HUD graph, scoreboard update, or pending possession. Build the first graph from the latest selected hero and screen state. Preserve queued hero switch notices until the controller is ready.
- The original Practice Range replay keeps the healthy first controller frame at tick 1047. With the create dropped, the retry is acknowledged at tick 1053 and the first controller graph follows at tick 1062. The mode UI keeps its own startup path.
- Healthy preselected Mercy retains the original spawn voice activation and wire timing. In the delayed ownership control, the activation time stays the same and its body frame arrives three ticks later. Original-client HUD and audio remain pending.
- Passed 131 targeted tests with each runtime data pack, including positive acknowledgement of unrelated world updates, an early hero pick, and a late acknowledgement from a retired controller generation. Original collision replays pass the 60-second rifle test, ten hero round trips, and ten rejoins. Ruff and Git diff checks passed.

#### Projectile aliases from volley introductions

- Track which transmitted owner states introduced an activation relative to the baseline used to encode the chunk. A positively acknowledged stop or repeat still confirms the original shot ID. An alternate ID requires a positively acknowledged introduction.
- The stock Mercy replay keeps the four original blaster IDs and the first activation alias. It removes the later stop-frame ID previously shared by all four shots. A deferred frame retains the classification from its original encode baseline.
- Passed 33 projectile tests with each runtime data pack, including the encrypted Mercy and deferred-baseline regressions and the Helix acknowledgement controls. The original Practice Range Hanzo replay still produces one ID without loss and two with loss. Ruff and Git diff checks passed. Native behavior when several shots precede the first received activation remains pending.

#### Own body creation before possession

- Preserve create, possession, and old-body removal order when the records fit in one datagram. If packet budgeting splits them, wait for the new body's acknowledgement before sending possession and for the binding before removing the old body. Apply the same body prerequisite to the initial controller create when it carries a preselected body.
- In original Practice Range loss replays, unrelated messages, bot health and movement still send while the body or possession is pending. The no-loss control keeps all three records together. Separate create and possession losses recover in dependency order.
- Passed the 22 lifecycle tests with each runtime data pack and the 121-test focused run with bundled data. Ruff and Git diff checks passed. Original-client switching and presentation remain pending.

#### NPC state encoding cost

- Retain the latest live NPC snapshot without serializing a full body frame on each change. Encode it when a viewer needs a full baseline and preserve it before a terminal graph can remove live instances.
- In a 384-tick replay on original Practice Range collision, the number of live full-frame encodes fell from 771 to one. All 128 decrypted world payloads matched byte for byte. The encrypted regression also verifies two viewers joining at different frames and an older baseline retry after loss.
- Passed the 95 focused bot, notice, projectile, and pulse tests with each runtime data pack, and the 75-test stored-state and bot run with each pack. Ruff and Git diff checks passed. The reported client stalls and rendering performance still require original-client measurement.

#### World delivery after scheduler stalls

- Send the current world state once when a scheduler step crosses a scheduled send boundary. Prepare combat and body states on the same step. Normal simulation and send rates are preserved.
- In an encrypted replay on original Practice Range collision, the old scheduler skipped four packets after receiving fresh commands. The corrected scheduler sent one current snapshot with its command acknowledgement at each crossed boundary, including a step that crossed two boundaries.
- Passed 135 focused tests with each runtime data pack, covering tick and rollover behavior, bot and projectile delivery, lifecycle loss, and packet budgeting. Ruff and Git diff checks passed. Original-client lag and rendering still need measurement.

#### Local movement correction under packet pressure

- Allow a current owner correction to take space from best-effort remote movement when the byte or entity-record budget would otherwise drop it. Preserve the reliable, unreliable, and queued entity records already selected for the packet. Keep the original selection if the correction still cannot fit.
- Encrypted tests cover a 1230-byte payload limit, the 127-record limit, and unchanged healthy payloads. Under pressure the owner receives the new correction and its matching command acknowledgement.
- Passed 144 focused tests with each runtime data pack, plus Ruff and Git diff checks. Added a performance acceptance item to the roadmap. Original-client frame time and lag remain pending.

#### Beta audio and map research

- Recorded the pinned Prometheus voice endpoint and map loading reference. Added penetration, spawn room presentation and environmental death verification to the roadmap.
- Checked the pinned source links and Git diff. The cited behavior is from the beta. Original-client 104319 audio and map behavior remain open.

#### Player health delivery under packet loss

- Use the shared complete health-pool snapshot for player and NPC bodies. Keep the newest snapshot when an older one is lost, and send updates only after the recipient acknowledges the corresponding body create.
- Encrypted regressions drop the owner's 180-health update before delivering 170, and drop an observer's body create after its snapshot is queued. The owner stays at the latest wire value and the observer receives the current pools after the create retry.
- Passed eight focused encrypted health tests with each runtime data pack, one combat pool test, Ruff and Git diff checks. A separate owner script health update still waits for a fresh command frame. Original-client HUD acceptance remains pending.

#### First owner weapon and HUD state delivery

- Retry the original first owner state chunk after loss. Preserve its command frame, payload and projectile report. Keep unsent initialization coalescing and wait for acknowledgement before sending corrections.
- Cancel an already queued retry when the body script stops. In the encrypted regression, losing the first packet twice leaves the weapon and ammo presenter absent until the retry arrives. The decoded client then displays the 29-round state and accepts the next correction.
- Passed 110 focused tests with each runtime data pack, including health, owner frame loss, packet budget, repeated lifecycles, and spawn voice replication. Ruff and Git diff checks passed. Original-client weapon, HUD, Sprint animation, and audio remain pending.

#### Current health in a newly observed player body

- Freeze the current health pools in a player body create, including for a viewer who joins after the last damage update. A fresh body without a recorded pool still uses the hero's initial values.
- The encrypted regression drops a create at 180 health, then inflicts more damage. The retry retains 180, and the 170 update follows the create acknowledgement.
- Passed 138 focused tests with each runtime data pack, Ruff and Git diff checks. Original-client health display remains pending.

#### Replacement NPC delivery after a lost create

- Retire a superseded bot create when its frozen script is the only reason to wait and the viewer has yet to acknowledge that create. Keep the destroy record and preserve terminal delivery for viewers that acknowledged the old body.
- In the original Practice Range replay, one viewer lost the middle bot's create. Repeating it had also delayed the next live bot three times. The replacement now arrives on the respawn tick and its full graph follows on acknowledgement. A second viewer keeps the original terminal and destroy ordering.
- Passed 135 focused tests with each runtime data pack, Ruff and Git diff checks. Original-client respawn visibility remains pending.

#### Graph census checks with extended runtime data

- Compare both MovementMod census commands against the loaded graph definitions. Preserve the bundled minimum of 171 nodes and allow supplemental graphs to add nodes.
- A 1,315-test run on the previous baseline found this one fixed-count assertion. All 15 Statescript query tests now pass with the bundled census of 171 and the extended census of 174.

#### Observer snapshot cost during combat catch-up

- Cache the static remote-state classification for each graph and read unlinked variables directly. Continue evaluating active state payloads and linked values in graph order.
- On original Practice Range collision, the forced-gap replay retained 77 byte-identical decrypted payloads and the same ordered 57 shots, 45 damage events and three respawns. Four 960-snapshot trials took 99–110 ms after the change, compared with 138–166 ms before. Whole-tick timings overlap.
- Passed 90 focused tests with each runtime data pack, Ruff and Git diff checks. The original-client stalls still need measurement.

#### Melee activation across body ID reuse

- Retire the quick-melee activation counters with the player's body. A reused entity ID now starts its own history, while repeat frames for one activation still cause damage once.
- The regression drives Soldier's authored melee graph twice across two body replacements, using the match allocator with its retained-ID constraint. Both activations deal 30 damage.
- Passed 124 focused tests with each runtime data pack, Ruff and Git diff checks. Original-client acceptance remains pending.

#### Lobby seat cancellation in controlled replay

- Let the real matchmaker cancellation handler record its game-side handoff expiration when it runs against a controlled journal session.
- Replayed both cancellation orders. Cancellation before authentication rejects the late SYN and releases the seat on the next tick. Cancellation after the connection opens leaves it connected. The journal preserves the join and leave callback order.
- Passed 17 focused tests with each runtime data pack, Ruff and Git diff checks. Live lobby and game thread capture remains open.

#### Hero-select close after body binding

- Send the controller's closed menu state after the current local possession. Keep the ordinary same-datagram sequence, and wait for acknowledgement when the create or binding needs a separate packet. Reopening or reselecting supersedes an older close. Hero switch notices keep their existing delivery path.
- In original Practice Range replay, the normal Reaper pick still closes at tick 1089. With the split body create dropped, the previous close appeared at tick 1092. The corrected close follows the binding at tick 1098. The encrypted regression also drops a separate binding and checks that a newer open prevents an old close retry.
- Passed 125 focused tests with each runtime data pack, Ruff and Git diff checks. The frozen preceding baseline passed all 1,317 tests with prepared data. Original-client transition and HUD appearance remain pending.

#### Leased projectile damage across body retirement

- Remove a retiring body's leased projectiles from authoritative collision when their replicated copies are already due to retire. The flight of a projectile from the current body proceeds as before.
- In original Practice Range replay, the old server could still deal 40 direct and 80 blast damage after replacing the shooter's body and retiring the projectile copies. The corrected replay keeps the target at 200 health after replacement, and the unchanged-body control still reduces it to 80.
- Passed 125 focused tests with each runtime data pack, Ruff and Git diff checks. Original-client projectile presentation remains pending.

#### Owner weapon and HUD state after body binding

- Keep the body's plain H0 graph tree independent. Send its H1 owner state after the current possession record, either in the same packet or after the binding is acknowledged. Deferred first owner state still coalesces around the latest accepted command.
- In original Practice Range replay, the body tree arrives during two binding packet losses. The first owner state now waits for the binding acknowledged at tick 1104 and arrives at 1107. The wire regression verifies the ammo presenter and the 29-round state after an early shot.
- Passed 158 focused tests with each runtime data pack, Ruff and Git diff checks. The frozen preceding baseline passed all 1,319 tests with prepared data. Original-client weapon and ammo HUD appearance remain pending.

#### Clock rollover admission in controlled replay

- Record the production scheduler's clock-ready callback and permit an explicit controlled match creation from it.
- The registered-state regression drains the old leave, records clock-ready before the new handoff, then authenticates the new connection. Replay verifies the callback order, handoff and encrypted traffic.
- Passed 21 focused tests with each runtime data pack, Ruff and Git diff checks. Live lobby and game thread capture remains open.

#### Shared collision loading state in replay

- Write collision read tapes as v2 with references for repeated loading-state objects. Preserve the difference between a shared state and separate equal results. Continue checking the World on every ready read and accept standalone v1 tapes with their original per-read behavior.
- On original Practice Range collision, two recorded matches now replay with the shared loading state and pass registered-state verification. The clock rollover regression also covers the shared state while admitting a new encrypted connection.
- Passed 55 focused tests with each runtime data pack, Ruff and Git diff checks. Live thread capture and original-client acceptance remain pending.

### 2026-11-06

#### Statescript setup during hero selection

- Cache parsed graph field paths while continuing to look up the current values. Load the shared state codecs before opening the game server socket so the first match update uses the existing cache.
- On the prepared Practice Range runtime, the median body constructor fell from 12.66 ms to 10.91 ms across 288 paired samples for all 32 heroes. The first shared codec lookup took 132–151 ms on the cold baseline, mostly inside garbage collection. It was already cached after startup with the change. Complete pick timings overlapped.
- Compared 64 picks per build in the original Practice Range scene. All 683 decrypted payloads and the observed body binding and initial state timings matched. Passed 161 focused tests with each runtime data pack, Ruff and Git diff checks. Original-client selection stalls remain open.

#### Bot patrol floor queries

- Reuse the ground height from the slope probe when a patrol takes the same step. Query the final position when a slope shortens the stride or the bot reaches an authored waypoint.
- Across four original Practice Range catch-up scenarios, forced-gap floor queries fell by 38.13%. All 216 decrypted payloads and 25,920 per-bot movement snapshots matched. This measures one part of catch-up work. Original-client stalls still need diagnosis.
- Passed 126 focused tests with each runtime data pack, Ruff and Git diff checks.

#### Delayed game handoff in controlled replay

- Record the game server's reservation check when the production lobby timer decides whether to send a pending handoff. Replay the clock read without changing the reservation state during the check.
- Verified the timer one millisecond before expiry and at expiry. The first case sends the handoff and accepts the encrypted connection. The second releases the seat on the next tick after rejecting the late connection. Both cases preserve wire traffic and registered-state callbacks.
- Passed three focused regressions with each runtime data pack, Ruff and Git diff checks. Live lobby and game thread capture remains open.

#### Lag compensation across a body replacement

- Track replacement bodies from their authoritative world tick. Hitscan and quick melee skip a replacement when the historical view predates it. Pose interpolation for existing bodies and projectile flight keep their current paths.
- The player-body regression preserves damage at the replacement tick and prevents damage and a hit notice one millisecond earlier. In the prepared original Practice Range, encrypted rifle input one millisecond before a bot's replacement previously reduced the new bot to 180 health. It now stays at 200 and sends no hit notice. The at-birth control still deals 20 damage with one notice.
- Passed 126 focused tests with each runtime data pack, a nine-root registered-state replay through two replacements, Ruff and Git diff checks. Original-client combat acceptance remains pending.

#### Bilingual project README

- Keep English as the default README and link to a complete Simplified Chinese translation at the top. The translated page links back to English and keeps the same setup commands and evidence status.
- Verified both language links, relative destinations, anchors and command blocks. The README command discovery check passed three tests.

#### Pending owner health updates

- Refresh the latest queued owner frame when its HUD health changed before the first successful send. Keep the original command frame and apply the existing same-body queue order. A transmitted frame keeps its existing acknowledgement or retry behavior.
- In original Practice Range replay, the packet budget delayed a 155-health owner update at command frame 1076. After lethal damage and no new input, the server now sends the zero health pool before the refreshed HUD value and death pulse at 1076. The fresh-input control still sends the terminal state at 1077.
- Passed 168 focused tests with each runtime data pack, plus the final first-frame, in-flight and retry cases in both packs. Ruff and Git diff checks passed. Original-client health HUD rendering remains pending.

#### Initial controller binding for a preselected hero

- Treat the possession embedded in the first controller create as a prerequisite for owner weapon state. The H0 graph tree remains independent. The first H1 follows the controller in the same datagram when it fits, or waits for its acknowledgement.
- In original Practice Range replay with eight controller-create losses and no commands, the old sender emitted H1 at tick 1080 before its controller. The corrected sender delivers the controller first at tick 1089, followed by the same H1 in that datagram. The decoded ammo presenter is active with 30 rounds.
- Passed 170 focused tests with each runtime data pack, Ruff and Git diff checks. The earlier frozen development commit `1868be5` passed 1,330 tests with prepared data. Original-client appearance and acceptance remain pending.

#### Handoff expiry at the controlled receive boundary

- Let a scripted receive expire a handoff while the production scheduler is outside the game lock. Record the action and result at that receive, with the same scheduler deadline and legacy v2 receive rows.
- Reproduced both sides of the authenticated SYN and matched the production lobby timer's output, clock reads and final registered state. Invalid actions fail before the scheduler starts.
- Passed 18 journal tests with each runtime data pack, Ruff and Git diff checks. Live lobby and game thread capture remains open.

#### Biotic Field timing and delivery

- Start and expire Biotic Field on the server's world clock, retaining the existing approximate deployment delay. Recover eligible healing ticks across a scheduler gap. Owner visuals wait for their canister parent to arrive. An expired field stays retired when a late acknowledgement arrives.
- Route only the Biotic Field entity through healing. Torbjörn and Zarya still get projectile confirmation for their deployables without creating a healing field.
- On original Practice Range collision, immediate, delayed and withheld acknowledgements all open the field at tick 1142 and produce identical health at each sampled tick. A second replay verifies that two injured friendly bots receive equal healing and a terminal update across a five-tick gap.
- Passed 193 focused tests with each runtime data pack, a 268-root replay with matching registered state, Ruff and Git diff checks. Original canister flight, deployment timing and client presentation remain pending.

#### Rust transport foundation

- Ported the game bit stream, encrypted UDP datagrams and ACK window, plus the lobby JAM cipher, encrypted TCP framing and address-bound handshake. The handshake takes its signing input from the caller and the tests use synthetic keys.
- Added Windows Cargo checks and documented the migration and its behavior references in both README entry points and the credits.
- Passed 16 Rust tests, including exact Python wire vectors and an encrypted loopback lobby handshake. Cargo formatting and Clippy passed. Passed 19 focused Python regressions with the prepared Practice Range runtime, plus Ruff and Git diff checks.
- The Python entry point continues to serve the lobby and matches while their behavior is ported. Original-client acceptance of the Rust implementation is pending.

#### Rust message and input processing

- Ported the JAM schema codec, game message channel, client command parser and queue, plus lobby announcement, keepalive and BattleTag query handling.
- Ported Battle.net protobuf framing and local account-name session keys. The descriptor set is loaded from the separately prepared runtime.
- Decoded an encrypted datagram generated by Python with both message lanes and a command record. Verified the message boundary, command values and duplicate rejection in Rust.
- Passed 37 public Rust tests and three optional runtime checks for the 104319 schemas and Battle.net descriptors. Cargo formatting and Clippy passed. The frozen Python reference at `795d56d` passed 1,335 tests. The Rust lobby service and match simulation still need implementation and original-client acceptance.

#### Rust accounts, runtime preparation and world frames

- Ported account storage and identity selection, regional catalog lookup, and the local Battle.net TCP and WebSocket listener. Checked Connect, Logon and Referral responses against the Python implementation using the 104319 descriptors. Exercised shutdown with stalled connections on Windows.
- Ported the deployment data preparation command. For the authorized Practice Range runtime, all 23 copied files match the Python tool by SHA-256 and both manifests describe the same files and hashes.
- Ported world-frame encoding and fixed-step scheduling primitives. A mixed 452-byte world payload matches the Python output. The lobby and game entry points still use Python while the Rust modules are integrated.
- Passed 64 public Rust tests, five optional runtime checks, Cargo formatting, Clippy and Git diff checks. Original-client acceptance remains pending.

#### Rust match admission and map cache loading

- Ported the lobby match ticket, queue-pop and delayed seat delivery messages, and the UDP connection lifecycle. A tampered, stale or expired datagram cannot rebind an existing peer. An expired ticket releases its seat on the timeout sweep.
- Used the prepared 104319 schema to encode and decode a 20600 ticket, then used its directional keys to complete an authenticated SYN exchange over loopback UDP.
- Ported retail lobby template loading, personalization and the account's initial settings and endorsement messages. Compared encoded message digests against the Python reference with the prepared schemas.
- Added a bounded XZ and geometry reader for version 5 movement and expanded-ray collision caches. A local release build decoded all 190 prepared caches across 95 maps. Every decoded field of the two Practice Range caches matched the Python uncompressed byte stream.
- Passed 86 public Rust tests, eight optional runtime checks, 39 Python matchmaker tests, Cargo formatting, Clippy and Git diff checks. The normal lobby and match entry points still use Python. Collision queries, full lobby and match integration, and original-client acceptance remain pending.

#### Rust login session, game ingress and combat primitives

- Connected the lobby transport to BattleTag lookup and login preparation. Checked a 43-message initial login subset against the Python wire order. Dynamic collections, queue content and other post-login handlers still need integration.
- Ported reliable message dispatch before input parsing, Pong and the four map-entry milestones. A mixed frame and its Pong match the Python bytes with the 104319 game schema.
- Added static ray primitives and an indexed core triangle scene. Compared 2,720 ray, ground and ordered nearby queries on both prepared Practice Range caches. Hit results, floating-point fields and ordering matched the Python reference in this comparison. Prop placement and character contacts are separate.
- Ported the body health pools and their dirty updates, including shield and armour order and lethal attribution. Full and partial pool updates use the same world component encoder. Original-client validation of health presentation and combat behavior remains pending.
- Passed 107 public Rust tests, ten optional runtime checks, 27 Python combat tests, Cargo formatting, Clippy and Git diff checks. The normal server entry point still runs the Python implementation.

#### Rust match loading worker and lobby collections

- Added a native UDP worker that reserves match seats, authenticates tickets and schedules frames on the fixed game clock. It serves instance and roster messages, ownership and Pong. The worker keeps one owner for connection state and uses readiness polling with bounded receive batches so datagrams cannot delay the tick indefinitely.
- Ported the reliable outgoing queue and ACK handling. A failed send leaves the queue intact, and a reported loss requeues the original reliable ordinal. In an encrypted loopback with the 104319 schemas, deliberately dropping the first instance frame triggers a retry before the ownership and roster messages. Also checked canceled handoffs, FIN and socket shutdown.
- Added collection, loadout and portrait handling to Rust. The initial login subset now includes progression and hero ownership. Its 45 encoded messages match Python for both the default profile and the level-3000 full-unlock fixture.
- Added collision scene assembly for placed static triangles and round shapes. Compared 2,079 queries across three prepared Practice Range views, including authenticated root placements. The selected hits, ground and nearby outputs matched Python bit for bit.
- Passed 124 public Rust tests and 13 optional runtime checks, plus 67 focused Python reference tests covering ownership, shop behavior, frame delivery and UDP match loading. Cargo formatting, Clippy and Git diff checks passed. World creation, character contact and original-client acceptance are pending. The usual launch commands still use Python.

#### Rust map catalog, graph metadata and round contacts

- Added the shared map and mode catalog, ordered placeables and spawn selection. The UDP worker now uses the same map type as catalog lookup. Checked 95 map listings and all 698 candidate map and mode combinations against Python, including the 551 supported results and their placement and spawn order.
- Loaded the authorized state graph bundle and built the owner, remote and variable-slot indexes from its records. All graph layouts in the 373-graph and enriched 405-graph bundles matched the Python reference. The enriched bundle also loaded eight non-player definitions and 25 mode records.
- Ported float32 sphere and capsule contacts with ordered features and cache placement. A local differential run matched Python bit for bit across 12,288 cases and 7,611 contact points. These primitives await the character solver and do not change the active Python server.
- Added own presence to the Rust login subset. The 46-message subset matches Python for both the default and level-3000 full-unlock profiles, and seven additional presence packets match the reference.
- Passed 140 public Rust tests and 16 optional checks with the prepared Practice Range pack, plus the enriched graph bundle check and 21 Python presence reference tests. Cargo formatting, Clippy and Git diff checks passed. Original-client acceptance remains pending.

#### Rust world bootstrap and lobby roster messages

- Ported the initial world records for map placeables, the player controller, the mode entity and training bots. The 21-record Practice Range baseline matches the Python wire payload. The packet budget splits it into ordered datagrams.
- Added shared statescript value, chunk and full-frame writers. Verified Practice Range and PvP controller frames, team entries and the mode UI frame against Python. The controller and mode frames are ready for the worker's entity delivery path.
- Ported training bot route state and shared mover settings. Compared the 15-bot Practice Range roster, 19,560 movement records, and all 34 fields for each of 38 prepared mover bodies. Ported scoreboard and on-fire fields and matched 462 scoreboard wire cases. Combat events still need to drive the on-fire values.
- Ported the float32 GJK distance solver and one-sided capsule contacts against mesh triangles. The Python comparisons matched on 12,000 synthetic distance queries, 2,048 prepared mesh distance queries and 6,144 prepared capsule contact queries. Mesh candidate traversal, sweeps and character integration are pending.
- Added the lobby clock, party payload and ranked rating projection. Verified the 50- and 51-message login subsets when the required ranked and solo party inputs were available.
- Passed 169 public Rust tests, 24 optional runtime checks on each of two prepared packs, Cargo formatting, Clippy and Git diff checks. The native UDP worker still serves the loading phase. World delivery, hero selection and original-client acceptance are pending. The normal launch scripts still use Python.

#### Rust headless Practice Range world delivery

- Connected the decoded lobby Practice Range request to an account-backed world card and the native UDP worker. The headless test covers the encoded handoff, authenticated UDP, withheld ownership ACK, dropped entity creates, and the controller and mode scripts after their own create ACKs. The supported bootstrap uses the base graph bundle. The enriched bundle's authored bot graphs are detected before opening a seat and await the bot VM.
- Loaded the scene outside the game tick and ran the bots against its prepared collision ground. Both runtime packs matched Python for 7,500 serialized movement records per pack. The world sender borrows queued entities and retains their shared records for retry.
- Shared the collision grid between the float64 ray view and the float32 mesh candidate index. Matched 5,000 triangle-box checks and 4,400 ordered mesh queries against Python. All 4,799 earlier ray and scene query comparisons still matched.
- Ported the hero catalog, graph-derived health pools and owner and observer body creates. The 64 body create vectors cover all 32 heroes. Decoded the original hero pick and open, close and toggle messages. Live hero selection, movement sweeps and original-client acceptance remain pending.
- Passed 183 public Rust tests, 31 optional runtime checks on each prepared pack, Cargo formatting, Clippy and Git diff checks. The usual launch scripts still use Python.

#### Rust hero selection and body delivery

- Connected original hero-pick and screen messages to body creation, controller possession, old-body retirement and the owner hero-select frame in the solo Practice Range worker. Creation uses the shared hero and health data and the account's equipped skin and golden weapon at handoff.
- Kept create, possession and retirement in dependency order. A frame can carry adjacent steps when they fit. A split waits for the required ACK. Lost records retry with the same generation and an old body's ID stays reserved for 30 seconds after destroy acknowledgement. Tested the loss of a complete hero selection batch, reopening the screen, and switching heroes on the encrypted worker.
- Ported controller and body statescript stream sequencing and retry state, plus the scoped expression evaluator. Exact checks cover owner full and cumulative delta frames and 11 expression results from target graphs. Live body and bot script execution still need the VM.
- Ported float32 shape casts and mesh sweeps. The local differential comparisons match Python on 9,108 shape casts and 3,530 mesh sweeps, including scaled props and tightened hit limits. Static-world dispatch and character movement are pending.
- Passed 201 public Rust tests, 32 optional runtime checks on each of two prepared packs, seven Python repeated-lifecycle tests, Cargo formatting, Clippy and Git diff checks. Original-client acceptance remains pending. The usual launch scripts still use Python.

#### Rust character movement and statescript foundations

- Ported command gap recovery, frame-scoped movement modifiers, steering, air control and gravity. Compared 7,296 velocity cases across all 38 prepared mover settings at a precision finer than the movement wire grid.
- Added ordered static-world queries, capsule-to-hull contacts, mesh contact clustering and the movement ground probe. All 95 local movement caches built successfully. Two prepared maps matched the Python reference on 2,800 ordered queries, 2,800 sweeps and 11,396 capsule-to-hull queries. The Practice Range probe matched in 1,536 cases, including 37 ground hits recovered by a sweep.
- Ported supported same-time graph initialization with a work budget and diagnostics for unported actions. Checked actual controller child order and bot startup states. Added the 598-class state layout table, 1,824 reference payload comparisons, and owner and observer full frames for supported initialized graphs.
- Passed 223 public Rust tests, 37 optional runtime checks on each of two prepared packs, and 124 Python movement, contact and script reference tests. Cargo formatting, Clippy and Git diff checks passed. The regular launch scripts still use Python. Per-body movement integration, timed and input-driven bot behavior, and original-client acceptance remain pending.

#### Rust player movement and timed statescript

- Connected ordinary player commands to the native solo Practice Range worker with the base graph bundle. The worker prepares static collision before taking a seat, applies body-specific settings, acknowledges fresh commands and preserves the command clock through hero switches. The encrypted loopback checks acknowledgements, the 96-frame input lead bound and the existing ordered body retries.
- Added per-body contact caches, capsule fit checks, bounded contact projection, stance, jump, landing and spring state. The Python reference matched 8,968 serialized movement records across all 38 prepared mover profiles on Practice Range, plus the wall and ceiling fixture and 2,304 per-proxy movement steps on two maps.
- Advanced supported graphs on a bounded timer queue and added scoped game-message entries and owner and observer cumulative frames. The enriched pack verified the two timer boundaries for a training bot's firing eligibility. Actual bot firing, weapon and ability input, and body script delivery in matches still require their runtime behavior.
- Passed 238 public Rust tests, 39 applicable runtime checks on each of two prepared packs, and 154 Python reference tests. Cargo formatting, Clippy, documentation links and Git diff checks passed. Owner corrections, sustained worker load measurements and original-client acceptance are pending. The regular launch scripts still use Python.

#### Rust input scheduling and login content

- Split command catch-up across worker turns with a shared resumable pose iterator, round-robin peers and a bounded queue. The worker allows 16 work units per peer and 64 per turn. Commands advance the acknowledgement after simulation. Queued hero switches and lease boundaries retain order with earlier poses. Tests cover a 64-pose gap, five busy peers and encrypted recovery under duplicate datagrams.
- Added a 64-pose owner correction history with a creation acknowledgement gate and body generation checks. The correction frame advances after its selected datagram is sent. Exact wire tests cover three input history encodings and the replay acknowledgement window. Owner correction delivery still awaits hero movement scripts.
- Added shared command-to-logical-button mapping, press buffering and timed releases in statescript. The prepared Soldier: 76 Sprint graph matched the reference button-entry behavior. Ability start and stop conditions, variable stacks and weapon input remain open.
- Added dated Arcade cards, priority pass pools and career mode rules to the verified Rust login subset. Matched 720 Arcade and pass messages across 180 profile and date combinations, and three mode-rules messages against the Python wire data. Competitive event cards come from the same Arcade state as the menu.
- Passed 252 public Rust tests, 43 applicable runtime checks on each of two prepared packs, and 155 Python reference tests. Cargo formatting, Clippy, documentation links and Git diff checks passed. Sustained worker load and original-client acceptance remain pending. The regular launch scripts still use Python.

#### Experimental Rust lobby and Practice Range server

- Added a loopback server entry point for local Battle.net, encrypted lobby and UDP Practice Range. It reuses existing account storage, tracks the active login and match seat, and stops partial handshakes and active peers on shutdown. An encrypted socket test reads a saved full-unlock profile and joins the map using the lobby's UDP handoff.
- Added main-menu hero resolution, celebration content, and General and Match channel transfer to the native lobby. Celebration payloads match the Python reference across three prepared profiles. Celebration rewards and broader social and matchmaking behavior remain pending.
- Ported variable stack polling and the supported ability activation and cancellation paths. The isolated Soldier: 76 Sprint graph matches the Python reference for the HUD variable and raw movement modifier across a 12-frame input trace.
- Connected the body script stream and movement corrections to the worker's send path for eligible body components. Tests cover exact retries, delivery gates, body replacement and state after a failed send. The base world has no eligible live hero component yet. The enriched world still requires more bot graph support.
- Passed 260 public Rust tests, 48 prepared base runtime checks, 47 enriched runtime checks and 90 focused Python tests. Cargo formatting, Clippy, an isolated CLI startup and shutdown, documentation links and Git diff checks passed. The regular launch scripts still use Python. Original-client acceptance remains pending.

#### Rust player body preparation and hitscan

- Added the prepared player body factory with authored body, weapon manager and equipped weapon roots. The Soldier: 76 startup matches all 19 reference instance IDs, graphs and parent states. The factory checks readiness once per Practice Range asset set and creates fresh runtime state per body.
- Ported supported animation, effect and scoped message states and owner stack bindings. The initial owner tree carries the effective values. The next frame introduces the bindings. Three independent Python wire vectors and an encrypted fixture-body replay verify the baseline, exact retransmission and cumulative recovery.
- Reused the static ray and capsule kernels for direct hits, with click aim, bounded target rewind, critical hits and falloff. A prepared Practice Range test matches the Python geometry and damage through the existing health pools. The four combat notice vectors match the reference bytes.
- Passed 267 public Rust tests, 53 prepared base checks, 50 enriched checks and 156 focused Python tests. Cargo formatting, Clippy, documentation links and Git diff checks passed. The stock body still requires native graph behavior, sparse input catch-up and weapon volley scheduling. Original-client gameplay and presentation remain pending.

#### Rust weapon timing and bot combat delivery

- Added shared volley scheduling, timed variable outputs and variable watches. The authored Soldier: 76 rifle matches eight reference shot times, held-fire ammo, release, the refill and animation-completion frames, and firing after reload.
- Seeded a newly introduced owner volley with its pre-shot ammo. After acknowledgement, the stream sends live ammo. Wire regressions cover a lost stop and lost activation, and preserve the reference observer values.
- Resumed long unposed command gaps within the worker input budget. A 400-frame gap runs the same 258 retained script frames as Python, with input release, bounded timer work and no synthetic hits during the gap.
- Routed posed direct shots through the prepared Practice Range worker. The encrypted fixture verifies a dropped hit's retry, terminal pool delivery, elimination notice and a fresh bot after respawn. A newer full pool update supersedes the old packet, and the old bot retires before the new entity becomes visible.
- Passed 272 public Rust tests, 56 base runtime checks, 52 enriched runtime checks and 172 focused Python tests. Cargo formatting, Clippy, documentation links and Git diff checks passed. The full stock Soldier body remains gated on unsupported graph behavior. Projectiles, bot weapon scripts and original-client acceptance remain pending.

#### Rust Helix cooldown and projectile prediction

- Added the supported ability cooldown, priority push, state query and branch paths. The authored Helix replay matches the reference shot times, six-second cooldown and damage configuration. Guarded human body queries and typed ChaseVar, Watch and Ability payloads match their reference cases.
- Derived Soldier's three predicted projectile definitions from the authored graph. Added scoped lease allocation, confirmation after an individually delivered owner report, and release after confirmed creation. The observer launch and owner confirmation and explosion records match Python bytes.
- Added shared swept projectile flight with wall and capsule collision, direct damage and capsule-distance splash. The projectile modules still need live-worker integration.
- Set Doomfist as the next hero after Soldier: 76 and the Practice Range training bots pass their acceptance checks.
- Passed 284 public Rust tests, 58 base runtime checks, 54 enriched runtime checks and 172 focused Python tests. Cargo formatting, Clippy, documentation links and Git diff checks passed. Stock owner startup still reports unsupported graph queries. Original-client gameplay acceptance remains pending.

#### Rust gallery equip and match appearance

- Processed retail gallery equip requests after login. The native lobby saves the loadout before confirming it and refreshes the local player card when an icon changes.
- Applied new skin and weapon themes to the reserved match. Equipping a different theme for the active hero uses the existing ordered body replacement. Other heroes retain the change for their next selection.
- Passed 84 focused Python reference tests and two prepared-base encrypted Rust loopback regressions covering gallery confirmation, persistence, a subsequent map load and the new skin theme on the replacement entity. The preceding original-client Rust session reached Practice Range, where the user reported missing weapons, unusable abilities and failed skin selection. The gallery repair awaits a client retest. The stock Soldier owner script still needs additional graph behavior.

#### Rust Soldier owner script startup

- Added current and maximum health queries backed by the existing owner variables, with a regression for the authored Soldier full-health branch. Added bounded random expressions and verified base presentation-state lifecycles. The deterministic random sequence remains a local implementation.
- Activated seven authored Soldier client-subgraph controllers on the server and left their client-only branches to the client. These include rifle and weapon manager states. Logged the first preflight failure once per prepared asset set.
- Compared the same 19-instance stock startup state with the Rust and Python encoders. The owner and observer frames matched byte for byte in this offline comparison.
- Validated authored mode tables in the external base bundle. Together with the VM changes they reduced the stock preflight from 35 diagnostics to 22. The first remaining query is the entity relation at graph `0033`, node `51`. The stock Soldier body still stops before attaching its weapon. No new original-client session was run.
- Passed 287 public Rust tests, 58 base-runtime checks and 54 enriched-runtime checks. Cargo formatting, Clippy, documentation links and Git diff checks passed.

#### Practice Range patrol collision

- Reproduced two elevated patrols crossing solid geometry in build 104319. Python and Rust now move patrolling bots through the same standing capsule and static map contact solver used by player movement, with the same map barrier masks.
- Kept the authored spawns, hint order and destinations. Blocked legs can use a clear authored hint or a short lateral detour that passes capsule clearance and floor support checks. This is a local reconstruction of patrol navigation. The original navigation implementation remains unverified.
- Prepared the detours outside the live tick loop and retained the bot's contact state in Python stored-state replay. Recorded allied pass-through and opposing-body blocking in the roadmap. Actor-to-actor movement collision remains open.
- Verified both elevated patrols over the real 104319 map, including the enemy bot's return leg. In an isolated optimized Rust run of 1,900 patrol updates, the patrol step took 47 µs at p95 and 143 µs at maximum. This measurement covers patrol updates only. Client acceptance is pending.
- Passed 288 public Rust tests, 58 base-runtime checks, 54 enriched-runtime checks and 148 focused Python tests. The Python run skipped one King's Row check because the base pack lacks that map's cache. Cargo formatting, Clippy, Ruff, relative documentation links and Git diff checks passed. The optimized Rust server started and stopped on isolated ports.

#### Rust development policy

- Moved new implementation and fixes to Rust. Froze the Python server as the transition entry point and behavioral reference. The cutover criteria now require broader verified Rust coverage, original-client checks for the replacement workflows, and a server-only deployment smoke test.

#### Rust owner relationships and startup states

- Bound the stock human owner VM to the authenticated controller and the fresh body allocated at each switch. Added distinct queries for the owning controller, current possessor and possessed body. Regressions verify typed operands, body replacement, and the authored Soldier startup and HUD lookups.
- Ported the input bridge's explicit activation and abort behavior. It forwards repeated inputs while active and consumes inactive inputs without starting the bridge.
- Enabled the normal graph lifecycle and variable synchronization for the verified networked ForCode state. The Soldier regression covers all six active states, their empty state payloads, and the linked body and weapon-manager states. Native game-code consumers and the server-only form remain open.
- Verified that two config classes share the retail native evaluator that returns a typed false, and added their exact operand-free forms.
- Reduced the stock Soldier preflight from 22 diagnostics to 13 in the same prepared base runtime. The first remaining blocker is the delayed conditional state at graph `0033`, node `66`. Stock weapon attachment and original-client acceptance remain pending.
- Passed 292 public Rust tests, 58 base-runtime checks and 54 enriched-runtime checks. Cargo formatting, Clippy, documentation links and Git diff checks passed.

#### Rust delayed branches and typed health queries

- Added the delayed conditional state's initial override, interruptible per-branch timers, and subgraph teardown to the shared VM. Its branch flags match the build 104319 payload vectors, and only the owner receives pending timers.
- Resolved authored health, armor and shield queries from the body pool catalog and the existing owner health totals. Current values are returned when the pool distribution is determined by those totals. Named and dynamic pools, and damaged mixed pools without per-type values, still require native state.
- Enabled the graph lifecycle and verified empty payload for the authored tips state. The native tips registry and original-client presentation remain open.
- Reduced stock Soldier startup diagnostics from 13 to 11 in the same base runtime. The first blocker is now the dynamic health pool state at graph `0033`, node `1`. Stock weapon attachment and original-client acceptance remain pending.
- Passed 296 public Rust tests, 58 base-runtime checks and 54 enriched-runtime checks. The codec comparison matched 1,833 owner and observer samples. Cargo formatting, Clippy, documentation links, Git diff checks and isolated release server startup and shutdown passed.

#### Rust body health pool lifecycle

- Added the authored base health pool shape to the shared VM. It registers capacity and initial current health separately, publishes remaining health before the end plug, and retires the pool when its state or instance ends. The initial and live output timing follows an inference from the authored graphs. Named pools, other flag combinations and capacity changes after activation still need validation.
- Made the same `Vitals` data drive health queries, damage, healing and component 51. Player and bot updates share the reliable delivery path, including creation acknowledgement, stale revision rejection and slot clears retained in replacement updates.
- The stock Soldier graph creates 200/200 health. An injected offline hit updates its health output and owner variables to 125/200. The stock startup now has 10 diagnostics, down from 11. The first is the entity filter at graph `004B`, node `21`. Weapon attachment, player damage in a live match and original-client acceptance remain pending.
- Passed 302 public Rust tests, 59 base-runtime checks and 55 enriched-runtime checks. The shared graph reproduces the reference armour and shield components for Reinhardt and Zarya, and the 32-hero initial component corpus remains byte-identical to the reference. Cargo formatting, Clippy, documentation links, Git diff checks and isolated release server startup and shutdown passed.

#### Rust authored target tags and entity filters

- Added optional import of target tags from local build 104319 entity definitions in the Rust runtime preparation command. The manifest hashes the resulting graph bundle. Older bundles without tag records still load and report unknown tag data.
- Shared the owner's tag facts between direct tag queries and filters. The supported filter form applies any, all and exclusion tag predicates, and can use an exclusion mask when the world provides authoritative flags.
- Verified the authored tag branches at graph `004B`, node `21` and graph `0043`, node `45` with the tagged Practice Range runtime. Stock Soldier startup reports 8 diagnostics, down from 10. The first remaining condition at `004B`, node `20` needs the entity's runtime exclusion flags. Tag mutations, instance overrides, weapon attachment and original-client acceptance remain open.
- Passed 307 public Rust tests, 59 tagged base-runtime checks and 55 tagged enriched-runtime checks. The earlier untagged bundle also passed the owner startup regression. Cargo formatting, Clippy, documentation links, Git diff checks and isolated release server startup and shutdown passed.

#### Rust owner startup facts and message tables

- Shared the body creation mask with the entity filter query. The same 104319 weapon-manager graph now starts seven additional subgraphs. A frozen reference replay with the corresponding mask matches the order and parents of all 26 instances. Runtime changes to the original server's exclusion flags still need verification.
- Read the initial on-fire flag from the current possessor's component 64 baseline. Resolved the authenticated human body's absent AI relation as an invalid entity ID. The original 104319 graph and reference data establish the operand shapes. Later client disassembly corroborates the typed absence results. Fire score, decay and active AI relations remain open.
- Added ordered VM maps for authored local message tables and their typed key lookup. The 20-entry table in the Soldier startup graph is local to the VM. Map wire encoding still needs verification.
- Used the inherited state lifecycle and empty payload for the verified zero-valued state on the human owner branch. Other values remain unverified.
- Reduced tagged 104319 Soldier startup diagnostics from 8 to 5. The first remaining operation is `STU_22926252` at `08B6`, node `11`. Stock weapon attachment and original-client acceptance remain pending.
- Passed 308 public Rust tests, 59 tagged base-runtime checks and 55 tagged enriched-runtime checks. The untagged bundle also passed the owner startup regression. Cargo formatting, Clippy, documentation links, Git diff checks and isolated release server startup and shutdown passed.

#### Rust target tag state lifetimes

- Applied the single literal target-tag grant and suppression states from build 104319 to the owner body's shared tag lookup. State end and instance teardown release the effect. Overlapping supported effects preserve the authored base tags, and body replacement starts with fresh effects. A grant during an active suppression and changes to a foreign entity remain unverified.
- Verified the stock Soldier graph grants tag `0422` at `01C7`, node `96` with or without a base tag list. Its state uses the inherited empty payload. The tagged 104319 preflight drops from 5 diagnostics to 4. The first remains `STU_22926252` at `08B6`, node `11`. Stock weapon attachment and original-client acceptance remain pending.
- Clarified that the Python server stays frozen and is retired when Rust exceeds its verified coverage and passes cutover acceptance.
- Passed 311 public Rust tests, 59 tagged base-runtime checks and 55 tagged enriched-runtime checks. The untagged bundle also passed the owner startup regression. Cargo formatting, Clippy, documentation links, Git diff checks and isolated release server startup and shutdown passed.

#### Rust script instance exit and owner startup transitions

- Queued the operand-free instance exit after earlier same-time events. The normal action output still runs, and the instance teardown cancels later work and releases its descendants. A child exit completes the still-linked parent state when the authored flag permits it. Dynamic targets, named exits and active descendant ordering remain unverified in build 104319.
- Completed the direct-owner AI state through the same-time finish queue when the world confirms no AI control entity. Added the typed zero asset returned by the fieldless resource lookup. The 104319 graph shapes match the local archive references, and later client inspection corroborates the execution paths.
- The tagged Soldier startup retires instances 9 and 25 while retaining the allocated ID 26. Its preflight goes from 4 diagnostics to 1, the movement-record sampler at `01C7`, node `7`. Stock weapon attachment and original-client acceptance remain pending.
- Passed 314 public Rust tests, 59 tagged base-runtime checks and 55 tagged enriched-runtime checks. The untagged bundle also passed the owner startup regression. Cargo formatting, Clippy, documentation links, Git diff checks and isolated release server startup and shutdown passed.

#### Rust owner movement sampling

- Started the authored movement sampler from the same mover used for the selected body's spawn, then fed it actual posed input and collision results. Unposed script time retains the latest movement record.
- Reused the 104319 owner flags codec and updated only changed authored outputs. The regular mover provides stance, velocity, throttle, ground contact and jump facts. Scripted movement, foreign targets and linked sampler events still need support.
- Used the embedded standing record at fresh owner construction based on the later client's constructor. The exact 104319 startup context still needs original-client evidence. Tagged Soldier startup reaches the crouch effect action at `01C7`, node `74`. Stock weapon attachment and client acceptance remain pending.
- Passed 317 public Rust tests, 59 tagged base-runtime checks and 55 tagged enriched-runtime checks. The untagged bundle also passed the owner startup regression. Cargo formatting, Clippy, documentation links, Git diff checks and isolated release server startup and shutdown passed.

#### Rust owner projectile flight

- Routed authored predicted straight projectiles from the same posed shot stream as hitscan. Body creation advertises the authored lease blocks, and the worker sweeps each flight against the current opposing bot capsules and map geometry. Direct and splash impacts use the same health, notice and respawn logic as hitscan.
- Used the exact owner report carrying the matching volley state to confirm projectile aliases. Confirmations, including the no-report fallback, wait for the acknowledged body and possession. Explosion release waits for the projectile create acknowledgement. Body replacement stops the old flight and reliably retires its aliases without an explosion.
- The encrypted Practice Range fixture covers Helix's 40 direct and 80 splash damage, an unaffected ally in the flight path, duplicate input and lost confirmation recovery. The stock Soldier body still stops at the authored effect action at `01C7`, node `74`. Observer launch, scripted movement, healing fields and original-client presentation remain open.
- Passed 320 public Rust tests, 60 tagged base-runtime checks and 55 tagged enriched-runtime checks. The untagged bundle also passed the owner startup regression. Cargo formatting, Clippy, documentation links, Git diff checks and isolated release server startup and shutdown passed.
