# Scripts de medición

Son los scripts que produjeron los números de la biblia. Sirven para auditar un video ya editado con exactamente el mismo método.

Requisitos: Python 3.10+ (probado con 3.13), ffmpeg y `pip install -r requirements.txt`. Para Whisper en GPU NVIDIA, añade al PATH las carpetas `site-packages/nvidia/cublas/bin` y `site-packages/nvidia/cudnn/bin` del entorno; sin GPU, el script usa la CPU automáticamente.

```
python analizar.py <carpeta_videos> <carpeta_datos> <ruta_ffmpeg>
python beats.py <carpeta_videos> <carpeta_datos> <ruta_ffmpeg>
FFMPEG=<ruta_ffmpeg> python transcribir.py <carpeta_videos> <carpeta_datos>
python guion_metricas.py <carpeta_datos> estructura.json
```

| Script | Mide | Salida |
| --- | --- | --- |
| `analizar.py` | Por frame a 24 fps: luma, contraste, saturación, temperatura, colorido, recortes, nitidez y movimiento de cámara. También cortes duros y paletas. | `V_frames.csv`, `V_escenas.csv`, `resumen.json`, `hojas/` |
| `beats.py` | Beats visuales (cambio ≥ 9/255 en 0,5 s), movimiento robusto por beat y sonoridad EBU R128 | `V_beats.csv`, `resumen_beats.json` |
| `transcribir.py` | Transcripción con marcas por palabra, PPM, pausas | `V_transcripcion.json`, `V_guion.txt`, `resumen_habla.json` |
| `guion_metricas.py` | Gancho, ítems, posición del CTA, frases y sincronía beat–frase | `resumen_guion.json` |

`guion_metricas.py` necesita un `estructura.json` con los bloques de cada video (tipo, inicio, fin, descripción); `estructura_ejemplo.json` es el de los 6 videos de referencia. Tiene los nombres V1…V6 fijos dentro del script: cámbialos por los de tus videos.

Compara los resultados con `../../assets/objetivos.json`.
