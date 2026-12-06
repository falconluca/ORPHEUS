use super::*;
use crate::script_expr::{Scope, SpatialRayHit, VelocityQuery};

struct TallWallWorld {
    airborne: bool,
    sample_available: bool,
    contact: bool,
    normal: [f64; 3],
    position: [f64; 3],
    velocity: [f64; 3],
    wall_height: f64,
    impulses: Vec<(u32, f64)>,
}

impl TallWallWorld {
    fn new(case: &Json) -> Self {
        Self {
            airborne: true,
            sample_available: true,
            contact: true,
            normal: [0., 0., -1.],
            position: [0., case["input"]["start_height"].as_f64().unwrap(), 0.],
            velocity: [0.; 3],
            wall_height: case["input"]["wall_height"].as_f64().unwrap(),
            impulses: Vec::new(),
        }
    }
    fn step(&mut self, milliseconds: f64) {
        let seconds = milliseconds / 1000.;
        self.position[1] += self.velocity[1] * seconds;
        if self.airborne {
            self.velocity[1] -= 20. * seconds;
        }
    }
}

impl World for TallWallWorld {
    fn entity_variable(&mut self, _: u32, _: u32) -> Option<Value> {
        None
    }
    fn admits_generic_player_runtime(&self, _: Site) -> bool {
        true
    }
    fn position(&mut self, _: u32) -> Option<[f64; 3]> {
        Some(self.position)
    }
    fn forward(&self, _: u32) -> Option<[f64; 3]> {
        Some([0., 0., 1.])
    }
    fn entity_velocity(&self, _: u32) -> VelocityQuery {
        VelocityQuery::Present(self.velocity)
    }
    fn movement_sample(&self, _: Site) -> Option<MovementSample> {
        self.sample_available.then_some(MovementSample {
            flags: if self.airborne { 1 } else { 2 },
            air_ticks: u32::from(self.airborne),
            pose_frame: Some(1),
        })
    }
    fn spatial_ray_cast(
        &self,
        _: Site,
        _: u32,
        origin: [f64; 3],
        direction: [f64; 3],
        reach: f64,
    ) -> Option<Option<SpatialRayHit>> {
        Some(
            (self.contact && origin[1] < self.wall_height && direction[2] > 0.8 && reach >= 0.45)
                .then_some(SpatialRayHit {
                    distance: 0.45,
                    point: [origin[0], origin[1], 0.45],
                    normal: self.normal,
                }),
        )
    }
    fn apply_velocity_ops(&mut self, _: Site, frame: u32, operations: &[VelocityOp]) -> bool {
        for operation in operations {
            if let VelocityOp::SetSpeed {
                axis: VelocityAxis::Vertical,
                value,
            } = *operation
            {
                self.velocity[1] = value;
                self.impulses.push((frame, value));
            }
        }
        true
    }
}

fn budget_contract() -> Json {
    serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/statescript-wall-climb-budget-v1.json"
    ))
    .unwrap()
}

fn paired_controllers(case: &Json, placement: &Json, world: &mut TallWallWorld) -> Component {
    let legacy = placement["legacy_node"].as_u64().unwrap() as u16;
    let modern = placement["modern_node"].as_u64().unwrap() as u16;
    let mut fixture = graph(
        placement["graph"].as_u64().unwrap() as u32,
        vec![
            node(
                0,
                "STUStatescriptEntry",
                None,
                json!({"m_outPlug":plug(&[(legacy,"m_beginPlug"),(modern,"m_beginPlug")],&[])}),
            ),
            node(
                legacy,
                "STU_798B41F4",
                Some(0),
                json!({
                    "m_priority":2,"m_BC8CFAF7":0.8,"m_0495F9E1":45,"m_F9129CF7":true,
                    "m_7F8E47ED":var(1207,false),"m_82B8DE3B":[{"$":"STU_D906F79D","m_49138914":placement["duration"],"m_82BF9656":4.5,"m_5B7874B5":0.2,"m_21411EEE":1.5,"m_DF63D700":0.5,"m_B29B96B2":true}]
                }),
            ),
            node(
                modern,
                "STU_92ED01D0",
                Some(1),
                json!({
                    "m_priority":1,"m_BC8CFAF7":0.6,"m_0495F9E1":60,"m_4E3BB2CE":7.5,
                    "m_EE855797":var(1630,false),"m_DF4A5F82":var(1631,false)
                }),
            ),
        ],
        json!([legacy, modern]),
        json!([0]),
    );
    fixture["items"] = json!(legacy.max(modern) + 1);
    let _ = case;
    Component::start(
        Arc::new(store(vec![fixture])),
        614,
        Variables::new(),
        vec![Root::new(1, placement["graph"].as_u64().unwrap() as u32)],
        0,
        world,
        MAX_INIT_WORK,
    )
    .unwrap()
}

fn command(component: &mut Component, world: &mut TallWallWorld, frame: u32, jump: bool) {
    component
        .advance_command(
            Command {
                frame,
                buttons: if jump {
                    orpheus_wire::commands::JUMP
                } else {
                    0
                },
                ..Default::default()
            },
            world,
        )
        .unwrap();
    world.step(16.);
}

fn assert_cleared(component: &Component) {
    assert_eq!(
        component.resolved_variable(
            1,
            Variable {
                scope: Scope::Instance,
                id: 1630
            }
        ),
        Some(Value::Vector([0.; 3])),
        "spent wall climb must stop native animation direction feedback"
    );
    assert_eq!(
        component.resolved_variable(
            1,
            Variable {
                scope: Scope::Instance,
                id: 1631
            }
        ),
        Some(Value::Float(0.)),
        "inactive progress stays a scalar"
    );
    assert_eq!(
        component.snapshot().unwrap().variables.get(&1204),
        Some(&Value::Bool(false)),
        "a permanently active controller must not leave contact latched after its drive expires"
    );
}

#[test]
fn wall_climb_on_a_tall_wall_exhausts_the_authored_budget_while_jump_stays_held() {
    let case = budget_contract();
    for placement in case["input"]["placements"].as_array().unwrap() {
        let mut world = TallWallWorld::new(&case);
        let initial_height = world.position[1];
        let mut component = paired_controllers(&case, placement, &mut world);
        let duration = placement["duration"].as_f64().unwrap();
        let mut highest = initial_height;
        for frame in 1..=case["input"]["frames"].as_u64().unwrap() as u32 {
            command(&mut component, &mut world, frame, true);
            highest = highest.max(world.position[1]);
        }
        assert!(
            !world.impulses.is_empty(),
            "precondition: the actual command/controller path drove a climb"
        );
        let last_frame = world.impulses.last().unwrap().0;
        assert!(
            f64::from(last_frame) * 16. <= duration * 1000. + 32.,
            "holding jump exceeded the authored {duration}s drive budget; last drive was frame {last_frame}"
        );
        assert!(
            highest - initial_height <= 7.5 * duration + 2.,
            "a tall wall cannot make the finite controller climb forever: rise{}",
            highest - initial_height
        );
        assert_cleared(&component);
    }
}

#[test]
fn wall_climb_spent_in_air_cannot_rearm_from_jump_release_or_a_new_wall() {
    let case = budget_contract();
    let placement = &case["input"]["placements"][0];
    let mut world = TallWallWorld::new(&case);
    let mut component = paired_controllers(&case, placement, &mut world);
    for frame in 1..=100 {
        command(&mut component, &mut world, frame, true);
    }
    let spent_count = world.impulses.len();
    world.contact = false;
    for frame in 101..=125 {
        command(&mut component, &mut world, frame, false);
    }
    world.contact = true;
    world.normal = [0.6, 0., -0.8];
    for frame in 126..=200 {
        command(&mut component, &mut world, frame, true);
    }
    assert_eq!(
        world.impulses.len(),
        spent_count,
        "leaving/re-entering another wall and releasing jump in the air must not refresh a spent physical controller"
    );
    assert_cleared(&component);
    world.airborne = false;
    world.position[1] = 0.;
    world.velocity = [0.; 3];
    command(&mut component, &mut world, 201, false);
    world.airborne = true;
    world.normal = [0., 0., -1.];
    for frame in 202..=210 {
        command(&mut component, &mut world, frame, true);
    }
    assert!(
        world.impulses.len() > spent_count,
        "a confirmed landing must reset the native spent latch for the next climb"
    );
    assert_eq!(
        component.resolved_variable(
            1,
            Variable {
                scope: Scope::Instance,
                id: 1630
            }
        ),
        Some(Value::Vector([0.; 3])),
        "a wall climb does not admit a native mantle point"
    );
    assert!(
        matches!(component.resolved_variable(1,Variable {scope:Scope::Instance,id:1631}),Some(Value::Float(v)) if v.is_finite())
    );
}

#[test]
fn wall_climb_detaching_before_the_limit_does_not_grant_a_fresh_airborne_budget() {
    let case = budget_contract();
    let placement = &case["input"]["placements"][0];
    let mut world = TallWallWorld::new(&case);
    let mut component = paired_controllers(&case, placement, &mut world);
    for frame in 1..=20 {
        command(&mut component, &mut world, frame, true);
    }
    let first_count = world.impulses.len();
    world.contact = false;
    for frame in 21..=90 {
        command(&mut component, &mut world, frame, true);
    }
    world.contact = true;
    for frame in 91..=150 {
        command(&mut component, &mut world, frame, true);
    }
    assert_eq!(
        world.impulses.len(),
        first_count,
        "the first climb's timer cannot be reset by a lost wall without a confirmed landing"
    );
    assert_cleared(&component);
}

#[test]
fn wall_climb_missing_ground_sample_and_controller_restart_preserve_the_spent_latch() {
    let case = budget_contract();
    let placement = &case["input"]["placements"][0];
    let mut world = TallWallWorld::new(&case);
    let mut component = paired_controllers(&case, placement, &mut world);
    for frame in 1..=100 {
        command(&mut component, &mut world, frame, true);
    }
    let spent_count = world.impulses.len();
    // Projection and transaction clones must retain the physical lifetime too.
    let mut component = component.clone();
    world.sample_available = false;
    for frame in 101..=120 {
        command(&mut component, &mut world, frame, false);
    }
    component.debug_end_state(1, 0, &mut world).unwrap();
    component.debug_end_state(1, 1, &mut world).unwrap();
    component.begin_state(1, 0, &mut world).unwrap();
    component.begin_state(1, 1, &mut world).unwrap();
    world.sample_available = true;
    for frame in 121..=160 {
        command(&mut component, &mut world, frame, true);
    }
    assert_eq!(
        world.impulses.len(),
        spent_count,
        "missing movement facts and state reactivation are not a confirmed landing"
    );
    assert_cleared(&component);
}

#[test]
fn wall_climb_landing_with_inactive_controllers_rearms_the_next_airborne_climb() {
    let case = budget_contract();
    let placement = &case["input"]["placements"][0];
    let mut world = TallWallWorld::new(&case);
    let mut component = paired_controllers(&case, placement, &mut world);
    for frame in 1..=100 {
        command(&mut component, &mut world, frame, true);
    }
    let spent_count = world.impulses.len();
    component.debug_end_state(1, 0, &mut world).unwrap();
    component.debug_end_state(1, 1, &mut world).unwrap();
    world.airborne = false;
    world.position[1] = 0.;
    world.velocity = [0.; 3];
    for frame in 101..=110 {
        command(&mut component, &mut world, frame, false);
    }
    assert_eq!(world.impulses.len(), spent_count);
    world.airborne = true;
    component.begin_state(1, 0, &mut world).unwrap();
    component.begin_state(1, 1, &mut world).unwrap();
    for frame in 111..=120 {
        command(&mut component, &mut world, frame, true);
    }
    assert!(world.impulses.len() > spent_count,
        "landing must rearm even when no climb state was active on the ground");
}

#[test]
fn inactive_mantle_path_cannot_publish_wall_contact_after_the_wall_controller_stops() {
    let case = budget_contract();
    let placement = &case["input"]["placements"][0];
    let mut world = TallWallWorld::new(&case);
    let mut component = paired_controllers(&case, placement, &mut world);
    component.debug_end_state(1, 0, &mut world).unwrap();
    for frame in 1..=20 {
        command(&mut component, &mut world, frame, true);
    }
    assert!(world.impulses.is_empty(), "an inactive mantle cannot supply an independent climb drive");
    assert_cleared(&component);
}

#[test]
fn inactive_mantle_controller_cannot_override_authored_wall_climb_speed() {
    let contract=budget_contract();
    let expected=contract["expected"]["legacy_profile_climb_speed"].as_f64().unwrap();
    for placement in contract["input"]["placements"].as_array().unwrap() {
        let mut world=TallWallWorld::new(&contract);
        let mut component=paired_controllers(&contract,placement,&mut world);
        for frame in 1..=12 {command(&mut component,&mut world,frame,true);}
        assert!(!world.impulses.is_empty(),"actual wall drive is a prerequisite");
        assert_eq!(component.resolved_variable(1,Variable {scope:Scope::Instance,id:1631}),
            Some(Value::Float(0.)),"this scenario has no active mantle/path report");
        assert!(world.impulses.iter().all(|(_,value)|(*value-expected).abs()<1e-9),
            "inactive native kind2 mantle must not overwrite kind3 wall profile speed {expected}: {:?}",
            world.impulses);
    }
}
