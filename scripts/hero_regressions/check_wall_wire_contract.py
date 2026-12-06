"""Evaluate the persistent-model contract from the independent wire receipt.
This diagnostic reads no live server state. Optional earlier native samples only
prove a preexisting entity was still alive when the old capture omitted Delete.
"""
import argparse,hashlib,json,math
from pathlib import Path
from wall_wire_reader import atomic_json

def main():
    p=argparse.ArgumentParser();p.add_argument('--decoded',type=Path,required=True);p.add_argument('--receipts',type=Path,required=True);p.add_argument('--native-samples',type=Path);p.add_argument('--output',type=Path,required=True);p.add_argument('--frame-ms',type=int,default=16);a=p.parse_args()
    decoded=json.loads(a.decoded.read_text());records=json.loads(a.receipts.read_text())
    samples=json.loads(a.native_samples.read_text()) if a.native_samples else []
    assert hashlib.sha256(a.receipts.read_bytes()).hexdigest()==decoded['receipts_sha256']
    entities=sorted({r['entity'] for r in decoded['received']});assert len(entities)==5
    results=[];errors=[]
    coverage_fields=['movement','movement_frame','movement_pose']
    missing_coverage=[i for i,r in enumerate(records) if any(k not in r for k in coverage_fields)
                      or not isinstance(r.get('movement'),bool)]
    incomplete_movement=[i for i,r in enumerate(records) if r.get('movement') is True
                         and (not isinstance(r.get('movement_frame'),int) or not isinstance(r.get('movement_pose'),dict))]
    if missing_coverage or incomplete_movement:
        errors.append({'reason':'capture must include pure movement records and their decoded pose/frame',
                       'missing_coverage_records':missing_coverage[:16],
                       'incomplete_movement_records':incomplete_movement[:16]})
    for entity in entities:
        creates=[r for r in records if r['entity']==entity and r.get('definition')==0x932]
        assert len(creates)==1
        create=creates[0];destroy=[r['frame'] for r in records if r['entity']==entity and r.get('operation')==3]
        if len(destroy)!=1:
            errors.append({'entity':entity,'reason':'exactly one Destroy receipt is required','destroy_frames':destroy})
            if not destroy:continue
        retired_at=min(destroy)
        late=[r for r in records if r['entity']==entity and r['frame']>retired_at]
        late_script=sum(r.get('script') is not None for r in late)
        late_movement=sum(r.get('movement') is True for r in late)
        if late:
            errors.append({'entity':entity,'reason':'entity records received after Destroy',
                           'destroy_frame':retired_at,'late_frames':[r['frame'] for r in late],
                           'late_script_records':late_script,'late_movement_records':late_movement})
        last_alive=max([s['frame'] for s in samples if s['entity']==entity]+([min(destroy)-1] if destroy else [-1]))
        updates=[(row,u) for row in decoded['received'] if row['entity']==entity for u in row.get('updates',[]) if u['graph']==0x636]
        parameters=updates[0][1]['parameters'];assert parameters['6292']=={'type':'float','value':1}
        duration=parameters['921']['value'];assert 0<duration<1
        active=[(row,u['received_states']['9']) for row,u in updates if u['received_states'].get('9',{}).get('active')]
        assert active
        counters={s['payload']['counter'] for _,s in active};assert counters=={1}
        starts={row['packet_frame']*a.frame_ms-s['payload']['time'] for row,s in active}
        if len(starts)!=1:errors.append({'entity':entity,'reason':'incoherent received seek clock','starts':sorted(starts)})
        off=[row['frame'] for row,u in updates if u['received_states'].get('9',{}).get('active') is False]
        early=[frame for frame in off if frame<last_alive]
        if early:errors.append({'entity':entity,'reason':'animation OFF while persistent entity remains alive','off_frames':early,'alive_through':last_alive})
        assert last_alive>active[0][0]['frame']+math.ceil(duration*1000/a.frame_ms)+30,'capture does not prove the late persistent phase'
        q=create['create_rotation'];assert abs(sum(v*v for v in q)-1)<1e-6
        results.append({'entity':entity,'create_frame':create['frame'],'create_packet_frame':create['packet_frame'],'create_rotation':q,'up_axis_unchanged_by_create':q[0]==0 and q[2]==0,'duration_seconds':duration,'end_time':1,'first_active_frame':active[0][0]['frame'],'first_seek_ms':active[0][1]['payload']['time'],'seek_clock_origins_ms':sorted(starts),'start_after_create_ms':next(iter(starts))-create['packet_frame']*a.frame_ms if len(starts)==1 else None,'off_frames':off,'destroy_frames':destroy,'alive_through':last_alive,'post_destroy_records':len(late),'post_destroy_script_records':late_script,'post_destroy_movement_records':late_movement})
    report={'target_build':104319,'checker_sha256':hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),'capture_movement_coverage':not missing_coverage and not incomplete_movement,'status':'PASS' if not errors else 'RED','decoder':'wall_wire_reader.py; every bit consumed, no ACK/projection payload lengths','decoder_sha256':hashlib.sha256(Path(__file__).with_name('wall_wire_reader.py').read_bytes()).hexdigest(),'decoded_sha256':hashlib.sha256(a.decoded.read_bytes()).hexdigest(),'receipts_sha256':decoded['receipts_sha256'],'native_samples_used_only_for_entity_lifetime':str(a.native_samples) if a.native_samples else None,'frame_ms':a.frame_ms,'decoded_chunks':decoded['decoded_chunks'],'pillars':results,'errors':errors,'original_client_render_acceptance':'not inferred; manual observation still required'}
    atomic_json(a.output,report)
    print(report['status'],len(results),'pillars;',len(errors),'violations; chunks',decoded['decoded_chunks'])
    raise SystemExit(0 if not errors else 1)

if __name__=='__main__':main()
