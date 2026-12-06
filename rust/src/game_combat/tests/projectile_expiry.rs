use super::*;
use crate::{game_clock::TICK_PERIOD, mover_settings::MoverCatalog, script_init::ShotEvent};
use serde_json::{Value as Json, json};

fn contract() -> Json {
    serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/projectile-expiry-continuation-v1.json"
    ))
    .unwrap()
}

fn pattern(fields: &Json, forward: Vec3) -> Option<crate::script_enemy::ProjectilePattern> {
    crate::script_enemy::projectile_pattern_with_critical(
        fields,
        forward,
        &ShotEvent {
            entity: 77,
            instance: 7,
            graph: 42,
            raw_state: 3,
            frame: FIXTURE_CONTEXT.tick,
            time_ms: 0,
            activation: 1,
            activation_ms: 0,
            ordinal: 0,
        },
        3,
        2.0,
        &mut |v| crate::script_expr::evaluate(v, &mut crate::script_expr::EmptyContext),
    )
}

fn parent(owner: BodyId, direction: Vec3, lifetime: f64) -> AdmittedFlight {
    let case = contract();
    let mut parent = flight_fixture(owner, 10.);
    parent.launch_frame = FIXTURE_CONTEXT.tick;
    parent.expiry_volley = pattern(&case["input"]["child_fields"], direction);
    assert!(parent.expiry_volley.is_some());
    parent.flight = ProjectileFlight::new(
        ProjectileBallistics {
            speed: 10.,
            lifetime,
            max_distance: None,
            terrain_rebound: None,
            terrain_radius: 0.,
            radius: 0.,
            definition: None,
            direct: Some(HitDefinition {
                tags: crate::script_init::HitTags::EMPTY,
                amount: 10.,
                critical: 1.,
                loadout: None,
                falloff: None,
            }),
            blast: None,
        },
        [0., 1., 0.25],
        direction,
        Some(FIXTURE_CONTEXT.tick),
    )
    .unwrap();
    parent.flight.source_volley = Some(ShotEvent {
        entity: owner.entity,
        instance: 7,
        graph: 42,
        raw_state: 3,
        frame: FIXTURE_CONTEXT.tick,
        time_ms: 0,
        activation: 1,
        activation_ms: 0,
        ordinal: 0,
    });
    parent
}

#[test]
fn expiry_spawns_player_children_at_physical_point_once_with_distinct_tokens() {
    let case = contract();
    let ground = fixture_ground();
    let movers = MoverCatalog::default();
    let queries = BotQueries::new(false, &movers, &ground, None);
    let owner = BodyId {
        entity: 77,
        generation: 1,
    };
    let mut room = RoomSimulation::new(Vec::new()).unwrap();
    let launch = parent(owner, [0., 0., 1.], 0.02);
    let parent_token = launch.token;
    let parent_shot = launch.flight.source_volley;
    let context = ShotContext {
        tick: FIXTURE_CONTEXT.tick + 3,
        now: FIXTURE_CONTEXT.now + TICK_PERIOD * 3,
        ..FIXTURE_CONTEXT
    };
    let (outcomes, hits) = room
        .advance_projectiles(&queries, 7, owner, vec![launch], context, |_| true)
        .unwrap();
    assert!(hits.is_empty());
    assert!(
        matches!(outcomes.as_slice(),[FlightOutcome::Ended{token,impact:false,..}] if *token==parent_token)
    );
    let children = &room.projectiles[&7].order;
    assert_eq!(
        children.len(),
        case["expected"]["expiry_children"].as_u64().unwrap() as usize
    );
    let flights: Vec<_> = children
        .iter()
        .map(|h| room.world.get::<AdmittedFlight>(*h).unwrap())
        .collect();
    assert_ne!(flights[0].token, flights[1].token);
    for child in flights {
        assert_ne!(child.token, parent_token);
        assert!(child.expiry_volley.is_none());
        assert_eq!(child.flight.source_volley, parent_shot);
        assert_eq!(child.launch_frame, FIXTURE_CONTEXT.tick);
        let point = child.flight.position();
        let wanted: Vec3 =
            serde_json::from_value(case["expected"]["physical_origin"].clone()).unwrap();
        for i in 0..3 {
            assert!((point[i] - wanted[i]).abs() < 1e-7);
        }
        assert!(
            child.presentation.is_none(),
            "the parent alias cannot be used for a child"
        );
    }
    let context = ShotContext {
        tick: context.tick + 1,
        now: context.now + TICK_PERIOD,
        ..context
    };
    let (outcomes, hits) = room
        .advance_projectiles(&queries, 7, owner, Vec::new(), context, |_| true)
        .unwrap();
    assert!(outcomes.is_empty() && hits.is_empty());
    assert_eq!(
        room.projectiles[&7].order.len(),
        2,
        "no recursive or repeated parent emission"
    );
}

#[test]
fn wall_and_actor_contact_do_not_emit_expiry_volley() {
    let ground = fixture_ground();
    let movers = MoverCatalog::default();
    let queries = BotQueries::new(false, &movers, &ground, None);
    let owner = BodyId {
        entity: 77,
        generation: 1,
    };
    for wall in [true, false] {
        let mut room = RoomSimulation::new(if wall { Vec::new() } else { fixture_bots() }).unwrap();
        let direction = if wall { [-1., 0., 0.] } else { [1., 0., 0.] };
        let launch = parent(owner, direction, 0.2);
        let context = ShotContext {
            team: 0,
            tick: FIXTURE_CONTEXT.tick + 20,
            now: FIXTURE_CONTEXT.now + TICK_PERIOD * 20,
            ..FIXTURE_CONTEXT
        };
        let (outcomes, _) = room
            .advance_projectiles(&queries, 7, owner, vec![launch], context, |_| true)
            .unwrap();
        assert!(
            matches!(
                outcomes.as_slice(),
                [FlightOutcome::Ended { impact: true, .. }]
            ),
            "wall={wall}"
        );
        assert!(room.projectiles.get(&7).is_none(), "wall={wall}");
        assert_eq!(room.next_continuation_projectile, 0, "wall={wall}");
    }
}

#[test]
fn authored_pattern_is_bounded_and_reorients_to_the_current_carrier_direction() {
    let mut case = contract();
    let fields = &mut case["input"]["child_fields"];
    let children: Vec<_> = pattern(fields, [0., 0., 1.])
        .unwrap()
        .launch_continuation([11., 2., 3.], [-1., 0., 0.], 9)
        .collect();
    assert_eq!(children.len(), 2);
    for child in children {
        assert_eq!(child.position(), [11., 2., 3.]);
        assert_eq!(child.velocity(), [-20., 0., 0.]);
        assert_eq!(child.direct_profile_amount(), Some(7.));
    }
    fields["m_numProjectilesPerShot"]["m_value"] = json!(33);
    fields["m_5EC1EB38"]["m_0D30E40C"][0]["m_B19BD35D"]["m_value"] = json!(33);
    assert!(pattern(fields, [0., 0., 1.]).is_none());
}
