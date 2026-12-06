# Local enriched combat, emote, voice & map-environment catalog export

Extracts the complete retail 1.74.0.0.104319 enriched gameplay catalogs in a single local CASC pass:

- `emote_aliases_174.json`, `emote_blend_trees_174.json` (`0xA5` `STUUnlock_Emote`)
- `emote_durations_174.json`, `emote_scalar_tracks_174.json`, `greeting_durations_174.json` (`0x15` `STUAnimCategory`, `0x21` `STUAnimBlendTreeSet`, `0x03` `STUModelComponent`)
- `combat_hurt_volumes.json` (1:1 engine multi-capsule hurtboxes from `STUModel.m_CB4D298D` / `STU_00066F4C`, with mover crouch ratios and posture transforms)
- `combat_voice_174.json` (Athena multikill announcer `2..6` cues + per-body hero and Training Bot hurt/death voice cues from `0x5F` `STUVoiceSet`)
- `map_environment_174.json` (baseline map lifecycle/hazards enriched with exact CASC `0x9F` health packs, jump pads, moving platforms, and OBB hazards)

Keep generated outputs outside the repository.
