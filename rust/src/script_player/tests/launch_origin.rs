use super::*;
use crate::{contact_world::ContactWorld, mover_settings::MoverSettings};
use serde_json::json;

#[test]
fn authored_launch_offset_uses_the_body_yaw_for_flight_and_native_presentation() {
    let fixture: Json = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/projectile-launch-origin-v1.json"
    )).unwrap();
    for case in fixture["cases"].as_array().unwrap() {
        for count in [1, 3] {
            let (_, mut spawn) = fixture_body_factory();
            spawn.pose.position = serde_json::from_value(fixture["body_position"].clone()).unwrap();
            spawn.pose.yaw = case["yaw"].as_i64().unwrap() as i32;
            let mover = Mover::new(MoverSettings::default(),
                Arc::new(ContactWorld::new(Vec::new()).unwrap()),
                spawn.pose.position, spawn.pose.yaw, 0x18).unwrap();
            let fire = Command { frame: spawn.frame + 1, buttons: crate::commands::SECONDARY,
                yaw: 8192, pitch: 4096, ..Default::default() };
            let mut fields = fixture_projectile_fields(40.0);
            fields["m_numProjectilesPerShot"] = json!(count);
            fields["m_5EC1EB38"] = if count == 1 { json!({"$":"STU_239B571E"}) }
                else { json!({"$":"STU_613BDDB0", "m_spread":0,
                    "m_0D30E40C":[{"m_6425FFB9":1,"m_B19BD35D":count}]}) };
            if let Some(offset) = case.get("offset") {
                fields["m_5EC1EB38"]["m_1C78B91C"] = offset.clone();
            }
            let mut runtime = fixture_volley_factory(29, true, fields).start(spawn).unwrap();
            runtime.advance(fire, &mover, BodyStep::Posed).unwrap();
            let shots = runtime.take_shots(Some(fire), &mover);
            assert_eq!(shots.len(), count, "{}", case["name"]);
            let expected: Vec3 = serde_json::from_value(case["origin"].clone()).unwrap();
            for shot in shots {
                let PosedShot::Projectile(projectile) = shot else { panic!("projectile") };
                assert!(projectile.origin.into_iter().zip(expected)
                    .all(|(actual, expected)| (actual - expected).abs() < 1e-9), "{}", case["name"]);
                let native = projectile.presentation.expect("native launch");
                assert_eq!(native.origin, projectile.origin.map(|axis|axis as f32));
                assert_eq!(native.volley.event, projectile.shot);
            }
        }
    }
}

#[test]
fn nonfinite_launch_offsets_keep_the_sampled_fallback_origin() {
    let mut fields = fixture_projectile_fields(40.0);
    fields["m_5EC1EB38"] = json!({"$":"STU_239B571E",
        "m_1C78B91C":{"$":"STUConfigVarDynamic","m_identifier":7001}});
    let factory = fixture_volley_factory(29, true, fields);
    let node = factory.graphs.graph(42).unwrap().state(1).unwrap();
    let fallback = [2.0, 4.0, 8.0];
    for vector in [[f64::NAN, 1.0, 2.0], [1.0, f64::INFINITY, 2.0], [1.0, 2.0, f64::NEG_INFINITY]] {
        assert_eq!(crate::projectile_flight::posed_projectile_origin(
            node, [1.0, 2.0, 3.0], 16384, fallback, |_|Ok(Value::Vector(vector))), fallback);
    }
}

#[test]
fn impact_spawn_volley_keeps_native_flight_presentation() {
    for predicted in [false, true] {
        let (_, spawn) = fixture_body_factory();
        let mover = Mover::new(MoverSettings::default(),
            Arc::new(ContactWorld::new(Vec::new()).unwrap()), spawn.pose.position, 0, 0x18).unwrap();
        let fire = Command {frame:spawn.frame + 1, buttons:crate::commands::SECONDARY,
            ..Default::default()};
        let mut fields = fixture_projectile_fields(0.0);
        fields["m_45271E8C"] = json!(predicted);
        fields["m_49CBA3BC"] = json!({"$":"STU_78BF9026", "m_entityDefinition":{
            "$":"STU_8556841E", "m_entityDef":"0x0400000000007102"}});
        let mut runtime = fixture_volley_factory(29, true, fields).start(spawn).unwrap();
        runtime.advance(fire, &mover, BodyStep::Posed).unwrap();
        let mut shots = runtime.take_shots(Some(fire), &mover);
        let PosedShot::Projectile(projectile) = shots.remove(0) else {panic!("projectile")};
        assert_eq!(projectile.impact_spawn.unwrap().definition, 0x0400_0000_0000_7102);
        assert_eq!(projectile.predicted, predicted);
        let native = projectile.presentation.expect("the impact actor must not suppress the travelling visual");
        assert_eq!(native.definition, FIXTURE_PROJECTILE_DEFINITION);
        assert_eq!(native.skip_owner, predicted);
        assert_eq!(native.origin, projectile.origin.map(|axis|axis as f32));
    }
}
