import React, { useEffect, useState } from 'react';
import { apiGet, apiPost } from '../lib/api';

type CliStatus = { installed: boolean; path?: string | null; version?: string | null };
type BrainConfig = {
  local_model: string;
  claude_cli_enabled: boolean;
  claude_cli_path: string;
  claude_cli_model: string;
  claude_cli_daily_cap: number;
  gemini_api_enabled: boolean;
  gemini_api_model: string;
  gemini_api_daily_cap: number;
  gemini_search_grounding: boolean;
  antigravity_cli_enabled: boolean;
  antigravity_cli_path: string;
  antigravity_cli_model: string;
  antigravity_cli_daily_cap: number;
  claude_api_enabled: boolean;
  claude_api_model: string;
  routes: Record<string, string[]>;
  timeout_secs: number;
};
type Usage = { provider: string; calls_today: number; failures_today: number; calls_7d: number; avg_latency_ms: number; notional_cost_7d_usd: number };
type CallRecord = { created_at: string; agent_id: string; task: string; provider: string; model: string; ok: boolean; latency_ms: number; error: string };
type BrainState = {
  config: BrainConfig;
  status: { claude_cli: CliStatus; antigravity_cli: CliStatus; gemini_api_key_set: boolean; claude_api_key_set: boolean; ollama_running: boolean };
  usage: Usage[];
  recent: CallRecord[];
  effective_routes: Record<string, string[]>;
};
type KlingConfig = {
  enabled: boolean;
  model: string;
  resolution: string;
  duration_sec: number;
  aspect_ratio: string;
  clips_per_video: number;
  monthly_budget_usd: number;
  est_usd_per_second: number;
};
type KlingJob = { id: string; created_at: string; status: string; model: string; duration_sec: number; est_cost_usd: number; prompt: string; error: string };
type KlingState = { config: KlingConfig; credentials_set: boolean; spent_this_month_usd: number; jobs: KlingJob[] };

const PROVIDER_LABEL: Record<string, string> = {
  claude_cli: 'Claude (tu suscripción)',
  gemini_api: 'Gemini API',
  antigravity_cli: 'Antigravity CLI (experimental)',
  claude_api: 'Claude API (pago por uso)',
  local: 'IA local (Ollama)',
};
const TASK_LABEL: Record<string, [string, string]> = {
  script: ['Guiones', 'Scripts'],
  critic: ['Crítico de calidad', 'Quality critic'],
  strategy: ['Estrategia y ganchos', 'Strategy & hooks'],
  research: ['Investigación / tendencias', 'Research / trends'],
  light: ['Títulos, tags, resúmenes', 'Titles, tags, summaries'],
};

function Dot({ ok }: { ok: boolean }) {
  return (
    <span
      style={{ display: 'inline-block', width: 9, height: 9, borderRadius: 9, marginRight: 6, background: ok ? '#22c55e' : '#64748b' }}
    />
  );
}

function Row({ children }: { children: React.ReactNode }) {
  return <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap', marginTop: 8 }}>{children}</div>;
}

export function BrainCenter({ lang, notify }: { lang: 'es' | 'en'; notify: (msg: string, kind?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [brain, setBrain] = useState<BrainState | null>(null);
  const [kling, setKling] = useState<KlingState | null>(null);
  const [cfg, setCfg] = useState<BrainConfig | null>(null);
  const [kcfg, setKcfg] = useState<KlingConfig | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [testOut, setTestOut] = useState<Record<string, string>>({});
  const [geminiKey, setGeminiKey] = useState('');
  const [klingKey, setKlingKey] = useState('');
  const [klingAk, setKlingAk] = useState('');
  const [klingSk, setKlingSk] = useState('');

  async function load() {
    try {
      const [b, k] = await Promise.all([apiGet<BrainState>('/api/v1/brain'), apiGet<KlingState>('/api/v1/kling')]);
      setBrain(b);
      setKling(k);
      setCfg(b.config);
      setKcfg(k.config);
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    }
  }
  useEffect(() => {
    load();
  }, []);

  async function run(id: string, fn: () => Promise<void>, ok?: string) {
    setBusy(id);
    try {
      await fn();
      if (ok) notify(ok, 'ok');
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(null);
    }
  }

  async function saveBrain(next: BrainConfig) {
    setCfg(next);
    await run('save', async () => {
      const saved = await apiPost<BrainConfig>('/api/v1/brain', next);
      setCfg(saved);
      await load();
    }, tr('Cerebro actualizado', 'Brain updated'));
  }
  async function saveKling(next: KlingConfig) {
    setKcfg(next);
    await run('kling_save', async () => {
      const saved = await apiPost<KlingConfig>('/api/v1/kling', next);
      setKcfg(saved);
      await load();
    }, tr('Kling actualizado', 'Kling updated'));
  }
  async function testProvider(provider: string) {
    await run('test_' + provider, async () => {
      const r = await apiPost<{ ok: boolean; model: string; content: string; latency_ms: number; skipped: string[] }>('/api/v1/brain/test', { provider });
      setTestOut((o) => ({
        ...o,
        [provider]: r.ok ? `✅ ${r.model} · ${r.latency_ms} ms — ${r.content.slice(0, 220)}` : `❌ ${r.skipped.join(' | ').slice(0, 300)}`,
      }));
      await load();
    });
  }
  async function saveSecret(key_name: string, value: string, clear: () => void) {
    await run('vault_' + key_name, async () => {
      await apiPost('/api/v1/vault/secret', { key_name, value: value.trim() });
      clear();
      await load();
    }, tr('Guardado en la bóveda cifrada', 'Saved to encrypted vault'));
  }

  if (!brain || !cfg || !kling || !kcfg) {
    return <div className="card">{tr('Cargando cerebro IA...', 'Loading AI brain...')}</div>;
  }
  const st = brain.status;
  const usageOf = (p: string) => brain.usage.find((u) => u.provider === p);
  const usageLine = (p: string, cap?: number) => {
    const u = usageOf(p);
    if (!u) return tr('Sin uso todavía', 'No usage yet');
    return `${tr('Hoy', 'Today')}: ${u.calls_today}${cap ? ` / ${cap}` : ''} · ${tr('fallos', 'failures')} ${u.failures_today} · 7d: ${u.calls_7d} · ~${u.avg_latency_ms} ms`;
  };
  const toggle = (k: keyof BrainConfig) => saveBrain({ ...cfg, [k]: !cfg[k] } as BrainConfig);

  return (
    <div className="grid" style={{ gap: 14 }}>
      <div className="card">
        <h2 style={{ marginTop: 0 }}>{tr('Cerebro IA', 'AI Brain')}</h2>
        <div style={{ fontSize: 13, color: 'var(--muted)' }}>
          {tr(
            'Cada tarea de los agentes pasa por un router: usa el mejor proveedor disponible y, si falla o llega a su límite diario, pasa al siguiente. La IA local siempre queda como respaldo y aprende de los resultados aprobados.',
            'Every agent task goes through a router: it uses the best available provider and falls back to the next one on failure or daily cap. Local AI is always the safety net and learns from approved results.'
          )}
        </div>
        <div style={{ marginTop: 10, display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(230px, 1fr))', gap: 8 }}>
          {Object.entries(brain.effective_routes).map(([task, route]) => (
            <div key={task} style={{ fontSize: 12, padding: 8, borderRadius: 8, background: 'var(--panel-2, rgba(127,127,127,0.08))' }}>
              <strong>{(TASK_LABEL[task] || [task, task])[lang === 'es' ? 0 : 1]}</strong>
              <div style={{ color: 'var(--muted)', marginTop: 4 }}>{route.map((p) => PROVIDER_LABEL[p] || p).join(' → ') || tr('ninguno activo', 'none active')}</div>
            </div>
          ))}
        </div>
      </div>

      {/* Claude via the owner's subscription */}
      <div className="card">
        <h3 style={{ marginTop: 0 }}>
          <Dot ok={st.claude_cli.installed && cfg.claude_cli_enabled} />
          {PROVIDER_LABEL.claude_cli}
        </h3>
        <div style={{ fontSize: 12, color: 'var(--muted)' }}>
          {tr(
            'Usa Claude Code en modo sin interfaz con tu plan Pro/Max: sin API key ni cobro por llamada; consume los límites de tu suscripción. Se ejecuta sin herramientas (solo texto) en una carpeta aislada.',
            'Runs Claude Code headless with your Pro/Max plan: no API key, no per-call billing; it uses your subscription limits. Runs with no tools (text only) in an isolated folder.'
          )}
        </div>
        {st.claude_cli.installed && !cfg.claude_cli_enabled && (
          <div style={{ marginTop: 10, padding: 10, borderRadius: 8, background: 'rgba(56,189,248,0.10)', border: '1px solid rgba(56,189,248,0.4)', display: 'flex', gap: 10, alignItems: 'center', flexWrap: 'wrap' }}>
            <span style={{ fontSize: 13, flex: 1, minWidth: 220 }}>
              {tr(
                '«Probar» solo comprueba la conexión. Para que Claude trabaje con el equipo (guion, crítico, estrategia y auditor de sonido) y la IA local aprenda de él, actívalo:',
                '"Test" only checks the connection. To let Claude work with the team and the local AI learn from it, enable it:'
              )}
            </span>
            <button className="btn btn-primary" disabled={busy !== null} onClick={() => toggle('claude_cli_enabled')}>
              ✓ {tr('Usar Claude junto a la IA local', 'Use Claude with the local AI')}
            </button>
          </div>
        )}
        {st.claude_cli.installed && cfg.claude_cli_enabled && (
          <div style={{ marginTop: 8, fontSize: 12, color: '#22c55e' }}>
            ✓ {tr('Claude trabaja en el equipo: escribe guiones, critica y define estrategia; la IA local hace lo ligero y aprende de sus resultados (playbook y ejemplos). Si Claude llega a su límite, la IA local sigue sola.', 'Claude works in the team; the local AI does the light work, learns from its results, and takes over if Claude hits its limit.')}
          </div>
        )}
        <Row>
          {st.claude_cli.installed ? (
            <span style={{ fontSize: 12 }}>
              ✅ {tr('Instalado', 'Installed')} {st.claude_cli.version ? `(${st.claude_cli.version})` : ''}
            </span>
          ) : (
            <span style={{ fontSize: 12 }}>
              ⚠️ {tr('No instalado. En PowerShell:', 'Not installed. In PowerShell:')} <code>winget install Anthropic.ClaudeCode</code>{' '}
              {tr('y luego ejecuta', 'then run')} <code>claude</code> {tr('una vez para iniciar sesión.', 'once to sign in.')}
            </span>
          )}
        </Row>
        <Row>
          <label>
            <input type="checkbox" checked={cfg.claude_cli_enabled} disabled={busy !== null} onChange={() => toggle('claude_cli_enabled')} /> {tr('Activado', 'Enabled')}
          </label>
          <select value={cfg.claude_cli_model} disabled={busy !== null} onChange={(e) => saveBrain({ ...cfg, claude_cli_model: e.target.value })}>
            <option value="sonnet">Sonnet ({tr('recomendado', 'recommended')})</option>
            <option value="opus">Opus ({tr('más potente, gasta más límite', 'strongest, uses more quota')})</option>
            <option value="haiku">Haiku ({tr('rápido', 'fast')})</option>
          </select>
          <span style={{ fontSize: 12 }}>{tr('Límite diario', 'Daily cap')}</span>
          <input
            type="number"
            style={{ width: 70 }}
            value={cfg.claude_cli_daily_cap}
            onChange={(e) => setCfg({ ...cfg, claude_cli_daily_cap: Number(e.target.value) })}
            onBlur={() => saveBrain(cfg)}
          />
          <button
            className="btn"
            disabled={busy !== null || !st.claude_cli.installed}
            onClick={async () => {
              try {
                const r = await apiPost<{ message: string }>('/api/v1/brain/claude-login', {});
                setTestOut((o) => ({ ...o, claude_cli: r.message }));
              } catch (e: any) {
                setTestOut((o) => ({ ...o, claude_cli: e.message || String(e) }));
              }
            }}
          >
            {tr('Iniciar sesión en Claude', 'Sign in to Claude')}
          </button>
          <button className="btn" disabled={busy !== null || !st.claude_cli.installed} onClick={() => testProvider('claude_cli')}>
            {busy === 'test_claude_cli' && <span className="btn-spin" />}
            {tr('Probar', 'Test')}
          </button>
        </Row>
        <div style={{ fontSize: 12, color: 'var(--muted)', marginTop: 6 }}>{usageLine('claude_cli', cfg.claude_cli_daily_cap)}</div>
        {testOut.claude_cli && <div style={{ fontSize: 12, marginTop: 6 }}>{testOut.claude_cli}</div>}
      </div>

      {/* Gemini API */}
      <div className="card">
        <h3 style={{ marginTop: 0 }}>
          <Dot ok={st.gemini_api_key_set && cfg.gemini_api_enabled} />
          {PROVIDER_LABEL.gemini_api}
        </h3>
        <div style={{ fontSize: 12, color: 'var(--muted)' }}>
          {tr(
            'Clave gratuita de Google AI Studio (aistudio.google.com/apikey). Con búsqueda de Google activada, investiga tendencias y datos con fuentes reales.',
            'Free Google AI Studio key (aistudio.google.com/apikey). With Google Search grounding it researches trends and facts with real sources.'
          )}
        </div>
        <Row>
          <span style={{ fontSize: 12 }}>{st.gemini_api_key_set ? '✅ ' + tr('Clave guardada', 'Key stored') : '⚠️ ' + tr('Sin clave', 'No key')}</span>
          <input type="password" placeholder="AIza..." value={geminiKey} onChange={(e) => setGeminiKey(e.target.value)} />
          <button className="btn btn-primary" disabled={busy !== null || !geminiKey.trim()} onClick={() => saveSecret('gemini_api_key', geminiKey, () => setGeminiKey(''))}>
            {tr('Guardar clave', 'Save key')}
          </button>
        </Row>
        <Row>
          <label>
            <input type="checkbox" checked={cfg.gemini_api_enabled} disabled={busy !== null} onChange={() => toggle('gemini_api_enabled')} /> {tr('Activado', 'Enabled')}
          </label>
          <label>
            <input type="checkbox" checked={cfg.gemini_search_grounding} disabled={busy !== null} onChange={() => toggle('gemini_search_grounding')} />{' '}
            {tr('Búsqueda de Google en investigación', 'Google Search for research')}
          </label>
          <input
            style={{ width: 170 }}
            value={cfg.gemini_api_model}
            onChange={(e) => setCfg({ ...cfg, gemini_api_model: e.target.value })}
            onBlur={() => saveBrain(cfg)}
          />
          <span style={{ fontSize: 12 }}>{tr('Límite diario', 'Daily cap')}</span>
          <input
            type="number"
            style={{ width: 70 }}
            value={cfg.gemini_api_daily_cap}
            onChange={(e) => setCfg({ ...cfg, gemini_api_daily_cap: Number(e.target.value) })}
            onBlur={() => saveBrain(cfg)}
          />
          <button className="btn" disabled={busy !== null || !st.gemini_api_key_set} onClick={() => testProvider('gemini_api')}>
            {busy === 'test_gemini_api' && <span className="btn-spin" />}
            {tr('Probar', 'Test')}
          </button>
        </Row>
        <div style={{ fontSize: 12, color: 'var(--muted)', marginTop: 6 }}>{usageLine('gemini_api', cfg.gemini_api_daily_cap)}</div>
        {testOut.gemini_api && <div style={{ fontSize: 12, marginTop: 6 }}>{testOut.gemini_api}</div>}
      </div>

      {/* Local */}
      <div className="card">
        <h3 style={{ marginTop: 0 }}>
          <Dot ok={st.ollama_running} />
          {PROVIDER_LABEL.local}
        </h3>
        <Row>
          <span style={{ fontSize: 12 }}>{st.ollama_running ? '✅ Ollama ' + tr('activo', 'running') : '⚠️ Ollama ' + tr('no responde', 'not responding')}</span>
          <span style={{ fontSize: 12 }}>{tr('Modelo', 'Model')}</span>
          <input style={{ width: 160 }} value={cfg.local_model} onChange={(e) => setCfg({ ...cfg, local_model: e.target.value })} onBlur={() => saveBrain(cfg)} />
          <button className="btn" disabled={busy !== null || !st.ollama_running} onClick={() => testProvider('local')}>
            {busy === 'test_local' && <span className="btn-spin" />}
            {tr('Probar', 'Test')}
          </button>
        </Row>
        <div style={{ fontSize: 12, color: 'var(--muted)', marginTop: 6 }}>{usageLine('local')}</div>
        {testOut.local && <div style={{ fontSize: 12, marginTop: 6 }}>{testOut.local}</div>}
      </div>

      {/* Advanced providers */}
      <details className="card">
        <summary style={{ cursor: 'pointer', fontWeight: 600 }}>{tr('Proveedores avanzados', 'Advanced providers')}</summary>
        <div style={{ marginTop: 10 }}>
          <strong>
            <Dot ok={st.antigravity_cli.installed && cfg.antigravity_cli_enabled} />
            {PROVIDER_LABEL.antigravity_cli}
          </strong>
          <div style={{ fontSize: 12, color: 'var(--muted)' }}>
            {tr(
              'Usa tu plan de Google AI a través del CLI de Antigravity (agy). Google no ha aclarado si permite el uso automático en planes personales y el CLI falla a veces fuera de una terminal; úsalo con cuidado.',
              'Uses your Google AI plan via the Antigravity CLI (agy). Google has not clarified whether unattended use is allowed on consumer plans and the CLI sometimes fails outside a terminal; use with care.'
            )}
          </div>
          <Row>
            <span style={{ fontSize: 12 }}>{st.antigravity_cli.installed ? '✅ ' + tr('Encontrado', 'Found') : '⚠️ ' + tr('No encontrado', 'Not found')}</span>
            <label>
              <input type="checkbox" checked={cfg.antigravity_cli_enabled} disabled={busy !== null} onChange={() => toggle('antigravity_cli_enabled')} /> {tr('Activado', 'Enabled')}
            </label>
            <button className="btn" disabled={busy !== null || !st.antigravity_cli.installed} onClick={() => testProvider('antigravity_cli')}>
              {tr('Probar', 'Test')}
            </button>
          </Row>
          {testOut.antigravity_cli && <div style={{ fontSize: 12, marginTop: 6 }}>{testOut.antigravity_cli}</div>}

          <div style={{ marginTop: 14 }}>
            <strong>
              <Dot ok={st.claude_api_key_set && cfg.claude_api_enabled} />
              {PROVIDER_LABEL.claude_api}
            </strong>
            <div style={{ fontSize: 12, color: 'var(--muted)' }}>
              {tr('Cobra por token con la clave guardada en "Centro Claude". Respeta el presupuesto del gobernador.', 'Billed per token with the key stored in "Claude Center". Respects the governor budget.')}
            </div>
            <Row>
              <label>
                <input type="checkbox" checked={cfg.claude_api_enabled} disabled={busy !== null} onChange={() => toggle('claude_api_enabled')} /> {tr('Activado', 'Enabled')}
              </label>
              <input style={{ width: 170 }} value={cfg.claude_api_model} onChange={(e) => setCfg({ ...cfg, claude_api_model: e.target.value })} onBlur={() => saveBrain(cfg)} />
              <button className="btn" disabled={busy !== null || !st.claude_api_key_set} onClick={() => testProvider('claude_api')}>
                {tr('Probar', 'Test')}
              </button>
            </Row>
            {testOut.claude_api && <div style={{ fontSize: 12, marginTop: 6 }}>{testOut.claude_api}</div>}
          </div>
        </div>
      </details>

      {/* Kling */}
      <div className="card">
        <h3 style={{ marginTop: 0 }}>
          <Dot ok={kling.credentials_set && kcfg.enabled} />
          Kling AI — {tr('clips de video reales', 'real video clips')}
        </h3>
        <div style={{ fontSize: 12, color: 'var(--muted)' }}>
          {tr(
            'Genera los clips de las primeras escenas (el gancho) con video real. La API de Kling se paga aparte de la suscripción web (paquetes prepagados en klingai.com → Developer). Las demás escenas usan imágenes con movimiento de cámara.',
            'Generates the first scenes (the hook) as real video. The Kling API is billed separately from the web subscription (prepaid packages at klingai.com → Developer). Other scenes use stills with camera motion.'
          )}
        </div>
        <Row>
          <span style={{ fontSize: 12 }}>{kling.credentials_set ? '✅ ' + tr('Credenciales guardadas', 'Credentials stored') : '⚠️ ' + tr('Sin credenciales', 'No credentials')}</span>
          <input type="password" placeholder="API key" value={klingKey} onChange={(e) => setKlingKey(e.target.value)} />
          <button className="btn btn-primary" disabled={busy !== null || !klingKey.trim()} onClick={() => saveSecret('kling_api_key', klingKey, () => setKlingKey(''))}>
            {tr('Guardar', 'Save')}
          </button>
          <button
            className="btn"
            disabled={busy !== null || !kling.credentials_set}
            onClick={() =>
              run('kling_test', async () => {
                const r = await apiPost<{ ok: boolean; message: string }>('/api/v1/kling/test', {});
                notify(r.message, r.ok ? 'ok' : 'err');
              })
            }
          >
            {busy === 'kling_test' && <span className="btn-spin" />}
            {tr('Probar credenciales', 'Test credentials')}
          </button>
        </Row>
        <details style={{ marginTop: 6 }}>
          <summary style={{ fontSize: 12, cursor: 'pointer' }}>{tr('Usar AccessKey + SecretKey (cuentas antiguas)', 'Use AccessKey + SecretKey (legacy accounts)')}</summary>
          <Row>
            <input type="password" placeholder="AccessKey" value={klingAk} onChange={(e) => setKlingAk(e.target.value)} />
            <input type="password" placeholder="SecretKey" value={klingSk} onChange={(e) => setKlingSk(e.target.value)} />
            <button
              className="btn"
              disabled={busy !== null || !klingAk.trim() || !klingSk.trim()}
              onClick={async () => {
                await saveSecret('kling_access_key', klingAk, () => setKlingAk(''));
                await saveSecret('kling_secret_key', klingSk, () => setKlingSk(''));
              }}
            >
              {tr('Guardar', 'Save')}
            </button>
          </Row>
        </details>
        <Row>
          <label>
            <input type="checkbox" checked={kcfg.enabled} disabled={busy !== null} onChange={() => saveKling({ ...kcfg, enabled: !kcfg.enabled })} /> {tr('Activado', 'Enabled')}
          </label>
          <select value={kcfg.model} onChange={(e) => saveKling({ ...kcfg, model: e.target.value })}>
            <option value="kling-2.5-turbo">kling-2.5-turbo ({tr('económico', 'cheapest')})</option>
            <option value="kling-2.6">kling-2.6</option>
            <option value="kling-3.0">kling-3.0 ({tr('recomendado', 'recommended')})</option>
            <option value="kling-4.0">kling-4.0 ({tr('máxima calidad', 'best quality')})</option>
          </select>
          <select value={kcfg.resolution} onChange={(e) => saveKling({ ...kcfg, resolution: e.target.value })}>
            <option value="720p">720p</option>
            <option value="1080p">1080p</option>
          </select>
          <select value={kcfg.aspect_ratio} onChange={(e) => saveKling({ ...kcfg, aspect_ratio: e.target.value })}>
            <option value="9:16">9:16 (Shorts/Reels/TikTok)</option>
            <option value="16:9">16:9 (YouTube)</option>
            <option value="1:1">1:1</option>
          </select>
        </Row>
        <Row>
          <span style={{ fontSize: 12 }}>{tr('Clips por video', 'Clips per video')}</span>
          <input type="number" style={{ width: 60 }} value={kcfg.clips_per_video} onChange={(e) => setKcfg({ ...kcfg, clips_per_video: Number(e.target.value) })} onBlur={() => saveKling(kcfg)} />
          <span style={{ fontSize: 12 }}>{tr('Segundos por clip', 'Seconds per clip')}</span>
          <input type="number" style={{ width: 60 }} value={kcfg.duration_sec} onChange={(e) => setKcfg({ ...kcfg, duration_sec: Number(e.target.value) })} onBlur={() => saveKling(kcfg)} />
          <span style={{ fontSize: 12 }}>{tr('Presupuesto mensual USD', 'Monthly budget USD')}</span>
          <input type="number" style={{ width: 80 }} value={kcfg.monthly_budget_usd} onChange={(e) => setKcfg({ ...kcfg, monthly_budget_usd: Number(e.target.value) })} onBlur={() => saveKling(kcfg)} />
        </Row>
        <div style={{ fontSize: 12, color: 'var(--muted)', marginTop: 6 }}>
          {tr('Gastado este mes (estimado)', 'Spent this month (estimated)')}: ${kling.spent_this_month_usd.toFixed(2)} / ${kcfg.monthly_budget_usd.toFixed(2)} ·{' '}
          {tr('aprox.', 'approx.')} ${(kcfg.duration_sec * kcfg.est_usd_per_second * kcfg.clips_per_video).toFixed(2)} {tr('por video', 'per video')}
        </div>
        {kling.jobs.length > 0 && (
          <table style={{ width: '100%', fontSize: 12, marginTop: 8 }}>
            <tbody>
              {kling.jobs.slice(0, 8).map((j) => (
                <tr key={j.id} title={j.error || j.prompt}>
                  <td>{new Date(j.created_at).toLocaleString()}</td>
                  <td>{j.model}</td>
                  <td>{j.duration_sec}s</td>
                  <td>{j.status === 'succeeded' ? '✅' : j.status === 'failed' || j.status === 'timeout' ? '❌' : '⏳'} {j.status}</td>
                  <td>${j.est_cost_usd.toFixed(2)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      {/* Activity */}
      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Actividad reciente del cerebro', 'Recent brain activity')}</h3>
        {brain.recent.length === 0 ? (
          <div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('Todavía no hay llamadas.', 'No calls yet.')}</div>
        ) : (
          <table style={{ width: '100%', fontSize: 12 }}>
            <tbody>
              {brain.recent.slice(0, 15).map((c, i) => (
                <tr key={i} title={c.error}>
                  <td>{new Date(c.created_at).toLocaleTimeString()}</td>
                  <td>{c.agent_id}</td>
                  <td>{(TASK_LABEL[c.task] || [c.task, c.task])[lang === 'es' ? 0 : 1]}</td>
                  <td>{PROVIDER_LABEL[c.provider] || c.provider}</td>
                  <td>{c.ok ? '✅' : '❌'}</td>
                  <td>{c.latency_ms} ms</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <Row>
          <button className="btn" disabled={busy !== null} onClick={() => run('reload', load)}>
            {tr('Actualizar', 'Refresh')}
          </button>
        </Row>
      </div>
    </div>
  );
}
