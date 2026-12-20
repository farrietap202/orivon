"""Segundo pase: beats visuales, movimiento robusto y sonoridad.

Uso: python beats.py <carpeta_videos> <carpeta_datos> [ruta_ffmpeg]
Requiere los <V>_frames.csv de analizar.py.

Beat = cambio de composición (aparece/desaparece un elemento grande, cambia el layout,
corte). Se mide D(i) = diferencia absoluta media entre el frame i y el i-12 (0,5 s) en
gris 90x160 desenfocado; un beat empieza en cada pico de D con D >= UMBRAL y separado
>= 12 frames del anterior. Los subtítulos tipo karaoke cambian muy poca área y no cuentan.

Movimiento de cámara por beat (real o virtual): mediana de tx/ty/escala por frame,
descartando frames de transición (|escala| > 4 %/frame o |t| > 25 px/frame).
"""
import csv, json, os, re, subprocess, sys
import numpy as np
import cv2

FPS, VENTANA, UMBRAL, SEP_MIN = 24, 12, 9.0, 12
MOV_PX, ZOOM_PCT = 0.35, 0.08  # mediana por frame para declarar paneo/tilt o zoom

def frames_peq(ruta, ffmpeg):
    cmd = [ffmpeg, "-v", "error", "-i", ruta, "-vf", f"fps={FPS},scale=90:160:flags=area,format=gray",
           "-f", "rawvideo", "-"]
    raw = subprocess.run(cmd, capture_output=True).stdout
    arr = np.frombuffer(raw, np.uint8).reshape(-1, 160, 90)
    return np.stack([cv2.GaussianBlur(f, (5, 5), 0) for f in arr]).astype(np.int16)

def lufs(ruta, ffmpeg):
    out = subprocess.run([ffmpeg, "-hide_banner", "-nostats", "-i", ruta, "-af", "ebur128=peak=true", "-f", "null", "-"],
                         capture_output=True, text=True, errors="ignore").stderr
    i = re.findall(r"I:\s+(-?[\d.]+) LUFS", out); lra = re.findall(r"LRA:\s+([\d.]+) LU", out)
    pk = re.findall(r"Peak:\s+(-?[\d.]+) dBFS", out)
    return {"lufs_integrado": float(i[-1]) if i else None, "rango_sonoridad_lu": float(lra[-1]) if lra else None,
            "pico_real_dbfs": float(pk[-1]) if pk else None}

def mov_beat(filas):
    v = [f for f in filas if f["tx"] != ""]
    v = [f for f in v if abs(float(f["escala_pct"])) <= 4 and abs(float(f["tx"])) <= 25 and abs(float(f["ty"])) <= 25]
    if len(v) < 4:
        return {"movimiento": "indeterminado", "zoom": "ninguno", "zoom_pct": 0.0, "frames_en_mov_pct": 0.0}
    tx = np.array([float(f["tx"]) for f in v]); ty = np.array([float(f["ty"]) for f in v])
    sc = np.array([float(f["escala_pct"]) for f in v])
    mtx, mty, msc = np.median(tx), np.median(ty), np.median(sc)
    en_mov = ((np.abs(tx) > 0.5) | (np.abs(ty) > 0.5) | (np.abs(sc) > 0.1)).mean() * 100
    temblor = float(np.hypot(np.std(tx - mtx), np.std(ty - mty)))
    et = []
    if abs(mtx) >= MOV_PX: et.append("paneo derecha" if mtx < 0 else "paneo izquierda")
    if abs(mty) >= MOV_PX: et.append("tilt abajo" if mty < 0 else "tilt arriba")
    zoom = "ninguno"
    if abs(msc) >= ZOOM_PCT: zoom = "zoom in" if msc > 0 else "zoom out"
    if temblor > 1.5 and en_mov > 50: et.append("cámara en mano")
    if not et: et.append("fija")
    return {"movimiento": " + ".join(et), "zoom": zoom,
            "zoom_pct": round(float((1 + msc / 100) ** len(filas) - 1) * 100, 1) if zoom != "ninguno" else 0.0,
            "frames_en_mov_pct": round(float(en_mov), 1), "temblor_px": round(temblor, 2)}

def main(carpeta, datos, ffmpeg):
    salida = {}
    for f in sorted(os.listdir(carpeta)):
        if not f.endswith(".mp4"): continue
        v = f[:-4]
        g = frames_peq(os.path.join(carpeta, f), ffmpeg)
        filas = list(csv.DictReader(open(os.path.join(datos, f"{v}_frames.csv"), encoding="utf-8")))
        n = min(len(g), len(filas))
        D = np.zeros(n)
        for i in range(VENTANA, n):
            D[i] = np.abs(g[i] - g[i - VENTANA]).mean()
        # pico local: máximo en ±6 frames; el beat empieza en el primer frame donde arranca la subida
        inicios = [0]
        for i in range(VENTANA, n):
            if D[i] >= UMBRAL and D[i] == D[max(0, i - 6):i + 7].max() and i - VENTANA // 2 - inicios[-1] >= SEP_MIN:
                inicios.append(i - VENTANA // 2)
        lim = inicios + [n]
        beats = []
        for j in range(len(inicios)):
            a, b = lim[j], lim[j + 1]
            m = mov_beat(filas[a:b])
            beats.append({"video": v, "beat": j + 1, "t_ini": round(a / FPS, 3), "t_fin": round(b / FPS, 3),
                          "duracion_s": round((b - a) / FPS, 3), "cambio_D": round(float(D[min(a + VENTANA // 2, n - 1)]), 2), **m})
        with open(os.path.join(datos, f"{v}_beats.csv"), "w", newline="", encoding="utf-8") as fh:
            w = csv.DictWriter(fh, fieldnames=list(beats[0].keys()) + ["temblor_px"], extrasaction="ignore")
            w.writeheader(); w.writerows(beats)
        dur = np.array([x["duracion_s"] for x in beats])
        cuenta = {}
        for x in beats:
            for e in x["movimiento"].split(" + "): cuenta[e] = cuenta.get(e, 0) + 1
        zooms = {}
        for x in beats: zooms[x["zoom"]] = zooms.get(x["zoom"], 0) + 1
        # tiempo de pantalla por tipo de movimiento
        tiempo = {}
        for x in beats:
            for e in x["movimiento"].split(" + "): tiempo[e] = round(tiempo.get(e, 0) + x["duracion_s"], 2)
        salida[v] = {"beats": len(beats), "beats_por_minuto": round(len(beats) / (n / FPS) * 60, 1),
                     "duracion_beat": {"media": round(float(dur.mean()), 2), "mediana": round(float(np.median(dur)), 2),
                                       "p10": round(float(np.percentile(dur, 10)), 2), "p90": round(float(np.percentile(dur, 90)), 2),
                                       "min": round(float(dur.min()), 2), "max": round(float(dur.max()), 2)},
                     "movimiento_beats": cuenta, "movimiento_segundos": tiempo, "zoom_beats": zooms,
                     "frames_en_mov_pct_medio": round(float(np.mean([x["frames_en_mov_pct"] for x in beats])), 1),
                     "audio": lufs(os.path.join(carpeta, f), ffmpeg)}
        print(v, json.dumps(salida[v], ensure_ascii=False))
    json.dump(salida, open(os.path.join(datos, "resumen_beats.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=2)

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], sys.argv[3] if len(sys.argv) > 3 else "ffmpeg")
