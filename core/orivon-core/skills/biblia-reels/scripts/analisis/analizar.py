"""Análisis replicable de video a 24 fps.

Uso:  python analizar.py <carpeta_videos> <carpeta_salida> [ruta_ffmpeg]

Por cada video (remuestreado a 24 fps con ffmpeg, analizado a 360x640):
  - frames.csv   : una fila por frame (luma, contraste, saturación, temperatura,
                   colorido, recortes, nitidez, movimiento de cámara tx/ty/escala/rotación)
  - escenas.csv  : cortes detectados, duración, movimiento y zoom dominantes, paleta
  - resumen.json : estadísticas agregadas
  - hojas/       : un fotograma por escena (para revisión visual)
Parámetros fijos (ver CONFIG) para que el resultado sea reproducible.
"""
import csv, json, math, os, subprocess, sys
import numpy as np
import cv2

CONFIG = {
    "fps": 24,
    "ancho": 360, "alto": 640,
    # corte = diferencia de histograma HSV (1 - correlación) alta Y salto de luma/píxeles
    "umbral_corte_hist": 0.35,
    "umbral_corte_pix": 22.0,      # diferencia absoluta media (0-255) mínima
    "escena_min_frames": 6,        # 0,25 s: evita dobles cortes por flashes
    "kmeans_k": 5,
    # movimiento de cámara (por frame, en píxeles de la imagen 360x640)
    "umbral_pan_px": 0.6,          # |tx| o |ty| medio por frame para contar como pan/tilt
    "umbral_zoom_pct": 0.12,       # % de escala medio por frame para contar como zoom
    "umbral_mano_px": 1.2,         # desviación de tx/ty para contar como cámara en mano
}

def leer_frames(ruta, ffmpeg):
    w, h = CONFIG["ancho"], CONFIG["alto"]
    cmd = [ffmpeg, "-v", "error", "-i", ruta, "-vf",
           f"fps={CONFIG['fps']},scale={w}:{h}:flags=area", "-f", "rawvideo",
           "-pix_fmt", "bgr24", "-"]
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE)
    n = w * h * 3
    while True:
        buf = p.stdout.read(n)
        if len(buf) < n:
            break
        yield np.frombuffer(buf, np.uint8).reshape(h, w, 3)
    p.wait()

def metricas_color(bgr):
    f = bgr.astype(np.float32)
    b, g, r = f[..., 0], f[..., 1], f[..., 2]
    y = 0.2126 * r + 0.7152 * g + 0.0722 * b          # luma BT.709
    hsv = cv2.cvtColor(bgr, cv2.COLOR_BGR2HSV)
    lab = cv2.cvtColor(bgr, cv2.COLOR_BGR2LAB).astype(np.float32)
    rg, yb = r - g, 0.5 * (r + g) - b                   # colorido Hasler-Süsstrunk
    colorido = math.sqrt(rg.std() ** 2 + yb.std() ** 2) + 0.3 * math.sqrt(rg.mean() ** 2 + yb.mean() ** 2)
    gris = cv2.cvtColor(bgr, cv2.COLOR_BGR2GRAY)
    return {
        "luma": float(y.mean()), "contraste": float(y.std()),
        "saturacion": float(hsv[..., 1].mean() / 255 * 100),
        "temperatura_rb": float((r - b).mean()),        # >0 cálido, <0 frío
        "lab_a": float(lab[..., 1].mean() - 128), "lab_b": float(lab[..., 2].mean() - 128),
        "colorido": float(colorido),
        "negros_pct": float((y < 16).mean() * 100), "blancos_pct": float((y > 235).mean() * 100),
        "nitidez": float(cv2.Laplacian(gris, cv2.CV_64F).var()),
    }, hsv, gris

def hist_hsv(hsv):
    h = cv2.calcHist([hsv], [0, 1], None, [30, 32], [0, 180, 0, 256])
    return cv2.normalize(h, h).flatten()

def movimiento(g0, g1):
    """Transformación de similitud entre frames: tx, ty (px), escala (%), rotación (°)."""
    p0 = cv2.goodFeaturesToTrack(g0, 300, 0.01, 8)
    if p0 is None or len(p0) < 12:
        return None
    p1, st, _ = cv2.calcOpticalFlowPyrLK(g0, g1, p0, None, winSize=(21, 21), maxLevel=3)
    ok = st.flatten() == 1
    if ok.sum() < 12:
        return None
    M, inl = cv2.estimateAffinePartial2D(p0[ok], p1[ok], method=cv2.RANSAC, ransacReprojThreshold=2.0)
    if M is None or inl is None or inl.sum() < 10:
        return None
    s = math.hypot(M[0, 0], M[1, 0])
    return {"tx": float(M[0, 2]), "ty": float(M[1, 2]),
            "escala_pct": float((s - 1) * 100), "rot_grados": float(math.degrees(math.atan2(M[1, 0], M[0, 0]))),
            "inliers": int(inl.sum())}

def paleta(pixeles, k):
    datos = pixeles.reshape(-1, 3).astype(np.float32)
    datos = datos[:: max(1, len(datos) // 20000)]
    crit = (cv2.TERM_CRITERIA_EPS + cv2.TERM_CRITERIA_MAX_ITER, 30, 0.5)
    cv2.setRNGSeed(42)
    _, lab, cen = cv2.kmeans(datos, k, None, crit, 3, cv2.KMEANS_PP_CENTERS)
    cuenta = np.bincount(lab.flatten(), minlength=k) / len(lab)
    orden = np.argsort(-cuenta)
    return [{"hex": "#%02X%02X%02X" % (int(cen[i][2]), int(cen[i][1]), int(cen[i][0])),
             "pct": round(float(cuenta[i]) * 100, 1)} for i in orden]

def clasificar(movs):
    v = [m for m in movs if m]
    if len(v) < 3:
        return {"movimiento": "indeterminado", "zoom": "ninguno"}
    tx = np.array([m["tx"] for m in v]); ty = np.array([m["ty"] for m in v])
    sc = np.array([m["escala_pct"] for m in v])
    mtx, mty, msc = tx.mean(), ty.mean(), sc.mean()
    jitter = math.hypot(tx.std(), ty.std())
    etiquetas = []
    # el contenido se mueve a la izquierda (tx<0) => la cámara panea a la derecha
    if abs(mtx) >= CONFIG["umbral_pan_px"]:
        etiquetas.append("paneo derecha" if mtx < 0 else "paneo izquierda")
    if abs(mty) >= CONFIG["umbral_pan_px"]:
        etiquetas.append("tilt abajo" if mty < 0 else "tilt arriba")
    if jitter >= CONFIG["umbral_mano_px"]:
        etiquetas.append("cámara en mano")
    zoom = "ninguno"
    if abs(msc) >= CONFIG["umbral_zoom_pct"]:
        zoom = "zoom in" if msc > 0 else "zoom out"
    if not etiquetas and zoom == "ninguno":
        etiquetas.append("fija")
    return {"movimiento": " + ".join(etiquetas), "zoom": zoom,
            "tx_medio": round(float(mtx), 3), "ty_medio": round(float(mty), 3),
            "escala_media_pct": round(float(msc), 4), "zoom_total_pct": round(float((np.prod(1 + sc / 100) - 1) * 100), 2),
            "temblor_px": round(float(jitter), 3)}

def analizar(ruta, salida, ffmpeg):
    nombre = os.path.splitext(os.path.basename(ruta))[0]
    os.makedirs(os.path.join(salida, "hojas"), exist_ok=True)
    filas, hist_prev, gris_prev, frames_bgr = [], None, None, []
    cortes = [0]
    for i, bgr in enumerate(leer_frames(ruta, ffmpeg)):
        m, hsv, gris = metricas_color(bgr)
        h = hist_hsv(hsv)
        m.update({"video": nombre, "frame": i, "t": round(i / CONFIG["fps"], 4), "dif_hist": 0.0, "dif_pix": 0.0})
        mov = None
        if hist_prev is not None:
            m["dif_hist"] = float(1 - cv2.compareHist(hist_prev, h, cv2.HISTCMP_CORREL))
            m["dif_pix"] = float(cv2.absdiff(gris, gris_prev).mean())
            es_corte = m["dif_hist"] > CONFIG["umbral_corte_hist"] and m["dif_pix"] > CONFIG["umbral_corte_pix"]
            if es_corte and i - cortes[-1] >= CONFIG["escena_min_frames"]:
                cortes.append(i)
            else:
                mov = movimiento(gris_prev, gris)
        for k in ("tx", "ty", "escala_pct", "rot_grados", "inliers"):
            m[k] = mov[k] if mov else ""
        filas.append(m)
        frames_bgr.append(cv2.resize(bgr, (180, 320), interpolation=cv2.INTER_AREA))
        hist_prev, gris_prev = h, gris
    n = len(filas)
    with open(os.path.join(salida, f"{nombre}_frames.csv"), "w", newline="", encoding="utf-8") as fh:
        w = csv.DictWriter(fh, fieldnames=list(filas[0].keys())); w.writeheader(); w.writerows(filas)
    escenas = []
    limites = cortes + [n]
    for j in range(len(cortes)):
        a, b = limites[j], limites[j + 1]
        tramo = filas[a:b]
        movs = [{k: f[k] for k in ("tx", "ty", "escala_pct")} if f["tx"] != "" else None for f in tramo[1:]]
        medio = frames_bgr[(a + b) // 2]
        cv2.imwrite(os.path.join(salida, "hojas", f"{nombre}_esc{j + 1:02d}.jpg"), medio)
        e = {"video": nombre, "escena": j + 1, "frame_ini": a, "frame_fin": b - 1,
             "t_ini": round(a / CONFIG["fps"], 3), "t_fin": round(b / CONFIG["fps"], 3),
             "duracion_s": round((b - a) / CONFIG["fps"], 3), "frames": b - a}
        for k in ("luma", "contraste", "saturacion", "temperatura_rb", "colorido"):
            e[k] = round(float(np.mean([f[k] for f in tramo])), 2)
        e.update(clasificar(movs))
        e["paleta"] = " ".join(p["hex"] for p in paleta(np.stack(frames_bgr[a:b:max(1, (b - a) // 6)]), 3))
        escenas.append(e)
    with open(os.path.join(salida, f"{nombre}_escenas.csv"), "w", newline="", encoding="utf-8") as fh:
        claves = []
        for e in escenas:
            claves += [k for k in e if k not in claves]
        w = csv.DictWriter(fh, fieldnames=claves); w.writeheader(); w.writerows(escenas)
    dur = np.array([e["duracion_s"] for e in escenas])
    todos = np.stack(frames_bgr[:: max(1, n // 40)])
    def est(k):
        v = np.array([f[k] for f in filas], dtype=float)
        return {"media": round(float(v.mean()), 2), "p10": round(float(np.percentile(v, 10)), 2),
                "p90": round(float(np.percentile(v, 90)), 2)}
    resumen = {"video": nombre, "frames_24fps": n, "duracion_s": round(n / CONFIG["fps"], 3),
               "escenas": len(escenas), "cortes_por_minuto": round(len(cortes[1:]) / (n / CONFIG["fps"]) * 60, 2),
               "duracion_escena": {"media": round(float(dur.mean()), 3), "mediana": round(float(np.median(dur)), 3),
                                   "min": round(float(dur.min()), 3), "max": round(float(dur.max()), 3)},
               "color": {k: est(k) for k in ("luma", "contraste", "saturacion", "temperatura_rb", "lab_a", "lab_b",
                                            "colorido", "negros_pct", "blancos_pct", "nitidez")},
               "paleta_global": paleta(todos, CONFIG["kmeans_k"]),
               "movimientos": {}, "zooms": {}}
    for e in escenas:
        for etq in e["movimiento"].split(" + "):
            resumen["movimientos"][etq] = resumen["movimientos"].get(etq, 0) + 1
        resumen["zooms"][e["zoom"]] = resumen["zooms"].get(e["zoom"], 0) + 1
    return resumen, escenas

if __name__ == "__main__":
    carpeta, salida = sys.argv[1], sys.argv[2]
    ffmpeg = sys.argv[3] if len(sys.argv) > 3 else "ffmpeg"
    os.makedirs(salida, exist_ok=True)
    resumenes = []
    for f in sorted(os.listdir(carpeta)):
        if f.lower().endswith(".mp4"):
            r, _ = analizar(os.path.join(carpeta, f), salida, ffmpeg)
            resumenes.append(r)
            print(json.dumps(r, ensure_ascii=False))
    with open(os.path.join(salida, "resumen.json"), "w", encoding="utf-8") as fh:
        json.dump({"config": CONFIG, "videos": resumenes}, fh, ensure_ascii=False, indent=2)
