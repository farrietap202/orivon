"""Métricas de guion a partir de transcripciones + estructura anotada + beats.

Uso: python guion_metricas.py <carpeta_datos> <estructura.json>
Salida: <datos>/resumen_guion.json
"""
import csv, json, os, re, sys
import numpy as np

SEGUNDA = {"tu", "tú", "te", "ti", "tus", "tienes", "quieres", "sabías", "cambias", "dale", "comenta", "sígueme",
           "compártelo", "guárdalo", "búscalo", "vuelvas", "pides", "llegas", "estás", "preguntas", "crees", "creas", "copias", "escribes"}

def main(datos, ruta_est):
    est = json.load(open(ruta_est, encoding="utf-8"))
    salida = {}
    for v in ["V1", "V2", "V3", "V4", "V5", "V6"]:
        t = json.load(open(os.path.join(datos, f"{v}_transcripcion.json"), encoding="utf-8"))
        pal = t["palabras"]; segs = t["segmentos"]
        texto = " ".join(s["texto"] for s in segs)
        oraciones = [o for o in re.split(r"(?<=[.!?])\s+", texto) if o.strip()]
        lo = [len(o.split()) for o in oraciones]
        limpias = [re.sub(r"[^\wáéíóúñü]", "", p["w"].lower()) for p in pal]
        bloques = []
        for tipo, a, b, desc in est[v]:
            n = sum(1 for p in pal if a - 0.05 <= p["ini"] < b + 0.05)
            bloques.append({"tipo": tipo, "ini": a, "fin": b, "dur": round(b - a, 2), "palabras": n,
                            "ppm": round(n / (b - a) * 60, 1) if b > a else 0, "desc": desc})
        dur = t["resumen"]["duracion_s"]
        cta = [x for x in bloques if x["tipo"] == "cta"]
        items = [x for x in bloques if x["tipo"] == "item"]
        # sincronía: % de beats que empiezan a <= 0,25 s del inicio de una frase (segmento)
        beats = [float(r["t_ini"]) for r in csv.DictReader(open(os.path.join(datos, f"{v}_beats.csv"), encoding="utf-8"))][1:]
        inicios_frase = np.array([s["ini"] for s in segs])
        cerca = [min(abs(inicios_frase - b)) <= 0.25 for b in beats] if beats else []
        inicios_pal = np.array([p["ini"] for p in pal])
        cerca_pal = [min(abs(inicios_pal - b)) <= 0.125 for b in beats] if beats and len(pal) else []
        # ritmo por ventana de 10 s
        ventanas = [sum(1 for p in pal if k <= p["ini"] < k + 10) * 6 for k in range(0, int(dur), 10)]
        salida[v] = {
            "palabras": len(pal), "oraciones": len(oraciones),
            "palabras_por_oracion": {"media": round(float(np.mean(lo)), 1), "max": int(max(lo))},
            "preguntas": texto.count("?"),
            "segunda_persona_pct": round(sum(1 for w in limpias if w in SEGUNDA) / len(limpias) * 100, 1),
            "cifras": len(re.findall(r"\d", texto)) and len(re.findall(r"\b\d[\d.,%]*", texto)),
            "gancho_s": next(x["fin"] for x in bloques if x["tipo"] == "gancho"),
            "gancho_palabras": next(x["palabras"] for x in bloques if x["tipo"] == "gancho"),
            "items": len(items), "item_dur_media_s": round(float(np.mean([x["dur"] for x in items])), 2) if items else 0,
            "cta_inicio_pct": round(cta[0]["ini"] / dur * 100, 1) if cta else None,
            "cta_dur_s": round(sum(x["dur"] for x in cta), 2),
            "ppm_por_10s": ventanas,
            "beats_en_inicio_frase_pct": round(float(np.mean(cerca)) * 100, 1) if cerca else None,
            "beats_en_inicio_palabra_pct": round(float(np.mean(cerca_pal)) * 100, 1) if cerca_pal else None,
            "bloques": bloques,
        }
        print(v, json.dumps({k: x for k, x in salida[v].items() if k != "bloques"}, ensure_ascii=False))
    json.dump(salida, open(os.path.join(datos, "resumen_guion.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=2)

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
