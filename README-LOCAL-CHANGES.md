# ORPHEUS local development history

> Historical installation notes. Use the [current server overview](README.md) and [launcher guide](launcher/README.md) for the latest release, English entry-point names, and launcher appearance. Paths, artwork, and acceptance counts below describe earlier snapshots.

I set up ORPHEUS on Windows 11 to play the original **Overwatch 1 retail build 1.74.0.0.104319** locally. By the November 23, 2026 playtest, I could enter the Practice Range, select Reinhardt and move him. I used the inputs from that session to test the subsequent combat fixes with the game closed. I still need to check how those fixes look, sound and feel in the original client. [Detailed acceptance record](docs/STATE.md)

## From the first installation to the launcher

I connected the native Rust server to my existing Overwatch installation through the project's Windows relay and verified the executable against the known 104319 SHA-256. I started with the `orpheus-rust-runtime-target-tags-104319` pack. Its *runtime data* provides the StateScript graphs, map collision, rules and hero catalogs the server needs to run a room. I later prepared local packs for voices, King's Row, Zarya and Reinhardt. I used the Python branch for its extraction tools, retail client launcher and reference implementations. [Runtime guide](data/README.md) · [Native server guide](README.md#run-the-native-server)

| Entry point | What it starts |
| --- | --- |
| **ORPHEUS Launcher.exe** | The standard local setup. **Play** checks the files, starts the configured Rust server if needed and launches the original client. **Start server** starts the server on its own. |
| **Testar Reinhardt.lnk** | The separate **Reinhardt Playtest** profile, with the server and runtime used for the latest combat checks. Close the previous launcher instance before opening this shortcut. |
| `INICIAR_SERVIDOR_ORPHEUS.bat` / `INICIAR_SERVIDOR_ORPHEUS_BOTS.bat` | The standard Rust server. The second script also enables occasional ambient messages in General chat. |
| `INICIAR_OVERWATCH_ORPHEUS.bat` / `INICIAR_ORPHEUS_HEROIS.bat` | The first opens the client against the running server. The second uses the separate Python setup. |

I built an English-language C# WPF launcher using the original Tracer press artwork, the installed game's icon and Big Noodle Titling Oblique when available. It saves the client, server, runtime, relay, Python and state paths and provides file checks, logs and server controls. The optional web inspector is available at `http://127.0.0.1:3726/` when an inspector-enabled server starts on that port. Playing through the launcher requires no web page. [Launcher setup and verification](launcher/README.md)

**Keep `ORPHEUS-main` in this installation.** Both saved launcher profiles and the client batch file use `ORPHEUS-main\.venv\Scripts\python.exe`. An import check loaded `ow174.launcher.retail` from that folder's source tree. Removing the folder would break **Play** and the existing client scripts. The standard server batch file starts the Rust executable directly. [Launcher defaults](launcher/LauncherSettings.cs) · [Client startup code](launcher/LaunchSession.cs)

## Hero Gallery, chat and voice

- **Hero Gallery.** I checked both saved profiles against the skin catalog for all 32 playable heroes. The standard and Reinhardt Playtest profiles cover all 2,331 skins through 2,297 explicit grants and 34 additional template defaults. I verified ownership in the saved data. Equipping and rendering every skin in the retail Gallery remains untested. [Catalog](rust/src/catalog.rs) · [Ownership and equipment](rust/src/collection.rs)
- **Lobby and match chat.** I fixed when Rust sends the account features that enable chat entry, at login and again after the menu loads. An encrypted two-peer test verified General and Match membership, message delivery and the return to General after leaving a match. I also added optional ambient chat with eight fictional English-speaking handles and several minutes of quiet between exchanges about returning to OW1. The Enter key and chat display still need an original-client check. [Chat implementation and acceptance](docs/STATE.md#rust-text-chat-and-reinhardt-startup)
- **Hero and announcer voices.** I used the 104319 catalog and Python reference tests to identify ultimate cues for 17 heroes. In Rust, I tied reliable voice notices to the current speaker and listener bodies. An encrypted Rust room delivered Soldier: 76's Hello, Thanks, Acknowledge and Need Healing cues. The AI lobby delivered Athena's Prepare for Battle and Select Hero announcements. Audible playback, equipped voice lines, hero-selection dialogue and objective-linked announcements remain open. [Voice checks](docs/STATE.md#communication-wheel-and-objective-mode-reference)

## Practice Range, Soldier: 76 and shared combat

- **Bot death and respawn.** Rust keeps replicating a dead training bot through the script step that previously interrupted the room about five ticks after a kill, then creates its replacement. A fault in one bot is isolated from its peers. A 331-second original-client follow-up recorded a bot kill without a return to the lobby. The project also records a separate, client-confirmed fix for the crash in issue #121. [Playtest follow-up](docs/STATE.md#practice-range-playtest-follow-up)
- **Hit detection and feedback.** The two hostile bot types share one model. Their calibrated head and torso hit regions are independent of the movement capsule. Six reconstructed shots distinguished head hits, body hits and a miss. Rust stages nameplate updates after the client acknowledges the bot and mode, retries damage and death messages, and timestamps hit, critical-hit and elimination counters when the room settles damage. Kill feed defaults and both bot and player deaths have protocol coverage. Overhead bars were still missing in the last relevant client session. The revised bars, kill feed and sound effects await visual and audio confirmation. [Feedback and calibration evidence](docs/STATE.md#practice-range-playtest-follow-up)
- **Soldier's rifle and abilities.** I fixed an ammo loss when a round came due during a gap without a player pose. A 110-frame King's Row replay fired two separate taps, spent one round per tap and never entered reload. The owner also received the correct ammo and volley after a dropped update. Regression coverage includes the 900-frame Soldier replay, Sprint, Helix damage and projectile retirement. Biotic Field now reads the canister and deployed entity from the volley data. [Practice Range regressions](docs/STATE.md#practice-range-playtest-follow-up) · [King's Row rifle test](docs/STATE.md#local-play-vs-ai)
- **Ultimate charge.** The server connects settled damage to the hero's authored charge receiver. Soldier's prepared replay verified passive gain, additional charge on hits and an elimination, and the value sent back to the owner. A Reinhardt test dealt 20 damage and credited 20 points toward his 1,540-point meter. In a separate 32-hero test pack, 15 heroes entered the room and 14 completed the first 100 input frames. Healing credit and full-roster ability coverage remain open. [Shared charge rollout](docs/STATE.md#shared-combat-rollout) · [Reinhardt meter test](docs/STATE.md#earthshatter-and-ultimate-charge-in-isolated-104319-rooms)

## Play vs AI and the Python mode reference

I connected the three local Play vs AI cards to a **King's Row Skirmish** with one human, five allied bots and six opposing bots. All eleven bots use Soldier: 76 hero bodies and rifles. The queue can start without another human. Encrypted replays verified the match handoff, rosters, movement, damage and respawns on both teams. All three cards currently use the same AI behavior. Mixed hero teams and the original client's presentation remain open. [Local AI results](docs/STATE.md#local-play-vs-ai)

The Python reference passed 58 checks covering custom game startup, Assault (2CP), Control, Escort, Hybrid and match audio. Collision inputs and objective placements are available locally for Temple of Anubis, Lijiang Tower, Watchpoint: Gibraltar and King's Row. A full Rust custom-game round still needs objective progression, round transitions and results. [Mode-port status](docs/STATE.md#communication-wheel-and-objective-mode-reference)

## The eight Tanks

I tested all eight Tanks against the same input sequence. The first replay admitted Winston, Roadhog and Zarya. The other five stopped at selection. I corrected shared handling for yaw and pitch limits, typed stat references, and recovery after a hero script stops. A failed replacement keeps the previous body available. Reinhardt later passed selection and movement. [Original eight-Tank comparison](docs/STATE.md#tank-input-follow-up-with-the-local-104319-pack)

| Hero | Latest recorded outcome |
| --- | --- |
| D.Va | Selection still stopped at an unsupported action and persistent message registration. |
| Orisa | Persistent message registration still blocked selection. |
| Reinhardt | Selected and moved in the original client. The five combat abilities have individual results below. |
| Roadhog | The stat diagnostic cleared. Scoped rules produced a projectile request. The first ability still stopped at a raycast, and its damage remains unverified. |
| Sigma | Persistent message registration and a scripted child entity still blocked selection. |
| Winston | The direction expression now evaluates. Target tracking and two additional unsupported nodes still interrupted the first ability. |
| Wrecking Ball | Selection still stopped on stat, expression, script-target and tracking operations. |
| Zarya | Restored both triggers after the Particle Cannon regression. Eight scoped rules and the authored beam traces restored primary damage. One encrypted replay took a bot from 200 to 185.675 HP with the beam, then to 138.675 with secondary fire. A separate ground shot caused 23.5 self-damage and upward movement. The personal barrier still stops at `0244:8`. Weapon visuals, sound and HUD need a retail retest. |

## Reinhardt combat

I kept the existing 29-byte hero selection and corrected the aiming height to 1.80 m standing and 1.26 m crouched. In the first playtests, the hammer swung repeatedly to the same side and eventually stopped responding. In a later session I could swing again, but the hammer caused no damage. Charge ended almost immediately, the shield animation played without a shield, and one Fire Strike could lock the remaining abilities. I used those failures to build the following isolated checks. [Client observations](docs/STATE.md#november-23-live-reinhardt-retest-and-recorded-command-replay) · [Latest combat evidence](docs/STATE.md#reinhardt-combat-after-the-november-23-retail-playtest)

| Ability | What the server now does in the 104319 tests | Still open |
| --- | --- | --- |
| Rocket Hammer | Samples both sweep volumes, checks walls and applies 85 damage once per enemy per swing. Two bots each went from 200 to 115 to 30 to 0 HP. A fourth attack was accepted. Swing directions alternated 1, 2, 1, 2. An ally and an out-of-range enemy kept their HP. | Victim reaction at `00F8:1` and retail hit feedback. |
| Charge | Graph `007D` reaches travel state 36. Its movement modifiers take effect on the following command and produce 16.5 m/s. A room replay covered 28.22 m in 110 travel frames. A qualifying wall ends the drive. A failed frontal pin releases the weapon, and the next hammer and Charge inputs work. | Attaching and carrying a victim, pin damage against a wall, and the feel of travel in the client. |
| Fire Strike | The server creates the piercing projectile after wind-up, keeps its launch available for each recipient to acknowledge, and deals 100 damage to each of two aligned enemies before a wall. Repeated input during the six-second cooldown produces no second volley. The hammer stays available and Fire Strike fires again after cooldown. | Projectile rendering, sound and exact retail delivery timing. |
| Barrier Field | The extracted shield entity, collision receiver with 192 triangles and 1,600 base HP are identified. An unsuccessful cast now releases movement and weapon control so the player can swing again. | The shield still does not open or protect the player. Its raised attachment, replication, interception, destruction and regeneration remain unresolved. |
| Earthshatter | The travelling wave respects floor support and static walls. It deals 50 damage once per eligible target and reaches 20 m in 0.5 s. A separate test supplied the close-impact target directly and measured 250 damage. | Automatic close-impact selection, knockdown and recovery, dynamic shields and retail presentation. |

## Test results and roadmap

I recorded the local server's traffic and the inputs it received during the retail playtest. The latest recording contained 5,861 datagrams and 2,522 distinct command frames. I replayed those inputs to check whether the next hammer swing, Charge or Fire Strike remained available after a failed cast. The position and orientation of the raised shield still need a confirmed reference. [Retail session and replay findings](docs/STATE.md#reinhardt-combat-after-the-november-23-retail-playtest)

| Recorded validation | Result |
| --- | --- |
| Rust 1.85, `cargo test --locked --workspace --all-targets` | 977 passed, 0 failed, 189 ignored by default. [Workspace results](docs/STATE.md#reinhardt-combat-after-the-november-23-retail-playtest) |
| Focused 104319 checks | 22 passed, including six recorded input intervals with 3,615 commands, both Zarya fire modes, Soldier's Helix and Earthshatter. [Replay results](docs/STATE.md#reinhardt-combat-after-the-november-23-retail-playtest) · [Hammer and Charge tests](rust/src/game_replication/tests/practice_observation/hammer_contact.rs) |
| Python Reinhardt reference | Seven checks covered hammer contact, wall occlusion, piercing flight and pin behavior. Rust pin acceptance remains open. [Comparison and room tests](docs/STATE.md#reinhardt-combat-after-the-november-23-retail-playtest) |
| Reinhardt Playtest launcher | Verified the client, enriched pack and server binary (`b5991b18b7b8…`). The server started its lobby, match and RPC listeners on isolated loopback ports and shut down normally. [Startup record](docs/STATE.md#reinhardt-combat-after-the-november-23-retail-playtest) |

In the unified roadmap, **A** supplied the shared StateScript baseline. **A.5** delivered bot death, hit-region, ammo and feedback fixes, with on-screen acceptance still open. **B** has voice delivery, an AI Skirmish and prepared map inputs. **C** has shared damage, charge, projectile, collision and state handling, with full combat parity still in progress. **D** has individual Tank operations and regression coverage. The 32-hero roster still has unsupported abilities. [Roadmap and acceptance gates](docs/ROADMAP.md) · [Change-by-change log](CHANGELOG.md)
