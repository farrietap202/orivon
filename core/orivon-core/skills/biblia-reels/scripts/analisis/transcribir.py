"""Transcripción con marcas de tiempo por palabra y métricas de habla.

Uso: python transcribir.py <carpeta_videos> <carpeta_salida>
Modelo: faster-whisper large-v3-turbo, beam 5, VAD activado, temperatura 0 (determinista).
Salida por video: <V>_transcripcion.json (segmentos + palabras) y <V>_guion.txt
Métricas: palabras, PPM sobre duración total, PPM sobre tiempo de habla, pausas > 0,5 s.
"""
import json, os, subprocess, sys
import numpy as np
from faster_whisper import WhisperModel

FFMPEG = os.environ.get("FFMPEG", "ffmpeg")

def audio_16k(ruta):
    """Audio mono 16 kHz float32 vía ffmpeg (evita depender de PyAV)."""
    raw = subprocess.run([FFMPEG, "-v", "error", "-i", ruta, "-ac", "1", "-ar", "16000", "-f", "f32le", "-"],
                         capture_output=True, check=True).stdout
    return np.frombuffer(raw, np.float32).copy()

def cargar():
    try:
        return WhisperModel("large-v3-turbo", device="cuda", compute_type="float16")
    except Exception as e:
        print("CUDA no disponible, uso CPU:", e)
        return WhisperModel("large-v3-turbo", device="cpu", compute_type="int8")

def main(carpeta, salida):
    os.makedirs(salida, exist_ok=True)
    modelo = cargar()
    resumen = []
    for f in sorted(os.listdir(carpeta)):
        if not f.lower().endswith(".mp4"):
            continue
        nombre = os.path.splitext(f)[0]
        try:
            segs, info = modelo.transcribe(audio_16k(os.path.join(carpeta, f)), beam_size=5, word_timestamps=True,
                                           vad_filter=True, temperature=0.0)
            segs = list(segs)
        except RuntimeError as e:
            print("Fallo en GPU, reintento en CPU:", e)
            modelo = WhisperModel("large-v3-turbo", device="cpu", compute_type="int8")
            segs, info = modelo.transcribe(audio_16k(os.path.join(carpeta, f)), beam_size=5, word_timestamps=True,
                                           vad_filter=True, temperature=0.0)
            segs = list(segs)
        palabras = [{"w": w.word.strip(), "ini": round(w.start, 3), "fin": round(w.end, 3), "p": round(w.probability, 3)}
                    for s in segs for w in (s.words or [])]
        habla = sum(p["fin"] - p["ini"] for p in palabras)
        pausas = [round(b["ini"] - a["fin"], 3) for a, b in zip(palabras, palabras[1:]) if b["ini"] - a["fin"] > 0.5]
        dur = info.duration
        r = {"video": nombre, "idioma": info.language, "prob_idioma": round(info.language_probability, 3),
             "duracion_s": round(dur, 3), "palabras": len(palabras),
             "ppm_total": round(len(palabras) / dur * 60, 1) if dur else 0,
             "tiempo_habla_s": round(habla, 2),
             "ppm_habla": round(len(palabras) / habla * 60, 1) if habla else 0,
             "primera_palabra_s": palabras[0]["ini"] if palabras else None,
             "ultima_palabra_s": palabras[-1]["fin"] if palabras else None,
             "pausas_mayores_05s": len(pausas), "pausa_max_s": max(pausas) if pausas else 0}
        with open(os.path.join(salida, f"{nombre}_transcripcion.json"), "w", encoding="utf-8") as fh:
            json.dump({"resumen": r, "segmentos": [{"ini": round(s.start, 2), "fin": round(s.end, 2), "texto": s.text.strip()} for s in segs],
                       "palabras": palabras}, fh, ensure_ascii=False, indent=1)
        with open(os.path.join(salida, f"{nombre}_guion.txt"), "w", encoding="utf-8") as fh:
            for s in segs:
                fh.write(f"[{s.start:06.2f}-{s.end:06.2f}] {s.text.strip()}\n")
        resumen.append(r)
        print(json.dumps(r, ensure_ascii=False))
    with open(os.path.join(salida, "resumen_habla.json"), "w", encoding="utf-8") as fh:
        json.dump(resumen, fh, ensure_ascii=False, indent=2)

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
