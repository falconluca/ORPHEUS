"""Independent, fail-closed H0 receipt reader for the Mei wall investigation.
Reads captured wire bytes, never ProjectedSnapshot/ACK or encoder payload sizes.
The payload field grammar is the pinned 104319 native-reader table. Only H0,
compact tagged values and the two wall graphs are intentionally admitted.
"""
import argparse,gzip,hashlib,json,os,struct,tempfile
from pathlib import Path

class Bits:
    def __init__(self,data,width=None):
        self.data=bytes(data);self.limit=len(self.data)*8 if width is None else width;self.at=0
        assert 0<=self.limit<=len(self.data)*8
    def take(self,n):
        assert 0<=n<=64 and self.at+n<=self.limit,(self.at,n,self.limit)
        value=0
        for i in range(n):value|=((self.data[(self.at+i)//8]>>((self.at+i)%8))&1)<<i
        self.at+=n;return value
    def bit(self):return bool(self.take(1))
    def signed(self,n):
        v=self.take(n);return v-(1<<n) if v&(1<<(n-1)) else v
    def f32(self):return struct.unpack('<f',struct.pack('<I',self.take(32)))[0]
    def widths(self,widths):
        for n in widths[:-1]:
            if not self.bit():return self.take(n)
        return self.take(widths[-1])
    def var(self):return self.widths([8,16,32])
    def index(self):return self.widths([4,8,16])
    def frame(self):return self.widths([16,24,32])
    def remainder(self):return self.limit-self.at
    def raw(self,n):
        out=bytearray((n+7)//8)
        for i in range(n):out[i//8]|=self.take(1)<<(i%8)
        return bytes(out)


def tagged(r,depth=0):
    assert depth<64
    tag=r.take(4)
    if tag==0:return {'type':'bool','value':r.bit()}
    if tag in [1,2,3,4]:
        n={1:4,2:8,3:16,4:32}[tag]
        return {'type':'int','value':r.take(n) if tag==1 else r.signed(n)}
    if tag in [5,6,8]:
        return {'type':'float','value':r.take(4) if tag==5 else r.signed(8) if tag==6 else r.f32()}
    if tag==9:
        if r.bit():
            kind=r.take(16);v=kind<<48|(r.var() if kind else 0)
        else:
            mask=r.take(8);v=sum(r.take(8)<<(i*8) for i in range(8) if mask&(1<<i))
        return {'type':'asset','value':v}
    if tag==12:
        present=[r.bit() for _ in range(3)]
        return {'type':'vector','value':[r.f32() if yes else 0.0 for yes in present]}
    if tag==13:return {'type':'entity','value':r.take(32) if r.bit() else 0}
    if tag==14:return {'type':'handle','kind':r.take(3),'instance':r.var(),'state':r.index(),'extra':r.index()}
    assert tag==15,('unhandled value tag',tag,r.at)
    ext=r.take(3)
    if ext==3:return {'type':'null'}
    if ext==2:
        v=bytearray()
        while True:
            b=r.take(8)
            if b==0:break
            v.append(b)
        return {'type':'string','value':v.decode()}
    assert ext in [6,7],('unhandled extended tag',ext)
    count=r.index();indexed=r.bit()
    assert ext==6 or not indexed
    if count:assert not r.bit(),'shared tagged element grammar not admitted'
    if ext==6 and not indexed:
        return {'type':'array','value':[tagged(r,depth+1) for _ in range(count)]}
    pairs=[]
    for i in range(count):
        if indexed:
            if i:assert r.bit()
            k={'type':'int','value':r.take(16)}
        else:k=tagged(r,depth+1)
        pairs.append([k,tagged(r,depth+1)])
    return {'type':'map','value':pairs}


def bound(r):
    value=tagged(r)
    assert not r.bit(),'H0 value unexpectedly retains private bindings'
    return value


def variables(r):
    out={}
    if r.bit():
        while True:
            key=r.var()
            if not key:break
            assert key not in out
            out[key]=bound(r)
    return out


def mask(r,width):
    groups=[True] if width<=8 else [r.bit() for _ in range((width+7)//8)]
    return [i for i in range(width) if groups[i//8] and r.bit()]


class Receiver:
    def __init__(self,graphs,codecs):
        self.graphs=graphs;self.codecs=codecs;self.live={};self.last=-1;self.entities={}
    def descriptor(self,r):
        graph=r.take(16);assert graph in [0x636,0x25b4],hex(graph)
        assert r.take(2)==0
        parent=[r.var(),r.var()] if r.bit() else None
        assert not r.bit(),'descriptor references not admitted'
        return graph,parent
    def payload(self,r,ops,out=None):
        out={} if out is None else out
        for op in ops:
            k=op['op'];f=op.get('f')
            if k=='bits':out[f]=r.take(op['n'])
            elif k=='f32':out[f]=r.f32()
            elif k=='w_u16':out[f]=r.index()
            elif k=='var_b':out[f]=r.var()
            elif k=='signed_var':
                negative=r.bit();out[f]=r.var()*(-1 if negative else 1)
            elif k=='value':out[f]=tagged(r)
            elif k=='link':
                if r.bit():
                    instance=r.index();assert instance in self.live,('unknown linked instance',instance)
                    graph=self.graphs[self.live[instance]['graph']]
                    out[f]={'instance':instance,'slot':r.take(graph['header']['m_remoteSyncNodesBitCount'])}
                else:out[f]=None
            elif k=='entity_id':
                kind=r.take(2);index=r.var();out[f]=(0x80000000|(kind<<29)|index) if index&0x1fffffff else 0
            elif k=='if':
                c=op['c']
                assert c in ['H','full'] or c in out,('unhandled condition',c)
                enabled=False if c=='H' else self.baseline if c=='full' else bool(out[c])
                self.payload(r,op['then'] if enabled else op['else'],out)
            elif k=='repeat':
                count=op['count'] if isinstance(op['count'],int) else out[op['count']]
                assert count<4096
                out[f]=[self.payload(r,op['body']) for _ in range(count)]
            else:raise AssertionError(('unhandled layout operation',op))
        return out
    def state(self,r,instance,node,full=False):
        codec=self.codecs[node['class']];assert codec['status']=='VERIFIED'
        if full and not r.bit():return None
        if codec['stec'] and not r.bit():return None
        active=r.bit()
        payload=self.payload(r,codec['layout']) if full or active or codec['stec'] else {}
        return {'active':active,'payload':payload,'class':node['class']}
    def apply(self,chunk):
        first,span,width=chunk['first'],chunk['span'],chunk['width'];assert span>=0
        env=Bits(chunk['wire'],chunk['wire_width'])
        assert env.frame()==first and env.var()==span and not env.bit()
        assert env.var()==width and env.remainder()==width
        assert env.raw(width)==bytes(chunk['data'])
        r=Bits(chunk['data'],width)
        assert not r.bit() and not r.bit(),'expected observer H0'
        end=first+span
        if end<=self.last:return {'replay':True,'first':first,'last':end}
        assert first<=self.last+1,('missing prior chunk',first,self.last)
        self.baseline=first==0
        if self.baseline:assert not self.live
        changed=[];instance=0;descriptors=[]
        while True:
            step=r.index()
            if not step:break
            instance+=step
            if not self.baseline and r.bit():
                assert instance in self.live
                del self.live[instance];descriptors.append({'instance':instance,'removed':True});continue
            descriptor=self.baseline or r.bit()
            if descriptor:
                graph,parent=self.descriptor(r)
                if instance in self.live:
                    assert self.live[instance]['graph']==graph and self.live[instance]['parent']==parent
                else:self.live[instance]={'graph':graph,'parent':parent,'variables':{},'states':{}}
                descriptors.append({'instance':instance,'graph':graph,'parent':parent})
            assert instance in self.live,('unknown instance delta',instance)
            changed.append(instance)
        self.entities.update(variables(r));updates=[]
        for instance in changed:
            current=self.live[instance];graph=self.graphs[current['graph']]
            nodes={n['pos']:n for n in graph['nodes']}
            received={}
            if self.baseline:
                for key,scope,_flags in graph['sync_vars']:
                    if key is not None and scope==0 and r.bit():received[key]=bound(r)
            else:
                for slot in mask(r,len(graph['sync_vars'])):
                    key,scope,_flags=graph['sync_vars'][slot]
                    assert key is not None and scope==0
                    received[key]=bound(r)
            extra=variables(r);assert not received.keys()&extra.keys();received.update(extra)
            current['variables'].update(received)
            states={}
            remote=graph['remote']
            slots=range(len(remote)) if self.baseline else mask(r,len(remote))
            for slot in slots:
                pos=remote[slot];node=nodes[pos]
                if node.get('state') is None:
                    assert self.baseline,'action slot in state delta';continue
                state=self.state(r,instance,node,self.baseline)
                if state is None:
                    if self.baseline:continue
                    current['states'].pop(node['state'],None)
                else:current['states'][node['state']]=state
                states[node['state']]=state
            updates.append({'instance':instance,'graph':current['graph'],'received_variables':received,'received_states':states,
                            'parameters':{k:v for k,v in current['variables'].items() if k in [6292,921]},
                            'rise':current['states'].get(9) if current['graph']==0x636 else None})
        actions=[]
        if r.remainder()>2:
            assert r.bit(),'unknown event tail'
            stamp=r.frame();length=r.var();stop=r.at+length
            while r.at<stop:
                assert r.take(2)==1,'unsupported frame action kind'
                size=r.take(8);entry_end=r.at+size-8
                assert r.bit(),'frame action target missing'
                target=r.index();assert target in self.live
                graph=self.graphs[self.live[target]['graph']]
                slot=r.take(graph['header']['m_remoteSyncNodesBitCount'])
                assert r.at==entry_end
                actions.append({'stamp':stamp,'target':target,'slot':slot})
            assert r.at==stop and not r.bit()
        assert r.take(2)==0 and r.remainder()==0,('unconsumed/unknown tail',r.at,r.limit)
        self.last=end
        return {'first':first,'last':end,'baseline':self.baseline,'descriptors':descriptors,'updates':updates,'actions':actions,'consumed_bits':r.at}


def atomic_json(path,data):
    path=Path(path);old=path.read_bytes() if path.exists() else None
    payload=json.dumps(data,indent=2,ensure_ascii=False).encode()+b'\n'
    fd,temp=tempfile.mkstemp(prefix=path.name+'.',suffix='.tmp',dir=path.parent)
    try:
        with os.fdopen(fd,'wb') as f:f.write(payload);f.flush();os.fsync(f.fileno())
        assert (path.read_bytes() if path.exists() else None)==old
        os.replace(temp,path)
        with path.open('r+b') as f:os.fsync(f.fileno())
    finally:
        if os.path.exists(temp):os.unlink(temp)


def self_test():
    # Fixed compact-value bytes from the legacy native/Python golden vector;
    # reader never calls the Rust or Python encoder to infer field lengths.
    raw=bytes.fromhex('50d263861080080002008aac1f0100807f32a0008ed603000040df86df4baa6e8e0e00f85050c4060000fc0500000002')
    r=Bits(raw,379);values=[tagged(r) for _ in range(14)]
    assert r.remainder()==0
    assert [v['value'] for v in values[:8]]==[True,-23,3,132,65540,4,-3,1.5]
    assert values[-1]=={'type':'vector','value':[0.0,-1.0,2.0]}
    print('fixed tagged-value golden PASS (379 bits/14 values)')


def main():
    p=argparse.ArgumentParser();p.add_argument('--runtime',type=Path);p.add_argument('--receipts',type=Path);p.add_argument('--output',type=Path);p.add_argument('--self-test',action='store_true');a=p.parse_args()
    if a.self_test:self_test()
    if not a.receipts:return
    graphpath=a.runtime/'data/game_graphs_174.json.gz';codecpath=a.runtime/'data/statescript_codecs_174.json'
    with gzip.open(graphpath,'rt') as f:raw=json.load(f)
    graphs={g['index']:g for g in raw['graphs']}
    table=json.loads(codecpath.read_text())['classes'];codecs={v['name']:v for v in table.values()};codecs.update({'STU_'+k:v for k,v in table.items()})
    records=json.loads(a.receipts.read_text());receivers={};result=[]
    for record in records:
        chunk=record.get('script')
        if not chunk:continue
        entity=record['entity'];receiver=receivers.setdefault(entity,Receiver(graphs,codecs))
        try:decoded=receiver.apply(chunk)
        except Exception as e:raise AssertionError(('receipt decode failed',entity,record['frame'],chunk['first'],str(e))) from e
        result.append({'entity':entity,'frame':record['frame'],'packet_frame':record['packet_frame'],**decoded})
    creates=[{k:record[k] for k in ['entity','frame','packet_frame','create_position','create_rotation','create_movement_frame','create_movement']} for record in records if record.get('definition')==0x932]
    report={'scope':'independent H0 bits; no ACK/projection payload lengths','graphs_sha256':hashlib.sha256(graphpath.read_bytes()).hexdigest(),'codecs_sha256':hashlib.sha256(codecpath.read_bytes()).hexdigest(),'receipts_sha256':hashlib.sha256(a.receipts.read_bytes()).hexdigest(),'creates':creates,'entities':len(receivers),'decoded_chunks':len(result),'received':result}
    atomic_json(a.output,report);print('decoded',len(result),'chunks for',len(receivers),'entities ->',a.output)

if __name__=='__main__':main()
