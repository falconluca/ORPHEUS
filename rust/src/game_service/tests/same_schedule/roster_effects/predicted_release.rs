//! Real weapon inputs must not manufacture an extra predicted contact effect.
use super::*;

#[test]
#[ignore="requires104319 real authored ordinary, charged and explosive projectile inputs"]
fn prepared_authored_projectile_releases_preserve_native_predicted_impact_contract() {
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let contract:Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/projectile-authored-predicted-release-v1.json")).unwrap();
    let mut reports=Vec::new();
    for case in contract["cases"].as_array().unwrap() {
        let name=case["hero"].as_str().unwrap();
        let hero=assets.heroes().find_hero(name).unwrap().guid;
        let slot=case["slot"].as_str().unwrap();
        let button=case["button"].as_u64().unwrap() as u32;
        let cast=trial(&assets,&schemas,hero,name,slot,button);
        reports.push(json!({"case":case,"cast":cast}));
    }
    super::projectile_motion::save_report("authored-predicted-release.json",&json!(reports));
    for report in &reports {
        let releases=report["cast"]["native_motion"]["predicted_releases"].as_array().unwrap();
        if report["case"]["native_projectile_entity"] == false {
            let graph = report["case"]["authored_graph"].as_u64().unwrap() as u32;
            let pos = report["case"]["authored_node"].as_u64().unwrap() as u16;
            let node = assets.graphs().graph(graph).unwrap().node(pos).unwrap();
            assert_eq!(node.class, "STUStatescriptStateWeaponVolley");
            assert_eq!(node.fields.pointer("/m_projectileEntity/$").and_then(Json::as_str),
                Some("STUStatescriptWeaponProjectileEntity"));
            assert_eq!(node.fields.pointer("/m_projectileEntity/m_entityDef/$").and_then(Json::as_str),
                Some("STU_8556841E"));
            for field in ["m_entityDef", "m_resourceKey"] {
                assert!(node.fields.pointer(&format!("/m_projectileEntity/m_entityDef/{field}"))
                    .is_some_and(Json::is_null), "no entity alias may be invented for {field}");
            }
            assert!(releases.is_empty(), "explicitly absent native definition has no confirmed entity release");
            assert!(report["cast"]["enemy_health_lost"].as_f64().is_some_and(|n| n > 0.));
            let ammo: Vec<_> = report["cast"]["magazine_samples"].as_array().unwrap().iter()
                .filter_map(|sample| sample[1].as_i64()).collect();
            assert!(ammo.iter().min() < ammo.iter().max(), "real input must consume ammunition");
            // This is a physical/ammo control. Its native FX path is unverified.
            continue;
        }
        assert!(!releases.is_empty(),
            "an actual owner release is a prerequisite, not a silent-weapon pass: {}",report["case"]);
        for release in releases {
            assert!(release["definition"].as_u64().is_some(),
                "release must follow its native projectile confirmation: {release}");
            let received:[f32;3]=serde_json::from_value(release["point"].clone()).unwrap();
            let expected:[f32;3]=serde_json::from_value(contract["expected"]["predicted_release_position"].clone()).unwrap();
            if release["delivery"] == "observed" && report["case"]["area_impact"] == true {
                assert!(received.into_iter().all(f32::is_finite) && received != expected,
                    "authored area-impact copy must keep its physical explosion point: {release}");
            } else {
                assert_eq!(received,expected,
                    "{} must use the native hidden position instead of replaying another world-space effect",report["case"]);
            }
            assert_eq!(release["operation"],contract["expected"]["destroy_operation"],
                "delayed impact state must stay on its reliable Destroy record");
        }
    }
}
