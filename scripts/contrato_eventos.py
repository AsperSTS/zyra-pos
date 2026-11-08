#!/usr/bin/env python3
"""Compara las claves que `ops` emite en cada evento contra los structs tipados de payloads.rs.

Uso (desde la carpeta de pos-core/src):  python3 ../../scripts/contrato_eventos.py > reporte.txt
Imprime, por kind, las claves reales de cada sitio que lo emite y lo que falta o sobra en el struct.
Es una herramienta de diagnóstico: no cambia nada. Ver docs/BITACORA.md (AUD4).
"""
import re,glob,json
import os
os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'rust-pos', 'crates', 'pos-core', 'src'))
ev=open('events/mod.rs',encoding='utf8').read()
kind_of={m.group(1):m.group(2) for m in re.finditer(r'Self::(\w+) => "([a-z_.]+)"',ev)}
pay=open('events/payloads.rs',encoding='utf8').read()
structs={m.group(1):m.group(2) for m in re.finditer(r'pub struct (\w+Payload) \{(.*?)\n\}',pay,re.S)}
def top_keys(text, start):
    """Claves de primer nivel del objeto que empieza en `start` (el '{' de json!)."""
    depth=0; i=start; keys=[]; expect_key=False
    while i < len(text):
        c=text[i]
        if c in '{[(':
            depth+=1
            if c=='{' and depth==1: expect_key=True
        elif c in '}])':
            depth-=1
            if depth==0: break
        elif c=='"' and depth==1 and expect_key:
            j=text.index('"',i+1); keys.append(text[i+1:j]); i=j; expect_key=False
        elif c==',' and depth==1: expect_key=True
        i+=1
    return keys
src={f:open(f,encoding='utf8').read().split('#[cfg(test)]')[0] for f in glob.glob('ops/*.rs')+['seed.rs']}
out={}
for var,kind in kind_of.items():
    sites=[]
    for f,t in src.items():
        for m in re.finditer(r'EventKind::'+var+r'\.(?:into|as_str)\(\)|"'+re.escape(kind)+'"',t):
            seg=t[m.start():m.start()+400]
            j=seg.find('json!(')
            if j<0: continue
            p=m.start()+j+len('json!(')
            # primer '{' tras json!( 
            b=t.index('{',p)
            sites.append((f,top_keys(t,b)))
    if sites: out[kind]=sites
for kind,sites in out.items():
    st=''.join(p.capitalize() for p in re.split(r'[._]',kind))+'Payload'
    fields=re.findall(r'pub (\w+):', structs.get(st,''))
    print(f"\n== {kind}  struct={st if st in structs else 'NINGUNO'}")
    for f,keys in sites:
        print(f"   ops {f}: {keys}")
    if st in structs:
        allk=set(k for _,ks in sites for k in ks)
        print(f"   struct: {fields}")
        print(f"   FALTA en struct: {sorted(allk-set(fields))}   SOBRA en struct: {sorted(set(fields)-allk)}")
