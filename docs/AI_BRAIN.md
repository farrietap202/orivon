# Cerebro IA (Fase 2)

Todas las tareas de texto de los agentes pasan por `core/orivon-core/src/brain.rs`, un router
con respaldo automático. Se configura en la app, en la página **Cerebro IA**.

| Tarea | Orden por defecto |
|---|---|
| Guiones (`script`) | Claude (suscripción) → Gemini API → Antigravity → Claude API → local |
| Crítico (`critic`) | Claude (suscripción) → Gemini API → Antigravity → Claude API → local |
| Estrategia (`strategy`) | Claude (suscripción) → Gemini API → Antigravity → local |
| Investigación (`research`) | Gemini API (con Google Search) → Antigravity → Claude → local |
| Ligeras (`light`) | local → Gemini API → Antigravity |

Solo se usan los proveedores activados. Cada uno tiene un límite diario, y cada llamada queda
registrada en `brain_calls`.

## Proveedores

- **Claude (tu suscripción)**: ejecuta Claude Code en modo headless (`claude -p --output-format json`)
  con la sesión Pro/Max del dueño, para uso personal. Corre sin herramientas ni MCP, sin guardar
  historial y en `<datos>/brain_sandbox`. Para instalarlo: `winget install Anthropic.ClaudeCode`
  y luego `claude` una vez para iniciar sesión.
- **Gemini API**: con una clave de Google AI Studio. En investigación usa Google Search grounding
  y añade las fuentes al resultado.
- **Antigravity CLI (experimental, apagado por defecto)**: desde el 18-06-2026 Gemini CLI ya no
  acepta el inicio de sesión de Google AI Pro, y `agy` lo sustituye. Tiene errores conocidos
  cuando no se ejecuta en una terminal, y Google no ha aclarado si permite el uso automático.
- **Claude API**: paga por token con `anthropic_api_key` y respeta el gobernador de presupuesto.
- **Local (Ollama)**: siempre disponible como respaldo.

## Producción de un episodio

`production::run_full_production`:
1. El director de estrategia propone el ángulo y el gancho, y eso pasa al guionista.
2. El guionista escribe de 4 a 6 escenas en JSON (narración, prompt visual en inglés,
   movimiento de cámara).
3. El crítico puntúa gancho, claridad, retención y riesgo factual. Si la nota es menor de 75 o
   el riesgo es alto, se hace una reescritura.
4. Kling (si está activado) genera clips reales para las primeras escenas, dentro del
   presupuesto mensual.
5. Render a 1080p y 30 fps, un segmento por escena: clip de Kling sobre fondo desenfocado, o
   imagen con movimiento de cámara (zoompan). Luego se concatenan los segmentos y se agregan
   narración y subtítulos. Si algo falla, se vuelve al render estático anterior.
6. El control de calidad usa las notas del crítico. Un riesgo factual alto bloquea la
   aprobación. `fact_check_status` ya no se marca como verificado sin una revisión.

## Kling

`core/orivon-core/src/kling.rs`. Usa la API oficial `https://api-singapore.klingai.com`:
`POST /text-to-video/{modelo}` y `GET /tasks?task_ids=`. Se autentica con una API key
(`kling_api_key`) o con AccessKey/SecretKey mediante un JWT HS256. La API se factura aparte de
la suscripción web. Los clips se descargan enseguida porque las URL caducan a los 30 días.
Cada trabajo se registra en `kling_jobs`, y el gasto mensual estimado se limita con
`monthly_budget_usd`.

## Seguridad de la API local

El token fijo `orivon-local-dev-token` se reemplazó por un token aleatorio por instalación,
guardado en `<datos>/desktop_token.txt`. La app de escritorio lo recibe con el comando Tauri
`get_local_token`. CORS solo acepta los orígenes de Tauri y de Vite en desarrollo. Los
teléfonos siguen usando tokens de emparejamiento.

## Prueba de render real

```powershell
$env:ORIVON_TEST_FFMPEG = "$env:LOCALAPPDATA\Orivon\data\bin\ffmpeg.exe"
cargo test -p orivon-core --test motion_render_probe -- --nocapture
```

# Aprendizaje continuo (Fase 3)

`core/orivon-core/src/knowledge.rs`, página **Aprendizaje** de la app.

1. **Memoria de episodios** (`script_examples`): después de cada revisión de calidad se guarda el
   guion, el proveedor que lo escribió, la nota y los problemas que señaló el crítico, el
   veredicto de calidad, tu 👍/👎 y, cuando haya métricas en `metrics_windows`, un puntaje de
   rendimiento (60 % retención y 40 % vistas frente a la mediana del canal). La "fuerza" de cada
   episodio combina todo, y tu calificación pesa más que la del crítico.
2. **Playbook**: cada `distill_every` episodios (5 por defecto) el supervisor de aprendizaje,
   usando el cerebro, reescribe hasta `max_rules` reglas concretas a partir de los mejores y
   peores episodios y de los problemas que más repite el crítico. Las reglas anteriores se
   retiran sin borrarse, y las reglas que escribe el dueño nunca se retiran.
3. **Inyección**: el director de estrategia, el guionista y el crítico reciben el playbook.
   El guionista además recibe los 2 episodios propios más parecidos y fuertes. Esto aplica a
   cualquier proveedor que responda: Claude, Gemini o local.
4. **Modelo de la casa** (`orivon-writer`): se crea en Ollama a partir del modelo base, con el
   playbook como prompt de sistema y los mejores guiones como ejemplos (`/api/create`).
   El proveedor local pasa a usarlo y, si deja de existir, vuelve al modelo base.

No se entrenan pesos con salidas de Claude ni de Gemini: todo es aprendizaje en contexto
(prompt y ejemplos), y `learning::record_learning` sigue bloqueando `real_model_training`
cuando el origen es un modelo de terceros.

Prueba con Ollama real: `$env:ORIVON_TEST_OLLAMA=1; cargo test -p orivon-core --test knowledge_suite -- --nocapture`

# Radar de tendencias (Fase 4)

`core/orivon-core/src/trends.rs`, página **Tendencias** de la app.

- **Señales** (`trend_signals`, se guardan 14 días): Google Trends RSS diario por país (sin clave),
  páginas más vistas de Wikipedia (sin clave), YouTube "más populares" en Ciencia y Tecnología
  (clave gratuita opcional `youtube_api_key`) y Gemini con Google Search. Las señales de Gemini
  solo se aceptan si de verdad respondió Gemini con búsqueda; un modelo sin búsqueda las inventaría.
- **Línea editorial** (`trends_config_json.charter`): promesa del canal, audiencia, pilares, tono
  y temas prohibidos. Se inyecta en todos los agentes (`knowledge::context_for`) aunque el
  playbook esté apagado, porque define el canal.
- **Propuestas** (`topic_proposals`): el cerebro convierte las señales en episodios. Orivon
  calcula el puntaje: 45 % encaje + 30 % oportunidad + 25 % novedad frente a episodios
  anteriores, menos una penalización por pilar repetido (más de 2 de los últimos 10) y por
  riesgo (alto −40, medio −10). Si la propuesta no cita una señal que Orivon realmente vio, su
  oportunidad se limita a 30. Las propuestas vencen a los 7 días.
- **Ciclo autónomo**: refresca las señales cada `refresh_hours` y usa primero las propuestas que
  aprobaste. Si no hay ninguna, toma la mejor con puntaje ≥ `auto_approve_min_score` (0 = solo
  manual) y riesgo no alto. Si tampoco hay, recurre a los temas atemporales. El ángulo, el gancho
  y el motivo de la tendencia se pasan al director de estrategia y al guionista.

Prueba con red real: `$env:ORIVON_TEST_NET=1; cargo test -p orivon-core --test trends_suite -- --nocapture`

# Calidad de video (Fase 5)

`core/orivon-core/src/media.rs` y `audio.rs`, página **Calidad de video** de la app.

- **Voz neural Piper** (rhasspy/piper, MIT): se descarga cuando la pides en `<datos>/bin/piper`,
  con SHA-256 fijado para el binario de cada plataforma y para cada voz (`<datos>/voices`).
  Voces: es_MX-claude-high (por defecto), es_MX-ald, es_ES-davefx y en_US-lessac.
- **Narración escena por escena** (`audio::synthesize_scene_voices`): cada escena dura
  exactamente lo que dura su frase, más una pausa corta. Si Piper falla, usa la voz del sistema;
  si eso también falla, vuelve a la narración en una sola pasada.
- **Clips reales de Pexels** (clave gratuita `pexels_api_key`): se usan en las escenas sin clip de
  Kling. La búsqueda sale del `visual_prompt` en inglés, prefiere video vertical cercano a 1080p
  y no repite el mismo video dentro de un episodio. El crédito queda en las notas del proyecto.
- **Subtítulos estilo Shorts** (ASS): bloques de 2 a 3 palabras en mayúsculas con efecto pop,
  sincronizados con la parte hablada de cada escena; los números y las preguntas van resaltados.
  `captions.srt` se conserva para subirlo a las plataformas.
- **Música**: una pista de `<datos>/music` (elegida según el título) se mezcla bajo la voz con
  sidechain ducking y fundido al final. Sin pistas se usa el fondo ambiental sintético.
- **Miniatura**: un cuadro del episodio, antes de los subtítulos, con el título en letra grande.
- El ensamblado final degrada de a una función si algo falla: GPU → CPU, música → sin música,
  subtítulos → sin subtítulos. Si todo falla, recurre al render estático anterior.

## Fase 6: publicación real en redes

Módulo `core/orivon-core/src/publisher.rs`, página **Publicación** en la app.

- **Cola:** cada episodio aprobado crea una publicación por red activada, en el siguiente horario libre de esa red (`hours`, `max_per_day`, zona horaria configurable). Por defecto cada publicación espera la aprobación del dueño (`approval_mode = owner`); en `auto` sale sola.
- **Publicador:** revisa la cola cada minuto, sube lo que toca, reintenta con espera creciente (15, 30, 60 min…) hasta `max_attempts`, y respeta la parada de emergencia. Si la cuenta no está conectada, espera sin gastar intentos.
- **YouTube:** subida reanudable (`videos.insert`), Shorts 9:16 por defecto, `containsSyntheticMedia` cuando `ai_label`. Sin la auditoría de la API de Google, los videos quedan privados.
- **TikTok:** Content Posting API. Modo «Borradores» (bandeja del creador, funciona sin auditoría) o «Directo» (`is_aigc`, privacidad según `creator_info`). PKCE de escritorio con SHA-256 en hex.
- **Instagram / Facebook:** Facebook Login para empresas; subida reanudable de Reels (`rupload.facebook.com`) desde el archivo local, sin URL pública. Un token de Meta (OAuth o pegado desde el Explorador de la API Graph) conecta ambos; con ID y secreto de la app se convierte en token de 60 días y se renueva solo.
- **Textos:** el cerebro (tarea ligera) escribe título, descripción, caption y hashtags con el playbook; si falla, se usa una plantilla. El dueño puede editar antes de publicar.
- **Métricas:** cada 6 h por publicación se leen vistas, likes, comentarios, compartidos y retención (YouTube Analytics, TikTok video.query, Instagram insights) y alimentan `metrics_windows` → aprendizaje (Fase 3).
- **Pruebas:** `publisher::mock_api_tests` ejecuta las subidas reales contra un servidor falso que valida encabezados, rangos y marcas; `tests/publish_suite.rs` cubre la cola, la migración y las URLs de OAuth.

## Imágenes de las escenas (gratis)

Módulo `core/orivon-core/src/visuals.rs`, panel «Imágenes de las escenas» en *Calidad de video*.

- **Orden por escena:** clip de Kling → clip de Pexels → imagen real (IA local o foto libre) → fotograma procedural.
- **Director de arte:** una llamada ligera al cerebro convierte el guion en búsquedas en inglés, prompts de imagen y el tema principal del video.
- **IA local:** Z-Image-Turbo (Apache-2.0) con stable-diffusion.cpp en la GPU del dueño. Instalación con un botón (~7,7 GB en Windows+NVIDIA; Vulkan sin NVIDIA; Metal en Mac Apple Silicon; sin versión para Mac Intel). Todos los archivos verificados con SHA-256. Antes de generar se libera la VRAM de Ollama.
- **Fotos libres:** Wikimedia Commons (solo dominio público, CC0 y CC BY; se rechazan SA, NC, ND y GFDL), NASA (temas espaciales) y Pexels (si hay clave). Filtro de relevancia: el título de la foto debe mencionar el tema. Búsquedas de respaldo más amplias.
- **Encuadre:** recorte exacto cuando la proporción coincide; si no, fondo difuminado. En vertical, las fotos horizontales ocupan ~62 % de la altura. Color de marca y viñeta opcionales.
- **Créditos:** se guardan con el episodio y se agregan al texto de cada publicación («Imágenes: …»).

## Ubicación de los datos

Módulo `core/orivon-core/src/storage.rs`; tarjeta «Ubicación de los datos» en el *Centro de Hardware*.

- Todo lo que guarda Orivon (base de datos, renders, imágenes, voces, modelos de IA, actualizaciones descargadas, borradores de publicación) vive en una sola carpeta de datos.
- Un archivo puntero pequeño (`%LOCALAPPDATA%\Orivon\location.json` en Windows, `~/.orivon/location.json` en Mac) indica cuál es. `ORIVON_DATA_DIR` sigue teniendo prioridad para desarrollo y pruebas.
- Cambiarla desde la app solo deja el cambio pendiente. Al reiniciar, antes de abrir la base de datos, se copia todo, se verifica cada archivo con SHA-256 y la base con `PRAGMA integrity_check`; solo entonces se cambia el puntero y se borra la carpeta anterior. Si algo falla, se sigue usando la carpeta actual y el motivo queda visible en la app.

## Estilo «Animación 2D tipo reels» (motion2d)

Módulo `core/orivon-core/src/motion2d.rs`; selector y guía de estilo en *Calidad de video*.

- Inspirado en los reels de referencia del dueño (explicadores de IA/tecnología y humor cotidiano): fondo oscuro con bokeh, tarjetas con brillo, texto grande arriba con la palabra clave resaltada, un elemento nuevo cada 1–3 s.
- Layouts: `title`, `list` (Top N con checks), `compare` (malo/bueno), `counter` y `stat` (cifra que sube + barra), `flow` (A → B), `stamp` (✓/✗ sobre un mito o error), `character` (Vorti hablando).
- **Vorti**: presentador propio del canal (cabeza redonda, antena con una espiral, sudadera magenta→violeta); parpadea, habla y cambia de ánimo.
- El **director de arte** (tarea ligera del cerebro: Claude/Gemini en modo híbrido, si no la IA local) elige un layout por frase siguiendo la **guía de estilo** editable; el playbook aprendido también se le inyecta. Si no responde, se usan tarjetas automáticas.
- Render local con tiny-skia (Poppins, OFL) a 15 fps, codificado por FFmpeg; las escenas se renderizan en paralelo. Subtítulos arriba con Poppins ExtraBold.

## Nicho único elegido por la IA

*Tendencias → Elegir nicho viral con IA*: el director de estrategia analiza las señales reales de 72 h y la guía de estilo, propone 3 nichos de canal con pilares y títulos de ejemplo y recomienda uno. Al aplicarlo, la línea editorial (promesa, audiencia, pilares, tono) queda alineada y todos los agentes la siguen.

## La empresa que trabaja sola (0.5.0)

| Módulo | Qué hace |
|---|---|
| `calendar.rs` | Planea 7 días (3 verticales y 3 de YouTube por día), hace cada video, reemplaza el que el dueño quita, analiza la semana y planea la siguiente. |
| `radar.rs` | Mira los videos públicos de canales de referencia, detecta los que rindieron muy por encima de lo normal del canal y guarda la *fórmula*, nunca el contenido. |
| `comedy.rs` + `play.rs` | Escribe varias versiones de un sketch, las compara por parejas contra guiones de la casa y actúa la ganadora con personajes dibujados y voces. |
| `novela.rs` | Biblia de la novela, 15 capítulos con inicio y final, personajes fijos y gancho al cierre. Solo YouTube 16:9. |
| `longform.rs` | Videos horizontales de unos 8 minutos por capítulos, con verificación de datos. |
| `canvas.rs` | El formato en curso (9:16 o 16:9). Dibujo, subtítulos, miniatura y auditores lo consultan. |
| `voiceclone.rs` | Mujer, niño y niña a partir de la grabación del dueño. |
| `brand.rs` | Nombre y usuario del canal, en un solo lugar. |

- **Duración:** los verticales duran de 61 a 90 s (TikTok paga desde el minuto; Facebook acepta hasta 90 s) y el auditor de la skill lo revisa.
- **Imágenes partidas:** `visuals::is_split` detecta las ilustraciones que salen en viñetas y las dibuja otra vez con otra semilla.
- **Celular:** `apps/desktop/src/phone` es la misma interfaz de la PC empaquetada para el WebView de Android; `StudioView.kt` hace de puente con el token del celular.
