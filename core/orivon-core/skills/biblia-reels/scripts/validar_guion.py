#!/usr/bin/env python3
"""Valida un guion de reel contra la biblia (solo librería estándar).

Uso:
  python validar_guion.py guion.txt [--duracion 60] [--json]
  cat guion.txt | python validar_guion.py - --duracion 45

Entiende dos formas de guion:
  1. Con marcas de tiempo: líneas "[0:00–0:04] GANCHO" (o [0:00-0:04], [00.0-04.2])
     seguidas de líneas "VOZ: ...". Solo se cuenta el texto de VOZ (si no hay VOZ:,
     se cuenta todo el texto que no sea VISUAL/TEXTO/MOVIMIENTO/CHEQUEO).
  2. Texto plano: todo es voz; la duración se estima a 180 ppm o se usa --duracion.
Los nombres de bloque reconocidos (gancho, promesa, ítem, giro, cta, remate,
conclusión) se usan para medir el gancho, los ítems y la posición del CTA.
"""
import argparse, json, os, re, sys

AQUI = os.path.dirname(os.path.abspath(__file__))
OBJ = json.load(open(os.path.join(AQUI, "..", "assets", "objetivos.json"), encoding="utf-8"))
G = OBJ["guion"]
SEGUNDA = {"tu", "tú", "te", "ti", "tus", "tienes", "quieres", "sabías", "cambias", "dale", "comenta", "sígueme",
           "compártelo", "guárdalo", "búscalo", "vuelvas", "pides", "llegas", "estás", "preguntas", "crees",
           "creas", "copias", "escribes", "usas", "buscas", "renombras", "necesitas", "puedes", "haces", "sabes"}
NO_VOZ = re.compile(r"^\s*(VISUAL|TEXTO( EN PANTALLA)?|MOVIMIENTO|CHEQUEO|T[IÍ]TULO|FORMATO|DURACI[OÓ]N|NOTA)\s*:", re.I)
MARCA = re.compile(r"^\s*\[\s*(\d+(?::\d+(?:[.,]\d+)?)?(?:[.,]\d+)?)\s*[–\-—]\s*(\d+(?::\d+(?:[.,]\d+)?)?(?:[.,]\d+)?)\s*\]\s*(.*)$")

def seg(t):
    t = t.replace(",", ".")
    if ":" in t:
        m, s = t.split(":", 1)
        return int(m) * 60 + float(s)
    return float(t)

def palabras(texto):
    return re.findall(r"[\wáéíóúüñÁÉÍÓÚÜÑ]+(?:[.,']\d+)*", texto)

def tipo_bloque(nombre):
    n = nombre.lower()
    for clave, tipo in (("ítem", "item"), ("item", "item"), ("paso", "item"), ("re-gancho", "giro"),
                        ("regancho", "giro"), ("gancho", "gancho"), ("promesa", "promesa"), ("giro", "giro"), ("cta", "cta"),
                        ("remate", "remate"), ("conclus", "remate"), ("problema", "item"), ("regla", "item")):
        if clave in n:
            return tipo
    return "otro"

def leer(texto, duracion):
    bloques, actual = [], None
    for linea in texto.splitlines():
        m = MARCA.match(linea.replace("**", "").strip())
        if m:
            actual = {"ini": seg(m.group(1)), "fin": seg(m.group(2)), "nombre": m.group(3).strip(), "voz": []}
            actual["tipo"] = tipo_bloque(actual["nombre"])
            bloques.append(actual)
            continue
        if re.match(r"^\s*\**\s*CHEQUEO", linea, re.I):
            break  # lo que sigue al chequeo no es voz
        linea = linea.replace("**", "")
        if NO_VOZ.match(linea) or not linea.strip() or linea.strip().startswith(("```", "|", "#", "---", ">")):
            continue
        voz = re.sub(r"^\s*VOZ\s*:\s*", "", linea, flags=re.I)
        if actual is None:
            actual = {"ini": None, "fin": None, "nombre": "texto", "tipo": "otro", "voz": []}
            bloques.append(actual)
        actual["voz"].append(voz.strip())
    if any(b["fin"] is not None for b in bloques):
        bloques = [b for b in bloques if b["fin"] is not None]  # texto suelto antes de las marcas (p. ej. una auditoría) no es voz
    for b in bloques:
        b["texto"] = " ".join(b["voz"]).strip()
        b["palabras"] = len(palabras(b["texto"]))
    total = sum(b["palabras"] for b in bloques)
    con_tiempo = [b for b in bloques if b["fin"] is not None]
    if duracion is None:
        duracion = max(b["fin"] for b in con_tiempo) if con_tiempo else round(total / G["ppm_total"]["objetivo"] * 60, 1)
    return bloques, total, duracion, bool(con_tiempo)

def rango(valor, r, nombre, unidad=""):
    lo, hi = r.get("min"), r.get("max")
    if valor is None:
        return {"metrica": nombre, "valor": None, "objetivo": r.get("objetivo"), "rango": [lo, hi], "veredicto": "sin dato"}
    margen = 0.1 * ((hi - lo) if (lo is not None and hi is not None) else abs(hi or lo or 1))
    if (lo is None or valor >= lo) and (hi is None or valor <= hi):
        v = "ok"
        if (lo is not None and valor < lo + margen) or (hi is not None and valor > hi - margen):
            v = "borde"
    else:
        v = "fuera"
    return {"metrica": nombre, "valor": round(valor, 1), "unidad": unidad, "objetivo": r.get("objetivo"), "rango": [lo, hi], "veredicto": v}

def main():
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("archivo", help="ruta del guion o - para stdin")
    ap.add_argument("--duracion", type=float, help="duración en segundos (si no, se toma de las marcas o se estima)")
    ap.add_argument("--json", action="store_true", help="salida JSON")
    a = ap.parse_args()
    texto = sys.stdin.read() if a.archivo == "-" else open(a.archivo, encoding="utf-8").read()
    bloques, total, dur, tiene_marcas = leer(texto, a.duracion)
    voz = " ".join(b["texto"] for b in bloques)
    oraciones = [o for o in re.split(r"(?<=[.!?…])\s+", voz) if palabras(o)]
    ppo = total / len(oraciones) if oraciones else 0
    pals = [p.lower() for p in palabras(voz)]
    segunda = sum(1 for p in pals if p in SEGUNDA) / len(pals) * 100 if pals else 0
    res = [rango(total / dur * 60 if dur else None, G["ppm_total"], "Palabras por minuto (total)", "ppm"),
           rango(total * 60 / dur if dur else None, G["palabras_por_60s"], "Palabras escaladas a 60 s"),
           rango(ppo, G["palabras_por_oracion"], "Palabras por oración"),
           rango(segunda, G["segunda_persona_pct"], "Segunda persona", "%")]
    if tiene_marcas:
        gancho = next((b for b in bloques if b["tipo"] == "gancho"), None)
        items = [b for b in bloques if b["tipo"] == "item"]
        cta = next((b for b in bloques if b["tipo"] == "cta"), None)
        giro = next((b for b in bloques if b["tipo"] == "giro"), None)
        res += [rango(gancho["fin"] - gancho["ini"] if gancho else None, G["gancho_s"], "Duración del gancho", "s"),
                rango(gancho["palabras"] if gancho else None, G["gancho_palabras"], "Palabras del gancho"),
                rango(len(items) if items else None, G["items"], "Número de ítems"),
                rango(sum(b["fin"] - b["ini"] for b in items) / len(items) if items else None, G["item_dur_s"], "Duración media de ítem", "s"),
                rango(cta["ini"] / dur * 100 if cta else None, G["cta_inicio_pct"], "Inicio del CTA", "% del video"),
                rango(cta["fin"] - cta["ini"] if cta else None, G["cta_dur_s"], "Duración del CTA", "s")]
        if giro:
            res.append(rango(giro["ini"] / dur * 100, G["regancho_pct"], "Re-gancho", "% del video"))
    else:
        primeras = " ".join(pals[:40])
        tiene_cta = any(k in voz.lower() for k in OBJ["cta_palabras_clave"])
        res.append({"metrica": "CTA presente (texto plano)", "valor": tiene_cta, "veredicto": "ok" if tiene_cta else "fuera"})
        res.append({"metrica": "Saludo al inicio", "valor": bool(re.match(r"(hola|buenas|qué tal|hey)\b", primeras)),
                    "veredicto": "fuera" if re.match(r"(hola|buenas|qué tal|hey)\b", primeras) else "ok"})
    salida = {"palabras": total, "duracion_s": dur, "duracion_estimada": not tiene_marcas and a.duracion is None,
              "oraciones": len(oraciones), "resultados": res}
    if a.json:
        print(json.dumps(salida, ensure_ascii=False, indent=2)); return
    icono = {"ok": "OK   ", "borde": "BORDE", "fuera": "FUERA", "sin dato": "  -  "}
    print(f"Palabras: {total} | Duración: {dur:g} s{' (estimada a 180 ppm)' if salida['duracion_estimada'] else ''} | Oraciones: {len(oraciones)}")
    for r in res:
        v = r["valor"]
        obj = f"objetivo {r['objetivo']}, " if r.get("objetivo") is not None else ""
        extra = f" ({obj}rango {r['rango'][0]}–{r['rango'][1]})" if "rango" in r else ""
        print(f"[{icono.get(r['veredicto'], r['veredicto'])}] {r['metrica']}: {v} {r.get('unidad', '')}{extra}")
    fuera = [r for r in res if r["veredicto"] == "fuera"]
    print("\nResultado:", "dentro del estilo" if not fuera else f"{len(fuera)} métrica(s) fuera de rango")
    sys.exit(1 if fuera else 0)

if __name__ == "__main__":
    main()
