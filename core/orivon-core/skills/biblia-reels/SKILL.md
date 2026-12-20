---
name: biblia-reels
description: >-
  Biblia de estilo para reels verticales en español de ~60 s (explicadores de IA/tecnología y humor animado), medida frame a frame a 24 fps sobre 6 videos de referencia. Úsala para escribir guiones, storyboards, planes de edición, prompts de animación, paletas, subtítulos o CTAs de reels/TikToks/Shorts, y para auditar si un guion o video cumple el estilo (palabras por minuto, gancho, ritmo de cortes, colorimetría, zoom, estructura). Actívala siempre que alguien pida un reel, short, TikTok, video corto, guion de 60 segundos, "video como estos", contenido de herramientas de IA o Claude Code en formato vertical, aunque no mencione la biblia. Style bible for Spanish vertical short-form reels: scripts, storyboards, edit plans, audits.
license: Uso interno
metadata:
  version: "1.0"
  fuente: "Biblia de estilo de video, análisis de 6 reels a 24 fps (2026-12-20)"
  compatible: "Cualquier LLM. Funciona sin herramientas; los scripts son opcionales (Python 3.10+)."
---

# Biblia de reels

Esta skill convierte una biblia de estilo medida (no opinada) en reglas para producir reels nuevos que suenen y se vean como los 6 de referencia. Todos los números salen de medir los videos frame a frame; los rangos son mínimo–máximo observados y el "objetivo" es la mediana. Cuando dudes entre dos opciones, elige la que acerque el resultado a la mediana.

Funciona con o sin herramientas: si no puedes ejecutar código, aplica las reglas de este archivo a mano. Si puedes ejecutar Python, `scripts/validar_guion.py` revisa un guion en segundos y no necesita librerías.

## Qué tipo de pedido es

Identifica el modo antes de escribir nada:

| Pedido | Modo | Entrega |
| --- | --- | --- |
| "Hazme un guion / reel / short sobre X" | **Guion** | Guion con marcas de tiempo + notas visuales (formato abajo) |
| "Storyboard", "plan de edición", "qué se ve en cada segundo", prompts para animar | **Storyboard** | Tabla de beats con tiempo, voz, visual, texto en pantalla, movimiento |
| "¿Este guion/video cumple?", "revísalo", "mejóralo" | **Auditoría** | Tabla métrica → valor → objetivo → veredicto, y luego la versión corregida |
| "Dame la paleta / tipografía / estilo de subtítulos" | **Dirección de arte** | Valores concretos (hex, tamaños, posiciones) de la sección de estilo |

Si falta el tema o el formato (lista, tutorial, herramienta, humor), elige el formato que mejor sirva al tema y dilo en una línea; no detengas el trabajo para preguntar.

## Los cuatro formatos

Los 6 videos de referencia caen en cuatro plantillas. Elige una:

1. **Lista de herramientas** (el más usado): "N cosas/plugins/manías". Gancho con número → N ítems de ~10 s → giro → CTA → remate.
2. **Tutorial-truco** (versión corta, ~28 s): pregunta "¿Sabías que…?" → 2 pasos demostrados en pantalla → CTA.
3. **Herramienta nueva** (narrativa): "¿Qué pasaría si…?" → quién la lanzó → problema → cómo se usa → reglas → re-gancho "lo más brutal" → CTA.
4. **Humor observacional**: "N cosas que hacen los X" → ítems con escena cómica → dato sorpresa ("un médico lo estudió") → conclusión en 3 palabras → CTA. Variante chiste corto (~15 s): planteo → pausa de 1,5 s → remate rimado → firma muda.

Las plantillas completas con tiempos están en `references/plantillas.md`. Léelas cuando escribas un guion o storyboard.

## Reglas de guion (las que más pesan)

- **Arranque en frío.** La primera palabra suena en el frame 0. Sin saludo, sin "hola chicos", sin presentar al autor. El espectador decide en 2–3 s.
- **Gancho de 3,5–4,8 s y 12–15 palabras** que diga cuántos ítems vienen o qué se gana. Fórmulas probadas: "Nunca, nunca, nunca uses X sin estos N", "Antes de X, arregla estas N manías", "¿Sabías que…?", "¿Qué pasaría si…?", "N cosas que hacen los X y que nadie ha logrado entender".
- **Densidad:** 180 palabras por minuto sobre la duración total (rango 164–210), es decir, ~3 palabras por segundo. Un reel de 60 s lleva 175–200 palabras. Sin pausas de más de 0,5 s: el silencio hace que la gente deslice.
- **Frases cortas:** 7–14 palabras de media. Se permiten fragmentos sin verbo ("Manía dos.", "Un archivo, cuatro órdenes.").
- **Ítems de 9–12 s cada uno, entre 2 y 5.** Cada ítem es un mini problema → solución: número + defecto en lenguaje de la calle + nombre propio de la herramienta + beneficio concreto.
- **El mejor ítem al final o marcado:** "el que más recomiendo", "lo más brutal".
- **Re-gancho entre el 65 % y el 80 % del video** ("Pero espera, que viene lo más brutal", "Y aunque no lo creas…", "Letra pequeña:") para frenar el abandono.
- **CTA cuando ya pasó el 85–94 % del video (mediana 91 %), con una duración de 2,4–4,8 s.** El más eficaz es "Comenta [PALABRA] y te mando [recurso gratis]". Alternativas: "Guárdalo y sígueme para más…", "Tienes el link en la bio".
- **Remate opcional de 3–4 s** con frase-contraste ("Claude programa rápido… y tú arreglas despacio") o cierre circular (volver a la imagen del inicio).
- **Tono:** tuteo constante (4–11 % de las palabras en segunda persona), coloquial, con expresiones locales ("estás en el horno", "a lo loco"). La IA se personifica con manías, como si fuera un personaje.
- **Autoridad prestada:** cifras ("300.000 estrellas en GitHub"), nombres conocidos, "un médico lo estudió". Usa solo datos que el usuario te dio o que puedas verificar; si no tienes el dato, deja un marcador `[DATO: …]` en vez de inventarlo.

## Reglas visuales

- **Formato:** 9:16, 1080×1920 (mínimo 720×1280), 30 fps. Deja libre el 8–10 % de arriba y de abajo para la interfaz de la app.
- **Ritmo:** un cambio visual (beat) cada 1,6 s de mediana (1,2–2,1 s en la mayoría; ~30 beats por minuto). Casi no hay cortes duros (0–8 por video): los elementos entran y salen sobre un mismo fondo.
- **"Mostrar lo que se dice":** cada sustantivo importante aparece dibujado en el segundo en que se nombra. Por ejemplo, "mil líneas" es una pila de papeles y "en nada" es un grillo en una cabeza vacía.
- **Cámara fija ≥ 90 % del tiempo.** Lo que se anima son los objetos.
- **Zoom:** nunca lento tipo Ken Burns. Solo *crash zooms* de 4–8 frames (0,17–0,33 s), de 1 a 3 por video, en remates o para señalar un dato. Las sacudidas de 1,5–2,5 px durante 0,5–1,5 s, solo en exclamaciones.
- **Composición base:** texto en el tercio superior, objeto-explicación en el centro (tarjeta, lista, gráfico) y personaje o mascota anclado abajo. Firma @usuario en el último 10 % del cuadro.
- **Subtítulos karaoke siempre**, de 1 a 4 palabras a la vez, con la palabra activa resaltada (negrita blanca, color de acento o píldora de color).
- **Contador de progreso** visible durante las listas (1/4, 0/5, casillas que se marcan ✓).
- **Señales:** X roja sobre el problema y ✓ verde sobre la solución.

## Colorimetría (estilo tech)

| Parámetro | Objetivo | Rango |
| --- | --- | --- |
| Fondo | Azul noche, 60–80 % del cuadro | #0D161F, #0F1330, #11152D, #18224A, #0B0C13 |
| Luma media | 50 / 255 | 44–60 |
| Saturación media | 55 % | 43–69 % |
| Temperatura (R−B) | −16 (fría) | −7 a −44 |
| Blancos > 235 | ≤ 6 % | 1–9 % |
| Texto | Blanco roto | #EAE6E5, #EEE8E3, #F2EBEA (no #FFFFFF) |
| Acentos | Uno frío + uno cálido | Cian #40B1D1, violeta #485FA1, ámbar #D89B5F, terracota #8C5A43 |
| Semántica | Rojo = error/no; verde = solución/sí | — |

Los colores son planos de ilustración o UI, sin grano ni etalonaje de cine. En humor, la paleta cambia por escena (telón rojo para abrir y cerrar, celeste en el baño, violeta de noche).

## Audio

Voz en off continua, masterizada a −14 LUFS integrados y con pico real ≤ −1 dBFS. Música baja bajo la voz.

## Formatos de entrega

**Guion** (modo Guion):

```
TÍTULO: …   FORMATO: Lista de herramientas   DURACIÓN: 60 s   PALABRAS: ~185
[0:00–0:04] GANCHO
VOZ: …
VISUAL: …   TEXTO EN PANTALLA: …
[0:04–0:15] ÍTEM 1
…
[0:51–0:56] CTA
…
CHEQUEO: palabras=…, ppm≈…, gancho=… s, CTA al …%, ítems=… (todo dentro de rango / qué se desvía)
```

Termina siempre con la línea CHEQUEO: cuenta las palabras y calcula ppm = palabras ÷ segundos × 60. Si algo cae fuera de rango, corrígelo antes de entregar en vez de solo avisarlo.

**Storyboard** (modo Storyboard): una tabla con una fila por beat (~1,6 s; ~35 filas en 60 s):

| Tiempo | Voz (palabras exactas) | Visual (qué entra/sale) | Texto en pantalla | Movimiento |
| --- | --- | --- | --- | --- |

En la columna de movimiento usa solo: fijo, entra (pop/desliza), sale, crash zoom in/out, sacudida, tacha (X), aprueba (✓).

**Auditoría** (modo Auditoría): tabla de métricas con veredicto (✓ dentro de rango, ⚠ cerca del borde, ✗ fuera), los 3 cambios que más acercan el material al estilo y la versión corregida.

## Herramientas opcionales

- `scripts/validar_guion.py guion.txt [--duracion 60]`: solo usa la librería estándar de Python. Cuenta palabras y calcula ppm, gancho, posición del CTA, número de ítems y largo de las frases, y compara todo con `assets/objetivos.json`. Entiende guiones con marcas `[m:ss–m:ss]` y también texto plano.
- `scripts/generar_local.py "tema"`: genera un guion con una IA local (Ollama, o cualquier servidor compatible con OpenAI, como LM Studio), lo mide con el validador y le devuelve al modelo las correcciones por bloque hasta 4 rondas. Úsalo con modelos pequeños, que respetan la estructura pero cuentan mal las palabras.
- `PROMPT_SISTEMA.md` y `Modelfile`: la versión condensada de esta skill (~900 palabras) para IAs sin soporte de skills o con poco contexto. Se pega como prompt de sistema, o se crea un modelo con `ollama create biblia-reels -f Modelfile`.
- `scripts/analisis/`: los scripts que midieron la biblia (OpenCV + faster-whisper; ver `scripts/analisis/README.md`). Sirven para auditar un video ya editado con los mismos números.
- `assets/objetivos.json`: todos los objetivos y rangos en formato legible por máquina.

## Referencias (léelas según el caso)

- `references/biblia.md`: la biblia completa (inventario, colorimetría por video, estilo por video, escenas segundo a segundo, cámara, temas y estadísticas). Léela si el usuario pide detalles, comparaciones o "como el video X".
- `references/plantillas.md`: plantillas de los 4 formatos con tiempos, fórmulas de gancho y CTA, y un guion de ejemplo completo. Léela siempre en los modos Guion y Storyboard.
