# biblia-reels: cómo usarla en cualquier IA

La skill es una carpeta de texto: Markdown, JSON y Python de la librería estándar. No depende de ningún proveedor. Elige la forma de cargarla según la IA que uses.

| Dónde | Cómo |
| --- | --- |
| **Claude Code** | Copia la carpeta a `~/.claude/skills/biblia-reels/` (o a `.claude/skills/` del proyecto). Se activa sola cuando pides un reel. |
| **Claude.ai / app de Claude** | Sube el archivo `biblia-reels.skill` en Ajustes → Capacidades → Skills. |
| **Agentes que leen SKILL.md** (Codex, Cursor, Gemini CLI, OpenCode, Goose, etc.) | Copia la carpeta en su directorio de skills o en el repo y apunta el agente a `SKILL.md`. Si no tiene soporte nativo, añade a sus instrucciones: "Para reels sigue `biblia-reels/SKILL.md`". |
| **ChatGPT, Gemini, Copilot u otro chat** | Pega `PROMPT_SISTEMA.md` como instrucciones personalizadas o del proyecto. Si admite archivos, adjunta también `references/plantillas.md`. |
| **Ollama** | `ollama create biblia-reels -f Modelfile` y después `ollama run biblia-reels "reel sobre 3 atajos de Excel"`. Para otro modelo, cambia la línea `FROM`. |
| **LM Studio, Open WebUI, Jan, llama.cpp** | Pega `PROMPT_SISTEMA.md` como system prompt. Usa un contexto de al menos 4096 tokens (el prompt ocupa ~1.500). |
| **Cualquier API** | Envía `PROMPT_SISTEMA.md` como mensaje `system`. |

## IA local con corrección automática

Los modelos pequeños (7–14B) siguen bien la estructura, pero cuentan mal las palabras. El script `generar_local.py` mide cada guion con el validador y le devuelve al modelo lo que hay que cambiar:

```
python scripts/generar_local.py "4 errores al usar ChatGPT para estudiar" --salida guion.txt
python scripts/generar_local.py "tema" --modelo llama3.1:8b
python scripts/generar_local.py "tema" --api openai --url http://127.0.0.1:1234/v1 --modelo <id>
```

La tercera línea es para LM Studio, llama.cpp server o vLLM.

## Validar un guion de cualquier IA

```
python scripts/validar_guion.py guion.txt
python scripts/validar_guion.py guion.txt --json
```

El validador acepta guiones con bloques `[0:00–0:04] GANCHO` y líneas `VOZ:`, y también texto plano. Termina con código 1 si alguna métrica queda fuera de rango.

## Contenido

- `SKILL.md`: reglas completas y modos (Guion, Storyboard, Auditoría, Dirección de arte).
- `PROMPT_SISTEMA.md` y `Modelfile`: versión condensada para IA local o sin skills.
- `references/biblia.md`: los datos medidos de los 6 videos.
- `references/plantillas.md`: plantillas de los 4 formatos y un ejemplo completo.
- `assets/objetivos.json`: objetivos y rangos en formato legible por máquina.
- `scripts/validar_guion.py` y `scripts/generar_local.py`: solo librería estándar.
- `scripts/analisis/`: scripts de medición de video (OpenCV + Whisper) para auditar un video ya editado.
