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
