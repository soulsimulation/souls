#!/usr/bin/env python3
"""A worldd heap profile (dhat, the `heap-profile` build) read by owner (M12, #5511; README.md).
Bytes live when the profile was written (eb), at the peak (gb) or allocated in all (tb).
usage: owners.py <profile.json> [eb|gb|tb] [--rules owners.txt] [--site N] [--path DEPTH] [--grep REGEX]
With --grep, only stacks with a frame matching REGEX are read, and their sum is printed after the total.
With --rules: bytes by owner, then the largest sites no rule names. Without: by allocation site and by outer path."""
import json,sys,re,collections
f=sys.argv[1]; field=sys.argv[2] if len(sys.argv)>2 and sys.argv[2] in('eb','gb','tb','mb') else 'eb'
d=json.load(open(f)); ft=d['ftbl']
SKIP=re.compile(r'^(<?alloc::|<?core::|<?std::|<?hashbrown::|<?dhat::|__rust|__rg_|_?start|__libc|main$|<alloc|<core|<std|<hashbrown|<dhat|indexmap::|<indexmap|smallvec::|<smallvec|\[root\]|<&|<\(|<\[)')
def fn(i):
    s=ft[i]; m=re.match(r'0x[0-9a-f]+: (.*?)(?: \((.*)\))?$',s)
    name=m.group(1) if m else s
    name=re.sub(r'::h[0-9a-f]{16}$','',name)
    return name
names=[fn(i) for i in range(len(ft))]
def short(n):
    n=re.sub(r'<(.+?) as (.+?)>',lambda m:'<'+m.group(1).split('<')[0]+' as '+m.group(2).split('<')[0]+'>',n)
    return n[:150]
tot=sum(p[field] for p in d['pps']); blk=sum(p[field+'k'] for p in d['pps'])
print('file',f,'field',field,'total_MB %.1f'%(tot/2**20),'blocks',blk,'pps',len(d['pps']))
rules=[]
if '--rules' in sys.argv:
    for l in open(sys.argv[sys.argv.index('--rules')+1]):
        l=l.rstrip('\n')
        if not l or l.startswith('#'): continue
        owner,rx=l.split('\t',1); rules.append((owner,[re.compile(x) for x in rx.split(' && ')]))
grep=re.compile(sys.argv[sys.argv.index('--grep')+1]) if '--grep' in sys.argv else None
site=collections.Counter(); siteb=collections.Counter(); path=collections.Counter(); own=collections.Counter(); ownb=collections.Counter(); unk=collections.Counter()
depth=int(sys.argv[sys.argv.index('--path')+1]) if '--path' in sys.argv else 4
matched=0
for p in d['pps']:
    v=p[field]
    if not v: continue
    fr=[names[i] for i in p['fs']]          # innermost first
    if grep and not any(grep.search(x) for x in fr): continue
    matched+=v
    mine=[x for x in fr if not SKIP.match(x)]
    s=mine[0] if mine else fr[-1]
    site[short(s)]+=v; siteb[short(s)]+=p[field+'k']
    outer=list(reversed(mine))[:depth]
    path[' > '.join(short(x)[:70] for x in outer)]+=v
    if rules:
        o=None
        for owner,rx in rules:          # the first rule that matches any frame, innermost first, wins by rule order
            if all(any(r.search(x) for x in fr) for r in rx): o=owner; break
        if o is None: o='(unassigned)'; unk[short(s)]+=v
        own[o]+=v; ownb[o]+=p[field+'k']
if grep: print('matching --grep: %.1f MB (%.1f%% of the total)'%(matched/2**20,100*matched/tot))
N=int(sys.argv[sys.argv.index('--site')+1]) if '--site' in sys.argv else 40
if rules:
    print('\n== by owner (rules)')
    for k,v in own.most_common(): print('%8.1f MB %5.1f%% %9d blocks  %s'%(v/2**20,100*v/tot,ownb[k],k))
    print('\n== unassigned sites')
    for k,v in unk.most_common(25): print('%8.1f MB  %s'%(v/2**20,k))
else:
    print('\n== by allocation site (innermost own frame)')
    for k,v in site.most_common(N): print('%8.1f MB %5.1f%% %9d blocks  %s'%(v/2**20,100*v/tot,siteb[k],k))
    print('\n== by path from the outside, depth',depth)
    for k,v in path.most_common(N): print('%8.1f MB %5.1f%%  %s'%(v/2**20,100*v/tot,k))
