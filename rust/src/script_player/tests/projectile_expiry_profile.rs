use super::*;
use serde_json::json;

#[test]
fn unsupported_expiry_profiles_preserve_single_and_multiple_parent_projectiles() {
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/projectile-expiry-continuation-v1.json"
    ))
    .unwrap();
    let (_, spawn) = fixture_body_factory();
    let mover = Mover::new(
        MoverSettings::default(),
        Arc::new(ContactWorld::new(Vec::new()).unwrap()),
        spawn.pose.position,
        0,
        0x18,
    )
    .unwrap();
    let fire = Command {
        frame: spawn.frame + 1,
        buttons: crate::commands::SECONDARY,
        ..Command::default()
    };
    let mut supported = contract["input"]["transition_profile"].clone();
    supported["m_volley"] = contract["input"]["child_fields"].clone();
    let mut false_profile = supported.clone();
    false_profile["m_756187FA"]["m_value"] = json!(0);
    let mut unsupported_field = supported.clone();
    unsupported_field["m_spread"] = json!(3.0);
    let mut malformed_profile = supported.clone();
    malformed_profile["m_756187FA"]["$"] = json!("STUConfigVarInt");
    let mut unsupported_metadata = supported.clone();
    unsupported_metadata["m_756187FA"]["m_EE729DCB"] = json!(1);

    for count in [1usize, 3] {
        for (name, transition, admitted) in [
            ("known-profile", supported.clone(), true),
            ("absent", Json::Null, false),
            ("false-profile", false_profile.clone(), false),
            ("unsupported-field", unsupported_field.clone(), false),
            ("malformed-profile", malformed_profile.clone(), false),
            ("unsupported-metadata", unsupported_metadata.clone(), false),
        ] {
            let mut fields = fixture_projectile_fields(40.0);
            fields["m_45271E8C"] = json!(false);
            fields["m_numProjectilesPerShot"] = json!(count);
            fields["m_747ECB51"] = transition;
            if count > 1 {
                fields["m_5EC1EB38"] = json!({
                    "$": "STU_613BDDB0",
                    "m_spread": 12,
                    "m_0D30E40C": [{"m_6425FFB9": 1, "m_B19BD35D": count}]
                });
            }
            let mut runtime = fixture_volley_factory(29, true, fields)
                .start(spawn)
                .unwrap();
            runtime.advance(fire, &mover, BodyStep::Posed).unwrap();
            let shots = runtime.take_shots(Some(fire), &mover);
            assert_eq!(shots.len(), count, "{name}, count={count}");
            for shot in shots {
                let PosedShot::Projectile(projectile) = shot else {
                    panic!("{name}: the parent must remain a physical projectile");
                };
                assert_eq!(projectile.ballistics.direct.unwrap().amount, 40.0);
                assert_eq!(projectile.shot.frame, fire.frame);
                assert_eq!(projectile.expiry_volley.is_some(), admitted, "{name}");
            }
            assert!(runtime.take_shots(Some(fire), &mover).is_empty());
        }
    }
}
