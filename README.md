<p align="center">
  <img src="docs/assets/orpheus-server-overview.svg" alt="ORPHEUS: an Overwatch 1 native Rust server, targeting build 104319. Gameplay acceptance remains in progress." width="1200" />
</p>

# ORPHEUS · Server development notes

**An independent Rust dedicated server for Overwatch 1, retail build `1.74.0.0.104319`.** This workspace develops shared combat systems, authored StateScript execution, native replication, and the tooling needed to test them against the original client.

[Start playing](#start-playing) · [What's new](#whats-new) · [Hero work](#hero-by-hero) · [Verification](#verification) · [Known limitations](#known-limitations) · [Build](#build-and-development) · [Credits](CREDITS.md) · [Upstream](https://github.com/leafall903/ORPHEUS/tree/rust)

> **Current status:** all 32 heroes have selection and command-regression coverage. This does **not** mean all 32 kits are finished. The tables below distinguish measured mechanics and packet delivery from outstanding original-client behavior.

## Current verified server

| Item | Recorded result |
| :--- | :--- |
| Client target | Overwatch 1 `1.74.0.0.104319` |
| Server release | `962b8b2a6f` · December 6, 2026 |
| Rust toolchain | `1.85.0`, locked dependencies |
| Workspace tests | **1,352 passed**, **0 failed**, 344 ignored by default |
| Required prepared regressions | **45 passed**, explicitly executed |
| Supplemental prepared scenarios | Eight additional tests for Orisa, Reinhardt, Ana, and lateral Hook behavior |
| Runtime integrity | 42 manifest entries checked; authored graph data preserved |
| Startup | Native graph preflight, isolated server startup, and selected launcher preflight passed |
| Original-client acceptance | In progress; the latest release still needs visual retesting |

```text
SERVER_SHA256  962b8b2a6f595badb1c05199d46186bc947a77cfd5c5da8b4860099c4f46ca17
SOURCE_SHA256  a0f8f3a9a8ce071dc62c0857066e087df74dd6abd108103d24c1c291a33d249e
TARGET_BUILD   1.74.0.0.104319
```

These hashes describe the recorded gameplay build. This source export supplies `SOURCE_PACKAGE.json` and a per-file SHA-256 inventory in `SOURCE_MANIFEST.json`; executables must be compiled locally. Detailed acceptance remains in [STATE](docs/STATE.md), [ROADMAP](docs/ROADMAP.md), and the public behavior contracts.

## Start playing

This is a **source distribution**. For a fresh checkout, compile the executables and prepare the private runtime locally; neither the original game nor a generated runtime is bundled.

Install Git, Python 3.12+, Rust 1.85+ with the x64 MSVC Build Tools/Windows SDK, and the x64 .NET 8 SDK plus .NET 6 runtime for extraction. Add the .NET 10 SDK for the optional WPF launcher. Use your own compatible Overwatch 1 `1.74.0.0.104319` installation.

```powershell
cargo test --locked --workspace
cargo build --locked --release --bin orpheus_server --features inspector,lua-mods
python scripts/runtime.py build "C:\Games\Overwatch"
python scripts/runtime.py check --complete
& '.\Play ORPHEUS.bat' -GameExe "C:\Games\Overwatch"
```

The first runtime build obtains pinned open-source extraction tools and generates the required catalogs, collision, graph data and signing material locally. Keep the game, generated pack, caches and account state out of Git. It does not download the game.

**Play All Heroes.bat** uses the same native setup. **Start ORPHEUS Server.bat** and **Start ORPHEUS Server with Bots.bat** use server-only mode; bots depend on the selected game mode. Supply `-RuntimeDir` for a custom prepared pack. Machine-bound `.lnk` shortcuts and local release directories are intentionally not included.

The optional clean WPF launcher can be built with `scripts/publish_launcher.ps1`. Its Python client bridge is provided as source under `ORPHEUS-main/`; set up that environment and the relay as described in [GETTING_STARTED.md](GETTING_STARTED.md), then choose installation paths in **Settings**.

See [GETTING_STARTED.md](GETTING_STARTED.md) for complete setup and [GITHUB_UPLOAD.md](GITHUB_UPLOAD.md) for publication instructions. The recorded release hashes and historical results below are development evidence, not prebuilt artifacts supplied by this export.

## What's new

### Selection, spawning, and the Practice Range

- Shared startup, possession, and replacement handling let the 32-hero roster pass initial selection and switching checks. A rejected replacement preserves the previous body instead of stranding the player at selection.
- Hero switching is restricted by authored spawn-room rules. Prepared room data covers 210 rooms across 130 map variants; that inventory does not establish complete gameplay on every map.
- Practice Range spawn-boundary presentation and a visual ultimate refill station were added. Environmental falls produce death and respawn instead of leaving heroes alive below the map.
- Authored health-pack placements replaced provisional entries: the historical prepared inventory records 371 small and 258 large packs across 45 maps, with healing and respawn checks in the Practice Range.
- Training-bot death, replacement, and health updates retain valid script lifetimes and cumulative received health. Healing no longer produces false elimination feedback in the reported Moira scenario.

### Shared combat instead of isolated workarounds

- Damage, healing, status effects, temporary armor/shields, and charge credit follow shared room-owned combat paths and authored StateScript behavior.
- Target filtering distinguishes allies, enemies, self, range, line of sight, dead bodies, retired entities, and generation changes. Dead or retired targets no longer automatically terminate the caster's script.
- Authored recipient effects, completion messages, persistent messages, child-script lifetimes, ownership, and cleanup now have dedicated contracts and recovery controls.
- Barrier interception uses prepared receiver geometry and native health inputs. NPC-fire controls distinguish shield damage from damage to the protected body. A mechanically effective shield can still have an unresolved visual failure.
- Ultimate amplification and attribution preserve the firing weapon and separate boost sources. Native kill-feed fields are checked independently of the final icons displayed by the game.

### Projectiles, movement, and presentation

- Physical flight, wall contact, ricochets, scripted motion, expiry continuations, and terminal positions remain separate from client prediction and cosmetic effects.
- Roadhog's distant secondary shot retains its authored expiry fragmentation. The bounded pattern is emitted once at its physical endpoint; wall contact and absorption do not manufacture that expiry event.
- Reflected projectiles continue along the redirected trajectory with collision, damage, weapon identity, and deflector credit. Direct-fire projectiles avoid an extra world-space explosion effect.
- Model-local, bone-local, parent, and world transforms are handled separately. Prepared data includes 1,309 reference frames across 32 bodies; repeated casts and retirement are tested, not just the first creation.
- Stationary objects publish an admitted pose after a timed reveal. Objects with a declared StateScript component now receive presentation scripts without needing a barrier, flight, pull, or fuse classification.
- Reliable native animation/voice inputs, reactivation counters, and clocks are retained through retransmission. Delivered inputs are evidence of transport, not proof that the original client rendered or played them.

## Hero by hero

The following summarizes the development report. **Measured** means a recorded server or received-packet scenario; outstanding visuals, sound, timing, and untested abilities remain open.

### Tanks

| Hero | Recorded work | Remaining acceptance |
| :--- | :--- | :--- |
| **D.Va** | Mech selection, pilot ejection, one Self-Destruct explosion, pilot weapon, and Call Mech return cycle. | Original-client camera, model, animation, and complete kit retest. |
| **Orisa** | Halt launch/second-click stop and hostile pull; barrier health/interception; Supercharger aura, physical landing, and stable placement. The latest shared publication fix changes the installed device from zero received scripts to 2 chunks and 184 independently checked checkpoints. | Barrier remains reported invisible. Device placement, orb, weapon effects, audio, and boost-feed presentation need client retesting. |
| **Reinhardt** | Charge victim carry/wall impact and weapon recovery; Fire Strike; Earthshatter damage, knockdown, and recovery; barrier geometry/health; repeated owner/observer delivery and movement clocks. | Barrier remains reported invisible; shield stride and native effects need validation. Third-person camera/body visibility was confirmed. |
| **Roadhog** | Hook completion and victim motion; repeated secondary damage; far-shot fragmentation across original stationary targets; paired no-Hook controls and lateral placements. | Wall/stair cases remain under investigation. A real obstruction blocks the reproduced side pull and shot; the same living bot takes damage after caster-only repositioning. Native progress timing remains separate open work. |
| **Sigma** | Authored barrier height/pitch, launch, stop, recall, health inputs and interception; full Gravitic Flux lift/damage/slam/control-recovery scenario. | Barrier appearance, remaining receiver/expression details, Accretion impact presentation, and ultimate effects require original-client checks. |
| **Winston** | Jump Pack drive, airborne direction, cooldown/landing/recovery; Primal Rage impulses checked for duplicate application; barrier interception. | Jump/stride/camera feel, bubble rendering, and complete kit acceptance. |
| **Wrecking Ball** | Roster and command scenarios; mine projectile/object creation recorded. | Grapple anchoring, Adaptive Shield, mine lifetime/triggering, and the reported disappearing mines need focused acceptance. |
| **Zarya** | Particle Cannon/secondary fire observations; ally-barrier temporary tags, recipient effect, expiry and cleanup; shared projectile-wall handling. | Full absorption behavior, Graviton pull, and client presentation remain open. |

### Damage

| Hero | Recorded work | Remaining acceptance |
| :--- | :--- | :--- |
| **Ashe** | Dynamite fuse and shot-triggered explosion/burn scenarios; B.O.B. run, collision, landing, occlusion, damage and native firing events; repeated ultimate animation/voice inputs. The user confirmed B.O.B.'s running animation in an earlier build. | Fuse/explosion position, pointing gesture, repeated cues, and visible B.O.B. gunfire still need original-client confirmation. |
| **Bastion** | Selection and command-level firing/configuration observations. | Injured Self-Repair and Tank-configuration scenarios; no complete kit acceptance. |
| **Cassidy** | Flashbang stun application, renewal, and expiry on a bot; primary/secondary damage observations. | Deadeye acquisition and final firing need dedicated scenarios. |
| **Doomfist** | Historical ability measurements remain in the report. | **Meteor Strike is excluded from this repair scope** so separately maintained work can be integrated. Historical tests do not approve its current client behavior. |
| **Echo** | Basic Duplicate cycle: copy Soldier, fire the copied weapon, return to Echo, and fire again. | Full previous-health, authored-clock, copied-modifier, and presentation parity. |
| **Genji** | Dash distance/cooldown/elimination reset; finite airborne climb budget and landing rearm even with inactive controllers; native pose lifetimes; physical Deflect paths with hit/kill credit and wall controls. | Exact native mantle/path admission, remaining climb trajectory differences, rendered animation, and complete Dragonblade acceptance. |
| **Hanzo** | Dragonstrike continuation, received dragon inputs and damage behind cover; Sonic Arrow team reveal. | Visible dragons, damage audio, Storm Arrows, and remaining native transition profiles. |
| **Junkrat** | RIP-Tire possession, steering, detonation, damage, original-killer attribution, and return to the same body/weapon; independently decoded controlled camera inputs. | Tire model, engine/voice/explosion effects, trap visibility, and additional destruction/expiry cases. |
| **Mei** | Wall preview versus five physical pillars; animation lifetime/retirement; Cryo attachment/healing; Blizzard throw/contact, cold accumulation, freezing, firing/movement suppression and recovery. | Rendered wall height, Cryo enclosure, snow/model/audio, and perceived start timing remain open after client reports. |
| **Pharah** | Primary damage and movement observations. | Reported invisible rockets, Concussive Blast displacement, and full kit acceptance. |
| **Reaper** | Primary/ultimate damage observations and command coverage. | Wraith protection and Shadow Step arrival require focused scenarios. |
| **Soldier: 76** | Rifle/ammo delivery, Sprint, Helix flight/damage/retirement, authored Biotic Field deployment, and charge-credit foundations. | Complete Tactical Visor acquisition, visuals/audio, and remaining kit acceptance. |
| **Sombra** | EMP shield removal and five-second ability suppression; Translocator identity, collision, placement, recall, weapon recovery and loss/delay schedules. Original low-health passive reveal is preserved. | Flight/teleport animation continuity and broader Hack/Stealth/client presentation. |
| **Symmetra** | Placement confirmation and Photon Barrier lifetime; admitted pet pose/movement delivery. | Barrier blocking/rendering, turret behavior, beam animation, and complete kit acceptance. |
| **Torbjörn** | Selection and command coverage. | Turret construction/fire and Molten Core damage areas need dedicated acceptance. |
| **Tracer** | Selection, firing and Blink command observations. | Recall position/health restoration and Pulse Bomb explosion damage need dedicated acceptance. |
| **Widowmaker** | Infra-Sight grants the authored reveal to the caster's team for enemies behind cover, with ally/opponent controls and expiry. | Original-client silhouettes, grapple delivery, and complete kit acceptance. |

### Supports

| Hero | Recorded work | Remaining acceptance |
| :--- | :--- | :--- |
| **Ana** | Sleep/wake-on-damage, Nano application/modifiers/charge consumption, repeat counters/cues, and complete grenade launch-key/order checks. Ready/empty-charge and relation-filter controls are captured. | Invisible grenade jar and missing ready-Nano markers remain open; native source-provider, local targeting, model, and audio execution need further evidence. |
| **Baptiste** | Healing grenade direct/ground checks; Immortality Field's friendly health floor/expiry; Matrix crossing doubles measured damage 72→144 and healing 70→140, with geometry and expiry controls. | Original-client device/Matrix appearance and kill-feed presentation. Recipient-provider coverage is not complete. |
| **Brigitte** | Flail damage, barrier health/interception, Rally armor grants/expiry and target-selection inputs. | Inspire and Repair Pack healing/context execution remain open; HUD markers and shield appearance require client checks. |
| **Lúcio** | Wall ride/release, speed aura and Amp range/team controls; Sound Barrier grants and decay. | Original-client wall animation, movement feel, and complete support-kit acceptance. |
| **Mercy** | Shared healing-path scenarios and roster coverage. | Complete staff damage boost, Resurrection, and individual kit acceptance. |
| **Moira** | Healing without false eliminations, healing/damage orb ricochets, moving beam contact, and reported Coalescence damage/healing scenarios. | Original-client beam direction, orb collision/effect appearance, and full kit acceptance. |
| **Zenyatta** | Transcendence healing/range/team controls and self-invulnerability/expiry; Harmony/Discord transfers; charged native orb delivery; eligibility/binding checks. | Reported incomplete target indicators, gestures, floating orbs, and charged-shot presentation remain open. |

## Verification

<img src="docs/assets/verification-history.svg" alt="Recorded Rust test passes from 1,198 to 1,352 across nine release snapshots. Test counts do not measure hero completion." width="1200" />

The chart records historical test counts. Suites and assertions changed between releases; it is not a performance benchmark or a percentage of finished abilities. [Chart data](docs/assets/verification-history.json) · [Rebuild the SVGs](scripts/render_readme_graphics.py)

```mermaid
flowchart LR
    A["Real State/UDP input"] --> B["Authored StateScript cast"]
    B --> C["Room ECS + collision"]
    C --> D["Measured health / motion / lifetime"]
    D --> E["Received native packets"]
    E --> F["Independent 104319 reader"]
    F --> G["Headless evidence"]
    G -.-> H["Original client: image, audio, HUD, camera"]
```

The test method now requires real cast ingress, measured effects, negative controls and generation-safe targets. An ACK, spent ultimate meter, created entity, or uninterrupted script is insufficient by itself.

- Keep the first failing capture and its source/executable/runtime identity.
- Distinguish a corrected test prerequisite from a production fix.
- Check repeated casts, release/recast, expiry, death, switching, and relevant loss/delay schedules.
- Require nonempty presentation receipts and native checkpoints; an empty receiver matching empty expectations cannot pass.
- Compare actual settled and received health, movement, ownership and attribution.
- Reject missing/zero selected tests, timeouts, decoder failures, incomplete required catalogs and changed inputs.
- Promote only the matching tested source, release executable, runtime, runner, readers and supplemental inputs.

Examples from the report include 1,078 independently decoded Genji checkpoints, 728 Reinhardt context checkpoints, 1,540 Mei wall chunks, and the Orisa device's zero-publication RED followed by 184 checked checkpoints. These figures belong to their named scenarios; they are not counts of fully accepted abilities.

See [the regression guide](docs/HERO_REGRESSION_TESTING.md) and [behavior contracts](docs/BEHAVIOR_CONTRACTS.md).

## Known limitations

The highest-priority original-client reports remain **Reinhardt/Orisa shield visibility, Orisa device placement after the publication fix, Ana grenade/target indicators, Zenyatta markers, Junkrat tire presentation, Ashe/B.O.B. cues, and Mei ice presentation**. Side Hook behavior near obstacles and exact native movement timing still need targeted work.

Other open work includes full Echo duplication parity, some recipient/context providers, precise NPC attachment data, native statistics/mode services, receiver aggregation/filter semantics and complete individual-kit validation. Five recorded recipient diagnostics across two unsupported capabilities remain tracked. The latest test passes do not erase earlier player reports.

The original client startup/resource failure was separately reported resolved by the user. That confirms startup only. Current gameplay validation leaves the installed client/CASC untouched, and Doomfist's ultimate remains excluded from further changes in this repair scope.

## Architecture

```mermaid
flowchart TB
    Client["Original 104319 client"] <--> Wire["orpheus-wire / lobby / replication"]
    Wire <--> Room["Rust-authoritative room ECS"]
    Data["Prepared map + hero + mode data"] --> Room
    Room <--> VM["orpheus-statescript"]
    Room <--> Physics["orpheus-collision"]
    Room -.-> Inspector["Optional local inspector"]
    Room <--> Mods["Optional sandboxed Lua"]
```

| Location | Responsibility |
| :--- | :--- |
| `rust/src/` | Native server, room authority, combat, lobby and replication |
| `rust/crates/statescript/` | Graph loader, expression evaluator, VM and native script codecs |
| `rust/crates/collision/` | Prepared collision caches, spatial queries and contact solver |
| `rust/crates/wire/` | Framing, cipher, bit readers/writers and protocol codecs |
| `rust/crates/runtime/` | Prepared runtime validation and packing |
| `fixtures/behavior/` | Synthetic behavior contracts |
| `launcher/` | Windows C# WPF launcher |
| `relay/` | Local client connection relay |

The web inspector and sandboxed Lua tooling are optional development features; see [the native architecture](docs/NATIVE_SERVER_ARCHITECTURE.md) and [Lua API](docs/LUA_MOD_API.md). The Python tree remains a reference/tooling dependency for the existing local client bridge, rather than the active gameplay authority.

## Build and development

Public synthetic tests do not require game assets:

```powershell
cargo test --locked --workspace
cargo check --locked --workspace --all-targets --features inspector,lua-debug
cargo build --locked --release --bin orpheus_server --features lua-debug
```

The recorded MSRV is Rust **1.85.0**. Windows builds use the x64 MSVC toolchain and Windows SDK. Prepared integration scenarios additionally require a valid local runtime for build `104319`; default ignored tests are not automatically executed by the workspace command.

Build the launcher with the **.NET 10 SDK**:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\publish_launcher.ps1
```

The publish directory contains `ORPHEUS Launcher.exe`, the project `LICENSE`, `CREDITS.md`, and accompanying .NET notices. Keep those notices with a distributed launcher. Existing client/relay/runtime paths remain configurable in **Settings**. See [the runtime guide](data/README.md) for preparing data from your own compatible installation.

Regenerate the README graphics with Python 3:

```powershell
python scripts/render_readme_graphics.py
```

## License and credits

ORPHEUS source is distributed under the [MIT license](LICENSE). Preserve its copyright and permission notices in copies and distributions:

```text
Copyright (c) 2026 Arlecchino
Copyright (c) 2026 leafall903 and ORPHEUS contributors
```

Project maintenance, original research, contributors including **[memcpy](https://github.com/memorycpy)**, and third-party foundations are credited in [CREDITS.md](CREDITS.md). Dependencies retain their own licenses. The project's MIT license does not replace the terms applying to the original game or separately obtained assets.

ORPHEUS is an independent research and preservation project, unaffiliated with Blizzard Entertainment. [Contributing](CONTRIBUTING.md) · [Detailed status](docs/STATE.md) · [Roadmap](docs/ROADMAP.md)
