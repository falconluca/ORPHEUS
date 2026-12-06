"""In-match hero voice playback.

When a player spawns, the server makes the player's own body statescript enter one of the hero's
voice-stimulus states, and the client plays the bark. No new wire message is needed: a voice stimulus
rides the body's ordinary statescript frames.

How a bark reaches the client:
- A voice stimulus is a statescript state, STU_40E05F6B (the client's STUConfigVarVoiceStimulus,
  0x819B1577). Its m_stimulus holds a voice-stimulus GUID (0x0EE0...); when the client's copy of the body
  runs that state on, it plays the hero's line for that stimulus (the hero data picks the actual sound and
  its variations). This legacy spawn-bark policy uses a passive server state. Strict authored mission
  scripts use the native shared VoiceStimulus callbacks with explicit voice services and a poll phase.
- The server runs the body's statescript (ow174/game/script) and sends the owner an H=1 frame each tick
  with every state that is on and is neither client-only nor server-only (graph.py). So a *networked*
  voice stimulus that the server turns on is carried to the owner's client in the next frame, exactly like
  any other state, and the client plays it. Other clients get it the same way through the body's remote
  frames (observers.py).
- A hero's voice graphs are subscripts of its body (reached from the body's graphs through SubScript
  nodes), so they are already live instances of the body's statescript component at the spawn. We pick a
  networked stimulus among them and begin it.

Verification uses tests/runtime/test_game_voicelines.py and the client model in
tests/runtime/test_script_driver.py.
- Beginning a networked voice stimulus on a spawned body gets it into the owner frame; the client model
  reads the frame whole (no crash) and ends with the state on, then off once we end it, staying in step
  with the server throughout. Checked for every hero that has such a stimulus.
- The heroes that have one: the server can bark for them. The rest have no networked voice stimulus in
  their body statescript at the spawn (their spawn chatter is driven entirely by the client's own voice
  component, which the server does not reach), so for them this is a no-op. `heroes_with_lines()` lists
  the ones that work.

What is NOT verified: that the chosen stimulus is the line retail plays on spawn, and that the audio
sounds right in the real client. This spawn-bark policy has no original-client acceptance. We pick the
first networked stimulus the hero has unless `PREFERRED_STIMULUS` names one; fill that table in
(a hero GUID -> a 0x0EE0 stimulus GUID)
once you have heard the lines in the game and want a particular one.
"""

import json
import logging
from functools import lru_cache

from ow174.paths import DATA_DIR, PLAYER_VOICE_DATA

log = logging.getLogger("ow174.game")

VOICE_CLASS = "STU_40E05F6B"  # STUConfigVarVoiceStimulus holder; the state that plays a bark on the client
TALON_HIT_NOTICE = 27500
TALON_HIT_STIMULUS = 0x0EE00000000009F7
TALON_HIT_LINE = 0x076000000000ACB3  # Each 104319 Talon voice set resolves this key to its own clip.
TALON_HIT_HEROES = frozenset(0x02E0000000000000 | hero for hero in (0x01AC, 0x01CE, 0x01B8, 0x01BB, 0x01BA))
HEAVY_CHARGE_STIMULUS = 0x0EE00000000009F0
HEAVY_CHARGE_LINES = (0x076000000000AE7B, 0x076000000000AE7C, 0x076000000000AE7E, 0x076000000000AE87)

# Turn the feature off here to stop all spawn barks.
VOICE_LINES = True
# How long the stimulus state stays on before the server ends it (a one-shot bark; the client starts the
# line when the state turns on). Long enough for any line; leaving it on does no harm (the client stays in
# step either way), ending it just keeps the body's state tidy.
BARK_SECONDS = 4.0
# hero GUID (the 02E...) -> the voice-stimulus GUID (0x0EE0...) to play on spawn, overriding the default
# "first networked stimulus" pick. Empty by default; add entries once you have picked lines in the game.
PREFERRED_STIMULUS: dict[int, int] = {}

@lru_cache(maxsize=1)
def player_voice_catalog():
    path = DATA_DIR / PLAYER_VOICE_DATA
    if not path.is_file():
        return {}
    with path.open(encoding="utf-8") as source:
        return json.load(source)


def _voice_key(guid: int) -> str:
    return f"0x{guid:016X}"


def talon_hit(shooter, victim) -> None:
    """Send the shooter a native spatial voice request once per Talon reaction."""
    if victim.hero not in TALON_HIT_HEROES:
        return
    _talon_voice(shooter, victim, TALON_HIT_STIMULUS, TALON_HIT_LINE)


def heavy_charge(viewer, source, activation: int) -> None:
    """Cycle through the four authored 104319 Heavy Assault charge lines."""
    line = HEAVY_CHARGE_LINES[(activation - 1) % len(HEAVY_CHARGE_LINES)]
    _talon_voice(viewer, source, HEAVY_CHARGE_STIMULUS, line)


def _talon_voice(viewer, source, stimulus: int, line: int) -> None:
    queue_voice_notice(viewer, source.entity, stimulus, line, anchor=source.entity)


def queue_voice_notice(
    viewer, source: int, stimulus: int, line: int, *, anchor: int | None, listener: int | None = None,
) -> int | None:
    client = getattr(viewer, "client", None)
    if client is None:
        return
    return client.queue_combat_notice(anchor, TALON_HIT_NOTICE, {
        "+0x78": {"+0x0": source},
        "+0x7C": {"+0x0": viewer.body if listener is None else listener},
        "+0x80": {"+0x0": 0 if listener == 0 else 0xFFFFFFFF},
        "+0x88": stimulus,
        "+0x90": line,
        "+0x98": 0,
        "+0xA0": 0,
    })


def _candidates(body_script) -> list[tuple[object, int, int | None]]:
    """(instance, m_states index, stimulus GUID) of every networked voice stimulus live in the body's
    statescript: a state that is a voice stimulus and is neither client-only nor server-only, so an owner
    frame carries it to the client."""
    found = []
    for instance in body_script.component.instances.values():
        for index, node in enumerate(instance.graph.states):
            if node is None or node.cls != VOICE_CLASS or not node.is_networked:
                continue
            cfg = node.fields.get("m_stimulus")
            stimulus = cfg.get("m_voiceStimulus") if isinstance(cfg, dict) else None
            found.append((instance, index, _guid(stimulus)))
    return found


def _guid(value) -> int | None:
    if isinstance(value, str) and value.startswith("0x"):
        try:
            return int(value, 16)
        except ValueError:
            return None
    return value if isinstance(value, int) else None


def _pick(body_script) -> tuple[object, int] | None:
    """The voice stimulus to play on this body: the one named for its hero in PREFERRED_STIMULUS, else the
    first networked stimulus it has. None when the hero has none."""
    candidates = _candidates(body_script)
    if not candidates:
        return None
    wanted = PREFERRED_STIMULUS.get(body_script.hero)
    if wanted is not None:
        for instance, index, stimulus in candidates:
            if stimulus == wanted:
                return instance, index
    instance, index, _ = candidates[0]
    return instance, index


def heroes_with_lines(bodies=None) -> dict[int, str]:
    """hero GUID -> name for the heroes a spawn body has a networked voice stimulus for (the ones this can
    bark for). Reads the statescript data, so it is a plain lookup, no match needed."""
    from ow174.game.script import graph as graphs
    from ow174.game.script.driver import BodyScript

    out = {}
    for body in (bodies or graphs.bodies()).values():
        hero = int(body["hero"], 16)
        try:
            script = BodyScript(hero, 0xA0000101, 1000)
        except ValueError:  # the driver's "no statescript data for the hero"
            continue
        if _candidates(script):
            out[hero] = body["name"]
    return out


class VoiceLines:
    """A match's player voice notices and timed spawn barks."""

    def __init__(self, match) -> None:
        self.match = match
        self.pending: list[tuple[float, object, object, int]] = []  # (end, body_script, instance, index)

    def wheel(self, body: int, identifier: int) -> None:
        catalog = player_voice_catalog()
        self._play_criterion(catalog, body, _voice_key(identifier), directed=True)

    def ultimate(self, body: int, identifier: int) -> None:
        catalog = player_voice_catalog()
        criterion = _voice_key(identifier)
        if criterion in catalog.get("ultimate_criteria", ()):
            self._play_criterion(catalog, body, criterion, directed=False)

    def _play_criterion(self, catalog, body: int, criterion: str, *, directed: bool) -> None:
        stimuli = catalog.get("criteria", {}).get(criterion, ())
        if not stimuli:
            return
        speaker = self.match._message_player(body)
        if speaker is None:
            return
        for stimulus in stimuli:
            if self._player_cue(catalog, speaker, int(stimulus, 16), team_only=True, directed=directed):
                break

    def equipped(self, body: int, effect: int) -> bool:
        catalog = player_voice_catalog()
        stimulus = catalog.get("equipped", {}).get(_voice_key(effect))
        if stimulus is None:
            return False
        speaker = self.match._message_player(body)
        return speaker is not None and self._player_cue(catalog, speaker, int(stimulus, 16), team_only=False)

    def _player_cue(self, catalog, speaker, stimulus: int, *, team_only: bool, directed: bool = True) -> bool:
        base_set = catalog.get("heroes", {}).get(_voice_key(speaker.hero.guid))
        if base_set is None:
            return False
        skin_sets = catalog["skins"].get(_voice_key(speaker.skin[0]), {})
        voice_set = catalog["sets"].get(skin_sets.get(base_set, base_set), {})
        variants = voice_set.get(_voice_key(stimulus), ())
        if not variants:
            return False
        choice = 0
        if len(variants) > 1:
            choice = self.match.environment.randbelow(len(variants), callsite="voice.player_line")
        line = int(variants[choice], 16)
        for viewer in self.match.players:
            if viewer.gone or not self.match._shown(viewer):
                continue
            ally = viewer is speaker or (not self.match.game_map.free_for_all and viewer.team == speaker.team)
            if not team_only or ally:
                self.match.ensure_remote_body(viewer, speaker)
                queue_voice_notice(
                    viewer, speaker.body, stimulus, line, anchor=speaker.body,
                    listener=None if directed else 0,
                )
        return True

    def spawned(self, player, now: float) -> None:
        """Play the player's spawn line. A no-op when the feature is off, the player has no body script, or
        the hero has no networked voice stimulus."""
        if not VOICE_LINES:
            return
        script = player.body_script
        if script is None or script.retired:
            return
        try:
            picked = _pick(script)
            if picked is None:
                return
            instance, index = picked
            state = instance.state(index)
            if state is None or state.active:
                return
            state.begin()
            self.pending.append((now + BARK_SECONDS, script, instance, index))
            log.info("[game] %s: %s voice line on spawn", self.match.label(), player.name)
        except Exception:
            log.exception("[game] %s: %s's spawn voice line failed", self.match.label(), player.name)

    def expire(self, now: float) -> None:
        """End the barks whose time is up. A body that has gone (retired on a respawn or hero switch) is
        dropped without ending anything: its states went with it."""
        for item in list(self.pending):
            end, script, instance, index = item
            if script.retired:
                self.pending.remove(item)
                continue
            if now < end:
                continue
            self.pending.remove(item)
            try:
                state = instance.state(index)
                if state is not None and state.active:
                    state.end(True)
            except Exception:
                log.exception("[game] %s: ending a spawn voice line failed", self.match.label())
