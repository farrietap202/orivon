"""Métricas de los sketches de dos personajes (guion, turnos, tono de voz, remate).
Uso: python metricas_sketch.py videos datos <ffmpeg> <guion_turnos.json>
guion_turnos.json: turnos revisados a mano, con su número de palabras {"H1":[{"p":"A","ini":0,"fin":1,"n":4}]}
"""
import json, subprocess, sys, statistics as st
import numpy as np
vid, dat, ff, gt = sys.argv[1:5]
turnos = json.load(open(gt, encoding="utf-8"))
def audio(r):
    raw = subprocess.run([ff,"-v","error","-i",r,"-ac","1","-ar","16000","-f","f32le","-"],capture_output=True,check=True).stdout
    return np.frombuffer(raw, np.float32)
def f0(x, sr=16000):
    out=[]
    for i in range(0, len(x)-800, 320):
        w=x[i:i+800]
        if np.sqrt((w*w).mean())<0.02: continue
        w=w-w.mean(); a=np.correlate(w,w,"full")[799:]
        lo,hi=sr//450,sr//75
        k=lo+int(np.argmax(a[lo:hi]))
        if a[k]>0.5*a[0]: out.append(sr/k)
    return round(float(np.median(out)),0) if len(out)>4 else None
res={}
for v,ts in turnos.items():
    x=audio(f"{vid}/{v}.mp4"); dur=len(x)/16000
    pal=[t["n"] for t in ts]; hab=sum(t["fin"]-t["ini"] for t in ts)
    gaps=[round(b["ini"]-a["fin"],2) for a,b in zip(ts,ts[1:])]
    voces={}
    for t in ts:
        voces.setdefault(t["p"],[]).append(f0(x[int(t["ini"]*16000):int(t["fin"]*16000)]))
    res[v]={"dur":round(dur,2),"turnos":len(ts),"palabras":sum(pal),"pal_por_turno_mediana":st.median(pal),"pal_por_turno_max":max(pal),
      "ppm_total":round(sum(pal)/dur*60),"ppm_habla":round(sum(pal)/hab*60),"pausa_entre_turnos_mediana":st.median(gaps) if gaps else 0,"pausas":gaps,
      "remate_mudo_s":round(dur-ts[-1]["fin"],2),"remate_mudo_pct":round((dur-ts[-1]["fin"])/dur*100),
      "primer_turno_s":ts[0]["ini"],"tono_hz":{k:[z for z in q if z] for k,q in voces.items()}}
    print(v,json.dumps(res[v],ensure_ascii=False))
json.dump(res,open(f"{dat}/resumen_sketch.json","w",encoding="utf-8"),ensure_ascii=False,indent=1)
