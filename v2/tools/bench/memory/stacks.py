#!/usr/bin/env python3
"""A worldd heap profile's largest allocation stacks, merged by their own frames (M12, #5511; README.md).
usage: stacks.py <profile.json> [eb|gb|tb] [N] [max frames]"""
import json,sys,re,collections
f=sys.argv[1]; field=sys.argv[2] if len(sys.argv)>2 else 'eb'; N=int(sys.argv[3]) if len(sys.argv)>3 else 25; MF=int(sys.argv[4]) if len(sys.argv)>4 else 9
d=json.load(open(f)); ft=d['ftbl']
SKIP=re.compile(r'^(<?alloc::|<?core::|<?std::|<?hashbrown::|<?dhat::|__rust|__rg_|_?start|__libc|main$|clone$|start_thread|\[root\]|<&|<\(|<\[)')
def fn(s):
    m=re.match(r'0x[0-9a-f]+: (.*?)(?: \((.*)\))?$',s); n=m.group(1) if m else s
    n=re.sub(r'::h[0-9a-f]{16}$','',n); n=re.sub(r'\{\{closure\}\}','{c}',n)
    return n[:95]
names=[fn(s) for s in ft]
agg=collections.Counter(); blk=collections.Counter()
for p in d['pps']:
    if not p[field]: continue
    fr=[names[i] for i in p['fs'] if not SKIP.match(names[i])]
    ded=[]
    for x in fr:
        if not ded or ded[-1]!=x: ded.append(x)
    k=tuple(ded[:MF]); agg[k]+=p[field]; blk[k]+=p[field+'k']
tot=sum(agg.values())
for k,v in agg.most_common(N):
    print('%.1f MB (%.1f%%) %d blocks'%(v/2**20,100*v/tot,blk[k]))
    for x in k: print('      ',x)
