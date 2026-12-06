use super::*;
use crate::script_expr::VelocityQuery;

struct PoseWorld {
    velocity: [f64; 3],
    operations: Vec<VelocityOp>,
}

impl World for PoseWorld {
    fn entity_variable(&mut self, _: u32, _: u32) -> Option<Value> {
        None
    }

    fn admits_generic_player_runtime(&self, _: Site) -> bool {
        true
    }

    fn position(&mut self, _: u32) -> Option<[f64; 3]> {
        Some([0.; 3])
    }

    fn entity_velocity(&self, _: u32) -> VelocityQuery {
        VelocityQuery::Present(self.velocity)
    }

    fn apply_velocity_ops(&mut self, _: Site, _: u32, operations: &[VelocityOp]) -> bool {
        self.operations.extend_from_slice(operations);
        true
    }
}

fn pose_component(placement: &Json, case: &Json, world: &mut PoseWorld) -> Component {
    let position = placement["node"].as_u64().unwrap() as u16;
    let graph_id = placement["graph"].as_u64().unwrap() as u32;
    let mut fixture = graph(
        graph_id,
        vec![
            node(
                0,
                "STUStatescriptEntry",
                None,
                json!({"m_outPlug":plug(&[(position,"m_beginPlug")],&[])}),
            ),
            node(
                position,
                "STU_54A1A6B6",
                Some(0),
                json!({
                    "m_0D0DCEF0":var(1630,false),
                    "m_FB4A1297":var(1631,false),
                    "m_8BC5C3EF":{"$":"STUConfigVarHardPoint","m_hardPoint":"0x0DC000000000000A"},
                    "m_B4B3486A":case["input"]["smoothing"],
                    "m_5CF4834B":{"$":"STUConfigVarVec3","m_value":{"X":0,"Y":1,"Z":1}}
                }),
            ),
        ],
        json!([position]),
        json!([0]),
    );
    fixture["items"] = json!(position + 1);
    Component::start(
        Arc::new(store(vec![fixture])),
        614,
        Variables::new(),
        vec![Root::new(1, graph_id)],
        0,
        world,
        MAX_INIT_WORK,
    )
    .unwrap()
}

fn run_pose_case(restart: bool) {
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/statescript-wall-pose-control-v1.json"
    ))
    .unwrap();
    let initial: [f64; 3] =
        serde_json::from_value(case["input"]["initial_velocity"].clone()).unwrap();
    for placement in case["input"]["placements"].as_array().unwrap() {
        let mut world = PoseWorld {
            velocity: initial,
            operations: Vec::new(),
        };
        let mut component = pose_component(placement, &case, &mut world);
        for frame in 1..=case["input"]["frames"].as_u64().unwrap() as u32 {
            if restart && frame == 61 {
                component.debug_end_state(1, 0, &mut world).unwrap();
                component.begin_state(1, 0, &mut world).unwrap();
            }
            component
                .advance_command(
                    Command {
                        frame,
                        buttons: orpheus_wire::commands::JUMP,
                        ..Default::default()
                    },
                    &mut world,
                )
                .unwrap();
            assert!(
                component.snapshot().unwrap().instances[&1].states[&0].active,
                "the authored pose state must remain available to the native consumer"
            );
        }
        assert!(
            world.operations.is_empty(),
            "a native wall pose state must not invent an impulse, including on restart: {:?}",
            world.operations
        );
        assert_eq!(
            world.velocity, initial,
            "pose lifetime must preserve independent movement"
        );
        assert!(component.snapshot().unwrap().diagnostics.is_empty());
    }
}

#[test]
fn native_wall_pose_state_does_not_apply_a_jump_impulse() {
    run_pose_case(false);
}

#[test]
fn native_wall_pose_state_reentry_preserves_independent_velocity() {
    run_pose_case(true);
}
