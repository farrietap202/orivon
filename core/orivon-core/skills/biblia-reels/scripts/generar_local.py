#!/usr/bin/env python3
"""Genera un guion con una IA local y lo corrige hasta que cumpla la biblia.

Los modelos pequeños (7–14B) respetan bien la estructura, pero cuentan mal las
palabras. Este script hace el bucle por ellos: genera, mide con
validar_guion.py, le dice al modelo qué bloque alargar o acortar y vuelve a pedir.
Se queda con la mejor versión. Solo usa la librería estándar.

  python generar_local.py "4 errores al usar ChatGPT para estudiar"
  python generar_local.py "tema" --modelo qwen3.5:9b --rondas 4 --salida guion.txt
  python generar_local.py "tema" --api openai --url http://127.0.0.1:1234/v1 --modelo <id>   (LM Studio, llama.cpp, vLLM…)
"""
import argparse, json, os, subprocess, sys, urllib.request

AQUI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, AQUI)
import validar_guion as V  # noqa: E402

PPS = 3.1  # palabras por segundo = 185 ppm, el centro del rango


def chat(a, mensajes):
    if a.api == "ollama":
        url = a.url.rstrip("/") + "/api/chat"
        body = {"model": a.modelo, "messages": mensajes, "stream": False, "think": False,
                "options": {"temperature": a.temperatura, "num_ctx": 8192}}
    else:
        url = a.url.rstrip("/") + "/chat/completions"
        body = {"model": a.modelo, "messages": mensajes, "temperature": a.temperatura}
    req = urllib.request.Request(url, json.dumps(body).encode(), {"Content-Type": "application/json"})
    r = json.load(urllib.request.urlopen(req, timeout=900))
    return r["message"]["content"] if a.api == "ollama" else r["choices"][0]["message"]["content"]


def medir(texto):
    p = subprocess.run([sys.executable, os.path.join(AQUI, "validar_guion.py"), "-", "--json"],
                       input=texto, capture_output=True, text=True, encoding="utf-8")
    return json.loads(p.stdout)


def correcciones(texto, informe):
    bloques, total, dur, marcas = V.leer(texto, None)
    lineas = []
    if not marcas:
        return ("El guion no tiene bloques con marcas [m:ss–m:ss]. Reescríbelo entero con la PLANTILLA FIJA "
                "y el FORMATO DEL GUION.")
    objetivo = round(dur * PPS)
    lineas.append(f"Ahora tiene {total} palabras de VOZ y necesita unas {objetivo} (rango "
                  f"{round(dur * 175 / 60)}–{round(dur * 200 / 60)}).")
    for b in bloques:
        meta = round((b["fin"] - b["ini"]) * PPS)
        if b["tipo"] == "gancho":
            meta = 13
        dif = b["palabras"] - meta
        if abs(dif) >= 4:
            accion = f"añade unas {-dif} palabras" if dif < 0 else f"quita unas {dif} palabras"
            lineas.append(f"- Bloque {b['nombre']} ({b['ini']:g}–{b['fin']:g} s): tiene {b['palabras']} palabras y "
                          f"debe tener ~{meta}: {accion}.")
    for r in informe["resultados"]:
        if r["veredicto"] != "fuera" or r["metrica"].startswith(("Palabras por minuto", "Palabras escaladas")):
            continue
        if r["metrica"] == "Palabras por oración":
            lineas.append(f"- Las frases son largas ({r['valor']:.1f} palabras de media; máximo 13). Corta cada frase "
                          "larga en dos con un punto. Usa punto en vez de coma o \"y\". Mantén el total de palabras.")
        else:
                rg = f" (rango {r['rango'][0]}–{r['rango'][1]})" if "rango" in r else ""
                lineas.append(f"- {r['metrica']}: {r['valor']}{rg}. Corrígelo.")
    lineas.append("Para alargar un ítem, añade una frase con un ejemplo concreto o un dato. No repitas ideas. "
                  "Devuelve el guion completo con el mismo formato y sin explicaciones.")
    return "\n".join(lineas)


def main():
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("pedido", help='lo que quieres, p. ej. "reel sobre 4 errores al usar ChatGPT"')
    ap.add_argument("--modelo", default="qwen3.5:9b")
    ap.add_argument("--api", choices=["ollama", "openai"], default="ollama")
    ap.add_argument("--url", default="http://127.0.0.1:11434")
    ap.add_argument("--rondas", type=int, default=4)
    ap.add_argument("--temperatura", type=float, default=0.7)
    ap.add_argument("--salida", default="guion.txt")
    a = ap.parse_args()

    sistema = open(os.path.join(AQUI, "..", "PROMPT_SISTEMA.md"), encoding="utf-8").read()
    mensajes = [{"role": "system", "content": sistema}, {"role": "user", "content": a.pedido}]
    mejor = None
    for ronda in range(1, a.rondas + 1):
        texto = chat(a, mensajes)
        inf = medir(texto)
        fuera = [r["metrica"] for r in inf["resultados"] if r["veredicto"] == "fuera"]
        print(f"Ronda {ronda}: {inf['palabras']} palabras, {len(fuera)} fuera de rango"
              + (f" ({', '.join(fuera)})" if fuera else ""))
        if mejor is None or len(fuera) < mejor[1]:
            mejor = (texto, len(fuera))
        if not fuera:
            break
        mensajes += [{"role": "assistant", "content": texto},
                     {"role": "user", "content": correcciones(texto, inf)}]
    open(a.salida, "w", encoding="utf-8").write(mejor[0])
    print(f"\nGuardado en {a.salida} ({mejor[1]} métricas fuera de rango).")
    sys.exit(0 if mejor[1] == 0 else 1)


if __name__ == "__main__":
    main()
