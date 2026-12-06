//! Shared geometry for authored ray/beam states on players and ordinary NPCs.
use super::*;
use crate::{script_init::{GenericBeamContact, Site}, script_expr::matches_native_filter_masks};

impl RoomSpatialFrame {
    pub(crate) fn script_ray_contact(
        &self, site: Site, frame: u32, origin: Vec3, direction: Vec3,
        reach: f64, radius: f64, filter: &serde_json::Value, candidates: &[u32],
    ) -> Option<GenericBeamContact> {
        if !reach.is_finite() || reach<=0.0 || !radius.is_finite() || radius<0.0 {
            return None;
        }
        let masks=["m_84065FD1","m_1E14CCA8","m_4EA686DB"]
            .map(|field|filter[field].as_u64().unwrap_or(0));
        let relations=["m_27CF71D5","m_66747E7D","m_89831602"]
            .map(|field|filter[field].as_u64().unwrap_or(0));
        let source_team=self.entity_team(site.entity);
        let candidates:Vec<_>=candidates.iter().copied().filter(|&entity| {
            if entity==site.entity {return false;}
            if masks==[0;3] && relations==[0;3] {return true;}
            let flags=self.actor_filter_flags(entity).unwrap_or(0);
            if relations==[0;3] {
                let [any,all,exclude]=masks;
                return (any==0 || any==0x3fff_ffff || flags&any!=0)
                    && flags&all==all && flags&exclude==0;
            }
            let target_team=self.entity_team(entity);
            let hostile=source_team.is_none() || target_team.is_none() || source_team!=target_team;
            matches_native_filter_masks(flags,masks,relations,hostile,false)
        }).collect();
        let actor=self.actor_beam_cast(site,frame,origin,direction,reach,radius,&candidates).flatten();
        let terrain=self.ray_cast(site,frame,origin,direction,reach).flatten();
        if let Some(actor)=actor.filter(|hit|terrain.as_ref().is_none_or(|wall|hit.distance<=wall.distance)) {
            return Some(GenericBeamContact {entity:Some(actor.entity),hit:true,
                point:Some(crate::static_ray::along(origin,direction,actor.distance)),
                normal:Some(actor.normal),distance:Some(actor.distance)});
        }
        if let Some(terrain)=terrain {
            return Some(GenericBeamContact {entity:None,hit:true,point:Some(terrain.point),
                normal:Some(terrain.normal),distance:Some(terrain.distance)});
        }
        Some(GenericBeamContact {entity:None,hit:false,
            point:Some(crate::static_ray::along(origin,direction,reach)),normal:None,distance:Some(reach)})
    }
}
