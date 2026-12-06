use super::*;
use crate::script_expr::Scope;

struct ContactWorld {
    contact: bool,
    velocity: [f64; 3],
    operations: Vec<VelocityOp>,
}

impl World for ContactWorld {
    fn entity_variable(&mut self, _: u32, _: u32) -> Option<Value> {
        None
    }
    fn admits_generic_player_runtime(&self, _: Site) -> bool {
        true
    }
    fn position(&mut self, _: u32) -> Option<[f64; 3]> {
        Some([0., 0., 0.])
    }
    fn forward(&self, _: u32) -> Option<[f64; 3]> {
        Some([0., 0., 1.])
    }
    fn entity_velocity(&self, _: u32) -> crate::script_expr::VelocityQuery {
        crate::script_expr::VelocityQuery::Present(self.velocity)
    }
    fn movement_sample(&self, _: Site) -> Option<MovementSample> {
        Some(MovementSample {
            flags: 1,
            air_ticks: 1,
            pose_frame: Some(1),
        })
    }
    fn spatial_ray_cast(
        &self,
        _: Site,
        _: u32,
        _: [f64; 3],
        direction: [f64; 3],
        reach: f64,
    ) -> Option<Option<crate::script_expr::SpatialRayHit>> {
        Some(
            (self.contact && direction[2] > 0.8 && reach >= 0.45).then_some(
                crate::script_expr::SpatialRayHit {
                    distance: 0.45,
                    point: [0., 1., 0.45],
                    normal: [0., 0., -1.],
                },
            ),
        )
    }
    fn apply_velocity_ops(&mut self, _: Site, _: u32, ops: &[VelocityOp]) -> bool {
        self.operations.extend_from_slice(ops);
        true
    }
}

fn contract() -> Json {
    serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/statescript-wall-climb-feedback-v1.json"
    ))
    .unwrap()
}

fn controller(class: &str, world: &mut ContactWorld) -> Component {
    let mut fields = json!({"m_priority":1,"m_BC8CFAF7":0.6,"m_0495F9E1":60,
        "m_3D8D7099":45,"m_94554C04":-0.5,"m_70E47D79":0.25,
        "m_E7146E0B":0.75,"m_4E3BB2CE":7.5,
        "m_EE855797":var(1630,false),"m_DF4A5F82":var(1631,false)});
    if class == "STU_798B41F4" {
        fields = json!({"m_7F8E47ED":var(1207,false),"m_BC8CFAF7":0.8,
            "m_0495F9E1":45,"m_CAEC4C29":90,"m_BB4909D2":0,
            "m_F9129CF7":true,"m_82B8DE3B":[]});
    }
    // The native body mounts the contact controller together with the
    // mantle/path feedback controller. Keep that finite authored drive here.
    let paired = class == "STU_92ED01D0";
    let mut nodes = vec![
        node(
            0,
            "STUStatescriptEntry",
            None,
            json!({"m_outPlug":plug(if paired {&[(1,"m_beginPlug"),(2,"m_beginPlug")]} else {&[(1,"m_beginPlug")]},&[])}),
        ),
        node(1, class, Some(0), fields),
    ];
    if paired {
        nodes.push(node(
            2,
            "STU_798B41F4",
            Some(1),
            json!({
                "m_priority":2,"m_BC8CFAF7":0.8,"m_0495F9E1":45,
                "m_82B8DE3B":[{"$":"STU_D906F79D","m_49138914":1.0,"m_82BF9656":4.5}]
            }),
        ));
    }
    let fixture = graph(
        42,
        nodes,
        if paired { json!([1, 2]) } else { json!([1]) },
        json!([0]),
    );
    Component::start(
        Arc::new(store(vec![fixture])),
        614,
        Variables::new(),
        vec![Root::new(1, 42)],
        0,
        world,
        MAX_INIT_WORK,
    )
    .unwrap()
}

#[test]
fn wall_climb_feedback_uses_native_vector_and_scalar_outputs_and_clears_contact() {
    let case = contract();
    let mut world = ContactWorld {
        contact: true,
        velocity: [0., 1., 0.],
        operations: Vec::new(),
    };
    let mut component = controller("STU_92ED01D0", &mut world);
    component
        .advance_command(
            Command {
                frame: 1,
                buttons: case["input"]["jump_button"].as_u64().unwrap() as u32,
                ..Default::default()
            },
            &mut world,
        )
        .unwrap();
    assert_eq!(
        component.resolved_variable(
            1,
            Variable {
                scope: Scope::Instance,
                id: 1630
            }
        ),
        Some(Value::Vector([0.; 3])),
        "an inactive native mantle point is zero even while the paired wall controller climbs"
    );
    assert!(
        matches!(component.resolved_variable(1,Variable {scope:Scope::Instance,id:1631}),Some(Value::Float(value)) if value.is_finite()),
        "native mantle orientation must remain a scalar"
    );
    assert!(world.operations.iter().any(|op|matches!(op,VelocityOp::SetSpeed {axis:VelocityAxis::Vertical,value} if *value==4.5)),
        "the paired798 profile keeps its existing host drive");
    assert!(!world.operations.iter().any(|op|matches!(op,VelocityOp::SetSpeed {axis:VelocityAxis::Vertical,value} if *value==7.5)),
        "an inactive92 mantle path must not overwrite the wall controller");
    world.contact = false;
    component
        .advance_command(
            Command {
                frame: 2,
                buttons: orpheus_wire::commands::JUMP,
                ..Default::default()
            },
            &mut world,
        )
        .unwrap();
    assert_eq!(
        component.resolved_variable(
            1,
            Variable {
                scope: Scope::Instance,
                id: 1630
            }
        ),
        Some(Value::Vector([0.; 3]))
    );
    assert_eq!(
        component.resolved_variable(
            1,
            Variable {
                scope: Scope::Instance,
                id: 1631
            }
        ),
        Some(Value::Float(0.))
    );
}

#[test]
fn wall_contact_controller_reports_direction_and_drives_the_body_contact_switch() {
    let mut world = ContactWorld {
        contact: true,
        velocity: [0., 1., 1.],
        operations: Vec::new(),
    };
    let mut component = controller("STU_798B41F4", &mut world);
    component
        .advance_command(
            Command {
                frame: 1,
                buttons: orpheus_wire::commands::JUMP,
                ..Default::default()
            },
            &mut world,
        )
        .unwrap();
    assert_eq!(
        component.resolved_variable(
            1,
            Variable {
                scope: Scope::Instance,
                id: 1207
            }
        ),
        Some(Value::Vector([0., 0., -1.]))
    );
    assert_eq!(
        component.snapshot().unwrap().variables.get(&1204),
        Some(&Value::Bool(true)),
        "climb's authored switch cannot enter until contact feedback reaches the body"
    );
    component
        .advance_command(
            Command {
                frame: 2,
                ..Default::default()
            },
            &mut world,
        )
        .unwrap();
    assert_eq!(
        component.snapshot().unwrap().variables.get(&1204),
        Some(&Value::Bool(false)),
        "release ends contact-controlled climb"
    );
}
