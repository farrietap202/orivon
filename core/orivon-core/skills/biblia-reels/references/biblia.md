# Biblia de estilo de reels: datos completos

Análisis frame a frame a 24 fps de 6 reels verticales en español (6.839 frames, 4 min 45 s en total). V1 y V2 son humor animado; V3–V6 son explicadores de IA/programación. Los objetivos de la skill salen de los cinco narrados (V2–V6).

## Contenido

1. Inventario
2. Colorimetría por video
3. Estilo visual por video
4. Escenas, beats y duraciones
5. Cámara y zoom
6. Temas
7. Guion y palabras por minuto
8. Estructura de guion
9. Metodología y límites

---

## 1. Inventario

| Video | Género | Técnica visual | Duración (s) | fps original | LUFS | Pico (dBFS) |
| --- | --- | --- | --- | --- | --- | --- |
| V1 | Humor (chiste corto) | Dibujo 2D lineal, personaje blanco | 14,6 | 24 | −14,1 | −4,6 |
| V2 | Humor de pareja / observacional | Ilustración vectorial 2D animada | 62,2 | 30 | −14,2 | −0,6 |
| V3 | Tutorial de herramienta (GitHub + IA) | Pantalla real filmada + mano | 27,7 | 30 | −21,1 | −3,4 |
| V4 | Lista de IA: 4 manías de Claude Code | Motion graphics, mascotas pixel art | 60,4 | 30 | −14,1 | −2,1 |
| V5 | Lista de IA: Top 5 plugins de Claude Code | Ilustración plana de escritorio + tarjetas UI | 57,7 | 30 | −14,1 | −1,2 |
| V6 | Herramienta de IA: skill ub-mode (Clean Code) | Motion graphics de tarjetas UI sobre fondo oscuro | 62,8 | 30 | −14,1 | −2,8 |

Todos son 9:16 a 720×1280. Cinco de seis están masterizados a −14 LUFS, la normalización de Instagram/TikTok/YouTube.

## 2. Colorimetría por video

| Video | Luma media (0–255) | Contraste (σ) | Saturación (%) | R−B | Colorido | Negros <16 (%) | Blancos >235 (%) | Paleta (k-means, % de píxeles) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| V1 | 194 | 86 | 14 | +7 | 22 | 8 | 63 | #FEFCFE 61 · #121013 16 · #C8B9AD 11 · #B88B6B 7 · #505560 6 |
| V2 | 84 | 53 | 60 | 0 (−61 a +51) | 74 | 5 | 2 | #271830 43 · #75322B 15 · #306895 15 · #C3895F 13 · #B1CFDE 13 |
| V3 | 56 | 52 | 43 | −7 | 18 | 45 | 9 | #0B0C13 63 · #242941 18 · #F2EBEA 10 · #50546E 6 · #BAA69C 3 |
| V4 | 48 | 60 | 52 | −17 | 39 | 13 | 6 | #0D161F 80 · #EAE6E5 9 · #334650 5 · #B8846C 3 · #40B1D1 3 |
| V5 | 60 | 53 | 59 | −15 | 52 | 5 | 3 | #18224A 44 · #11152D 30 · #8C5A43 15 · #EEE8E3 7 · #C19A85 5 |
| V6 | 44 | 37 | 69 | −44 | 48 | 15 | 1 | #0F1330 58 · #202C5B 21 · #485FA1 18 · #D89B5F 2 · #E1E0EB 1 |

Cómo leer las columnas: luma y contraste van en escala 0–255. Saturación es el canal S de HSV. R−B es la temperatura: un valor positivo es cálido y uno negativo, frío. El colorido es la métrica de Hasler–Süsstrunk; por encima de 45 la imagen es "bastante colorida".

Reglas que se repiten en V3–V6:

- **Fondo azul marino o azul-negro** en el 60–80 % del cuadro, nunca negro neutro.
- **Un acento cálido y uno frío:** cian + ámbar (V4), ámbar + violeta (V6), terracota + amarillo (V5).
- **Rojo = error o "no"** (tachones, "SIN PREGUNTAR", "Límite alcanzado") y **verde = solución** (checks, "GRATIS", "REAL"). El código es el mismo en V2, V4, V5 y V6.
- **Texto en blanco roto**, con las palabras clave en el color de acento.
- **Colores planos de ilustración o UI**, sin grano ni etalonaje.

En humor, la paleta sirve a la escena: V2 usa telón rojo y ladrillo para abrir y cerrar, celeste en el baño, violeta de noche y azul para los datos médicos.

## 3. Estilo visual por video

| Video | Personaje / mascota | Subtítulos | Titular fijo | Firma | Recurso propio |
| --- | --- | --- | --- | --- | --- |
| V1 | Muñeco blanco con traje y corbata roja | Texto grande negro arriba a la izquierda, frase acumulativa | No | Manuscrita al final | Boca animada sincronizada con la voz |
| V2 | Pareja (él naranja, ella verde azulado) | Arriba al centro, karaoke: palabra activa en blanco negrita y resto en gris | No | Ninguna | Telón que abre y cierra; objetos-símbolo (batería al 3 %, grillo, termómetro, testamento) |
| V3 | Mano/dedo | Arriba al centro, karaoke con palabra activa en negrita y marca encima | No | Sobre el subtítulo | URL que se edita en vivo |
| V4 | Robot naranja + programador en pixel art | Abajo, en mayúsculas grandes, con la palabra activa en cian brillante | Sí: 2 líneas, blanco + cian/ámbar con brillo | Abajo | Marcador 1–2–3–4 que se va tachando con ✓ |
| V5 | Programador ilustrado + perro shiba | Arriba al centro, minúscula, palabra activa con recuadro | "Top 5" con contador de 0/5 a 5/5 | En la mesa | Lista que se rellena; los ítems aún no revelados van desenfocados |
| V6 | Ninguno hasta el CTA (avatar) | Arriba, palabra activa en píldora violeta | Píldora ámbar con el tema del bloque | En píldora abajo | Diagramas que se construyen caja por caja |

Rasgos comunes:

- **Tipografía:** sans-serif geométrica en negrita (tipo Montserrat/Poppins). V5 mezcla una serif cursiva para los títulos.
- **Subtítulos:** quemados en el 100 % de los videos y en estilo karaoke en los 5 narrados.
- **Sin presentador:** ningún video tiene a una persona real hablando a cámara.

## 4. Escenas, beats y duraciones

Escena = corte duro o cambio de fondo. Beat = cambio visible de composición: diferencia media ≥ 9/255 entre frames separados 0,5 s, con al menos 0,5 s entre beats.

| Video | Cortes duros | Escenas | Escena media (s) | Beats | Beats/min | Mediana de beat (s) | P10–P90 de beat (s) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| V1 | 1 | 2 | 7,3 | 6 | 24,7 | 1,73 | 1,15–4,42 |
| V2 | 8 | 9 | 6,9 | 27 | 26,1 | 1,50 | 0,78–4,54 |
| V3 | 5 | 6 | 4,6 | 21 | 45,4 | 1,17 | 0,58–2,38 |
| V4 | 0 | 1 | 60,3 | 34 | 33,9 | 1,58 | 0,60–3,11 |
| V5 | 6 | 7 | 8,2 | 28 | 29,2 | 2,08 | 0,91–3,08 |
| V6 | 1 | 2 | 31,4 | 14 | 13,4 | 3,44 | 2,89–6,73 |

En las listas, los beats coinciden con el inicio de una frase más de lo que daría el azar: V4 en el 36 % de los casos y V5 en el 44 %, frente a un ≈ 15 % esperable por azar. Es decir, la imagen cambia cuando empieza una idea.

### Escenas por video

**V1 (14,6 s):** 0–4,1 s, personaje en una sala con subtítulo pequeño. 4,1–14,6 s, corte a primer plano en traje sobre blanco con texto grande; la firma aparece a los 10,3 s y se mantiene 4 s en silencio.

**V2 (62,2 s):** 0–6,8 s, escenario con telón donde aparecen los 3 objetos-símbolo. 6,8–12,7 s, puerta del baño con reloj de 00:01 a 00:40. 12,7–23,3 s, él en el inodoro con el celular al 3 %. 23,3–30,9 s, sofá, "¿En qué piensas?", y crash zoom a la cara. 30,9–34,4 s, dentro de la cabeza: grillo y pantalla de carga. 34,4–45,0 s, cama, termómetro a 37,2 °C, sopa y testamento. 45,0–54,2 s, gráfico de barras él/ella y "ESTUDIO MÉDICO REAL". 54,2–62,0 s, vuelta al escenario y botón +SÍGUEME.

**V3 (27,7 s):** 0–3,6 s, repositorio en GitHub. 3,6–12,0 s, la URL pasa de hub a diagram, Enter y diagrama interactivo. 12,0–15,3 s, código de un archivo. 15,3–18,3 s, la URL pasa a ingest y aparece la página resumen (único fondo claro). 18,3–24,1 s, ChatGPT explica el proyecto. 24,1–27,7 s, teléfono con el perfil y el link en la bio.

**V4 (60,4 s, sin cortes):** 0–4,4 s, portada "4 MANÍAS". 4,4–16,8 s, manía 1 + Superpowers (contador de estrellas, plan, barrera "PRUEBA"). 16,8–27,5 s, manía 2 + reglas de Karpathy (contador de 1.000 a 100). 27,5–38,5 s, manía 3 + I Have ADHD (trituradora "ADIÓS RELLENO"). 38,5–48,1 s, manía 4 + Claude Octopus (12 modelos). 48,1–51,8 s, letra pequeña. 51,8–56,3 s, "COMENTA «IA»". 56,3–60,4 s, "CLAUDE: RÁPIDO / TÚ: DESPACIO".

**V5 (57,7 s):** 0–10,3 s, sello "NUNCA", Top 5 en 0/5 y #1 Playwright. 10,3–12,8 s, navegador con botón roto. 12,8–29,8 s, #2 OmniRoute y #3 Headroom. 29,8–32,1 s, tarjetas de contexto. 32,1–48,5 s, #4 MemPalace y #5 Frontend Design. 48,5–53,1 s, maqueta "Hecho a mano · PRO". 53,1–57,7 s, Top 5 completo y "Comenta CLAUDE".

**V6 (62,8 s):** 0–20,1 s, fondo azul con ondas: libro Clean Code, tarjeta del autor, ub-mode, prompt tachado y espagueti. 20,1–62,8 s, fondo azul-violeta: SKILL.md, /ub-mode, "TIRAR CÓDIGO A LO LOCO" tachado, fases TDD y refactor (el beat más largo, 13,3 s), "LO MÁS BRUTAL", tres jueces y CTA.

## 5. Cámara y zoom

| Video | Encuadre fijo (% tiempo) | Frames con movimiento (%) | Movimientos | Zooms |
| --- | --- | --- | --- | --- |
| V1 | 100 | 0 | Ninguno | Ninguno |
| V2 | 87 | 20 | Tilt de apertura, paneo corto, una sacudida | Zoom out del telón (0–3,3 s); zoom in al celular (+2 a +6 %/frame); crash zoom a la cara (hasta +38 %/frame, 0,3 s) |
| V3 | 75 | 42 | Cámara en mano (filmación real) | Punch-ins de hasta +17 %/frame sobre la URL; zoom in al diagrama |
| V4 | 92 | 16 | Sacudidas de impacto en exclamaciones | Micro punch-ins de 3 frames |
| V5 | 100 | 6 | Ninguno | Ninguno (solo escalan los objetos) |
| V6 | 100 | 3 | Ninguno | Ninguno (las tarjetas entran con fundido y desplazamiento) |

Conclusión: la cámara no se mueve y se animan los objetos. Los zooms son *crash zooms* de 4–8 frames que funcionan como puntuación; ningún video usa zoom lento.

## 6. Temas

| Video | Problema | Solución o remate | Nombres usados |
| --- | --- | --- | --- |
| V1 | Decir algo vulgar | Frase formal rimada | — |
| V2 | Baño eterno, "en nada", gripe de hombre | Explicación tierna + "un médico lo estudió" | — |
| V3 | Un repositorio grande es difícil de leer | Cambiar hub por diagram o ingest en la URL | GitHub, GitDiagram, Gitingest, ChatGPT, Claude |
| V4 | Programa sin preguntar, escribe de más, rellena, se cree infalible | Un plugin o skill por defecto | Superpowers, reglas de Karpathy, I Have ADHD, Claude Octopus |
| V5 | No ve la pantalla, se queda sin límite, malgasta tokens, olvida, diseña genérico | Un plugin por problema | Playwright, OmniRoute, Headroom, MemPalace, Frontend Design |
| V6 | Espagueti y tests falsos | TDD, refactor y tres jueces automáticos | ub-mode, Claude Code, Cursor |

Patrones:

- **Problema → herramienta**, siempre en ese orden.
- **IA personificada** con manías.
- **Autoridad prestada:** cifras de GitHub y nombres conocidos.
- **Promesa de "gratis/fácil".**
- **Número en el titular.**

## 7. Guion y palabras por minuto

| Video | Palabras | Duración (s) | PPM total | PPM de habla | Pausas > 0,5 s | Palabras/oración | Preguntas | 2.ª persona (%) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| V1 | 27 | 14,2 | 114 | 196 | 1 (1,6 s) | 27 | 0 | 0 |
| V2 | 170 | 62,1 | 164 | 200 | 5 (máx. 0,74 s) | 9,9 | 1 | 4,7 |
| V3 | 83 | 27,7 | 180 | 207 | 0 | 13,8 | 1 | 10,8 |
| V4 | 177 | 60,3 | 176 | 206 | 0 | 6,8 | 0 | 7,3 |
| V5 | 202 | 57,6 | 210 | 247 | 0 | 9,6 | 2 | 6,4 |
| V6 | 194 | 62,8 | 185 | 207 | 0 | 13,9 | 1 | 4,1 |

En los seis videos la voz empieza en el frame 0. Por ventanas de 10 s, el ritmo se mantiene entre 156 y 234 ppm y solo baja en la ventana del CTA. El registro es tuteo coloquial con giros locales ("estás en el horno", "a lo loco", "sopita") y el cierre es en imperativo (comenta, sígueme, guárdalo).

## 8. Estructura de guion

Bloques anotados (en segundos):

| Video | Gancho | Promesa | Ítems | Giro | Conclusión/remate | CTA |
| --- | --- | --- | --- | --- | --- | --- |
| V1 | 0–2,6 | — | — | — | Remate 4,2–10,3 (tras 1,6 s de pausa) | — (firma muda 10,3–14,6) |
| V2 | 0–3,5 | 3,9–6,2 | 6,4–22,3 · 22,9–33,4 · 34,1–44,5 | 44,7–53,6 | 54,1–58,6 | 58,6–60,9 |
| V3 | 0–4,8 | — | 5,3–12,4 · 12,7–23,4 | — | — | 23,7–26,6 |
| V4 | 0–4,0 | — | 4,4–16,6 · 16,8–27,5 · 27,5–38,5 · 38,9–48,0 | 48,2–51,3 | Remate 56,0–59,6 | 51,6–56,0 |
| V5 | 0–3,8 | — | 4,1–12,5 · 12,8–21,0 · 21,2–31,9 · 32,1–40,3 · 40,5–53,5 | — | — | 53,8–56,7 |
| V6 | 0–8,5 | 8,5–15,0 | 15,0–20,9 · 20,9–26,1 · 26,1–40,0 · 42,0–57,2 | 40,0–41,6 | — | 57,2–62,0 |

Resumen: gancho de 3,5–4,8 s (mediana 4,0 s) y 12–15 palabras; ítems de 9–12 s (media 10,3 s); giro entre el 64 % y el 80 % del video; CTA entre el 85 % y el 94 % (mediana 91 %), de 2,4–4,8 s. No hay introducción, ni presentación del autor, ni saludo.

## 9. Metodología y límites

- **Vídeo:** remuestreo a 24 fps con ffmpeg y análisis frame a frame con OpenCV. Por frame se miden luma BT.709, contraste, saturación HSV, temperatura R−B, Lab, colorido de Hasler–Süsstrunk, % de negros y de blancos, nitidez y movimiento (Lucas–Kanade + similitud RANSAC: desplazamiento, escala y rotación). Las paletas salen de k-means con k = 5 y semilla 42.
- **Beats:** diferencia media de píxeles en una ventana de 0,5 s sobre gris de 90×160 desenfocado, con un umbral de 9/255.
- **Audio:** transcripción con faster-whisper large-v3-turbo a temperatura 0 y marcas de tiempo por palabra; sonoridad EBU R128 con el filtro ebur128 de ffmpeg.
- **Límites:**
  - En animación, el "movimiento de cámara" medido es el del encuadre virtual.
  - Las entradas de elementos (pop/deslizamiento) se describieron a ojo y no se midieron.
  - La estructura de guion se anotó a mano sobre las marcas de tiempo de Whisper.
  - Son 6 videos: los rangos describen esta muestra, no todo el nicho.
- **Reproducir:** los scripts están en `scripts/analisis/` (ver su README).
