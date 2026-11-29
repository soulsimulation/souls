#!/usr/bin/env python3
"""A process's memory by map, from a copy of /proc/<pid>/smaps (M12, #5511; README.md). usage: smaps.py <smaps file>"""
import sys,re,collections
rss=collections.Counter(); an=collections.Counter(); n=collections.Counter()
cur=None
for l in open(sys.argv[1]):
    m=re.match(r'([0-9a-f]+)-([0-9a-f]+) (\S+) \S+ \S+ \S+\s*(.*)',l)
    if m:
        sz=(int(m.group(2),16)-int(m.group(1),16))//1024; name=m.group(4).strip(); perms=m.group(3)
        if name=='' : 
            if sz in (8192,8196,2048,2052,2044,8188): cur='anon: thread stacks'
            elif 60000<=sz<=66000 or (sz<66000 and perms.startswith('rw') and False): cur='anon: glibc arenas (64 MB blocks)'
            else: cur='anon: other maps (big allocations, arena parts)'
        elif name=='[heap]': cur='anon: main heap'
        elif name.startswith('[stack'): cur='main stack'
        elif name.startswith('['): cur=name
        else: cur='file: '+name.split('/')[-1]
        n[cur]+=1; cursz=sz
        continue
    if l.startswith('Rss:'): rss[cur]+=int(l.split()[1])
    if l.startswith('Anonymous:'): an[cur]+=int(l.split()[1])
tot=sum(rss.values())
for k,v in rss.most_common(12):
    if v>=512: print('  smaps %-52s maps=%-4d rss_MB=%7.1f anon_MB=%7.1f'%(k,n[k],v/1024,an[k]/1024))
print('  smaps total rss_MB=%.1f anon_MB=%.1f'%(tot/1024,sum(an.values())/1024))
