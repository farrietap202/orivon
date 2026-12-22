import React, { useEffect, useState } from 'react';
import { apiGet, apiPost } from '../lib/api';
import { LearningPanel } from './LearningPanel';

type Config = {
  inject_enabled: boolean;
  distill_every: number;
  max_rules: number;
  examples_in_prompt: number;
  auto_build_local_model: boolean;
  local_base_model: string;
  two_models: boolean;
};
type Rule = { id: string; area: string; rule: string; evidence: string; confidence: number; origin: string; active: boolean; created_at: string; hits: number; result: string; outcome: string };
type Example = {
  project_id: string;
  title: string;
  writer: string;
  critic_score: number | null;
  hook_score: number | null;
  accuracy_risk: string | null;
  critic_issues: string[];
  qa_total: number;
  qa_verdict: string;
  perf_score: number | null;
  owner_rating: number | null;
  strength: number;
  created_at: string;
};
type Summary = {
  examples_total: number;
  examples_since_distill: number;
  avg_critic_recent: number | null;
  avg_critic_previous: number | null;
  active_rules: number;
  last_distill_at: string;
  writers: [string, number][];
};
type State = { config: Config; summary: Summary; playbook: Rule[]; examples: Example[]; house_model: string };

const WRITER_LABEL: Record<string, string> = {
  claude_cli: 'Claude',
  gemini_api: 'Gemini',
  antigravity_cli: 'Antigravity',
  claude_api: 'Claude API',
  local: 'IA local',
  template: 'Plantilla',
};

export function KnowledgeCenter({ lang, notify }: { lang: 'es' | 'en'; notify: (msg: string, kind?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [st, setSt] = useState<State | null>(null);
  const [cfg, setCfg] = useState<Config | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [newRule, setNewRule] = useState('');
  const [newArea, setNewArea] = useState('hook');
  const [showOld, setShowOld] = useState(false);

  async function load() {
    try {
      const s = await apiGet<State>('/api/v1/knowledge');
      setSt(s);
      setCfg(s.config);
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
      await load();
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(null);
    }
  }
  const save = (next: Config) => {
    setCfg(next);
    run('save', async () => {
      await apiPost('/api/v1/knowledge', next);
    }, tr('Aprendizaje actualizado', 'Learning updated'));
  };

  if (!st || !cfg) return <div className="card">{tr('Cargando aprendizaje...', 'Loading learning...')}</div>;
  const s = st.summary;
  const trend =
    s.avg_critic_recent != null && s.avg_critic_previous != null ? s.avg_critic_recent - s.avg_critic_previous : null;
  const rules = st.playbook.filter((r) => showOld || r.active);
  const writerName = (w: string) => WRITER_LABEL[w.split(':')[0]] || w;

  return (
    <div className="grid" style={{ gap: 14 }}>
      <div className="card">
        <h2 style={{ marginTop: 0 }}>{tr('Aprendizaje continuo', 'Continuous learning')}</h2>
        <div style={{ fontSize: 13, color: 'var(--muted)' }}>
          {tr(
            'Cada episodio lo miden los auditores. Tus comentarios se convierten en cambios reales de producción; lo que piden los auditores solo se aplica si dos episodios coinciden, y a los pocos videos se comprueba si ayudó: lo que no mejora la nota se deshace solo.',
            'Auditors measure every episode. Your comments become real production changes; what the auditors ask for is applied only when two episodes agree, and a few videos later it is checked: what does not improve the score is undone.'
          )}
        </div>
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(150px, 1fr))', gap: 10, marginTop: 12 }}>
          <Stat label={tr('Episodios en memoria', 'Episodes in memory')} value={String(s.examples_total)} />
          <Stat label={tr('Reglas activas', 'Active rules')} value={String(s.active_rules)} />
          <Stat
            label={tr('Nota media del crítico (últimos 10)', 'Avg critic score (last 10)')}
            value={s.avg_critic_recent != null ? s.avg_critic_recent.toFixed(1) : '—'}
            sub={trend != null ? `${trend >= 0 ? '▲' : '▼'} ${Math.abs(trend).toFixed(1)} ${tr('vs. 10 anteriores', 'vs. previous 10')}` : undefined}
          />
          <Stat
            label={tr('Próxima destilación', 'Next distillation')}
            value={cfg.distill_every ? `${s.examples_since_distill}/${cfg.distill_every}` : tr('manual', 'manual')}
            sub={s.last_distill_at ? tr('Última: ', 'Last: ') + new Date(s.last_distill_at).toLocaleString() : tr('Nunca', 'Never')}
          />
        </div>
        {s.writers.length > 0 && (
          <div style={{ fontSize: 12, color: 'var(--muted)', marginTop: 10 }}>
            {tr('Quién escribió los guiones', 'Who wrote the scripts')}: {s.writers.map(([w, n]) => `${writerName(w)} ${n}`).join(' · ')}
          </div>
        )}
        <div style={{ display: 'flex', gap: 8, marginTop: 12, flexWrap: 'wrap' }}>
          <button
            className="btn btn-primary"
            disabled={busy !== null}
            onClick={() =>
              run('distill', async () => {
                const r = await apiPost<{ ok: boolean; message: string; rules_added: number; provider: string; local_model?: string | null }>(
                  '/api/v1/knowledge/distill',
                  {}
                );
                notify(
                  r.ok
                    ? `${tr('Playbook actualizado', 'Playbook updated')}: ${r.rules_added} ${tr('reglas', 'rules')} (${r.provider})${r.local_model ? ' · ' + r.local_model : ''}`
                    : r.message,
                  r.ok ? 'ok' : 'err'
                );
              })
            }
          >
            {busy === 'distill' && <span className="btn-spin" />}
            {tr('Destilar lecciones ahora', 'Distill lessons now')}
          </button>
          <button
            className="btn"
            disabled={busy !== null}
            onClick={() =>
              run('house', async () => {
                const r = await apiPost<{ ok: boolean; model?: string; message?: string }>('/api/v1/knowledge/house-model', {});
                notify(r.ok ? `${tr('Modelo local listo', 'Local model ready')}: ${r.model}` : r.message || 'error', r.ok ? 'ok' : 'err');
              })
            }
          >
            {busy === 'house' && <span className="btn-spin" />}
            {tr('Reconstruir modelo local', 'Rebuild local model')} ({st.house_model})
          </button>
        </div>
      </div>

      <LearningPanel lang={lang} notify={notify} />

      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Ajustes', 'Settings')}</h3>
        <div style={{ display: 'flex', gap: 14, flexWrap: 'wrap', alignItems: 'center', fontSize: 13 }}>
          <label>
            <input type="checkbox" checked={cfg.inject_enabled} disabled={busy !== null} onChange={() => save({ ...cfg, inject_enabled: !cfg.inject_enabled })} />{' '}
            {tr('Los agentes usan el playbook y los ejemplos', 'Agents use the playbook and examples')}
          </label>
          <label>
            <input
              type="checkbox"
              checked={cfg.auto_build_local_model}
              disabled={busy !== null}
              onChange={() => save({ ...cfg, auto_build_local_model: !cfg.auto_build_local_model })}
            />{' '}
            {tr('Reconstruir el modelo local tras cada destilación', 'Rebuild the local model after each distillation')}
          </label>
          <span>
            {tr('Destilar cada', 'Distill every')}{' '}
            <input type="number" style={{ width: 55 }} value={cfg.distill_every} onChange={(e) => setCfg({ ...cfg, distill_every: Number(e.target.value) })} onBlur={() => save(cfg)} />{' '}
            {tr('episodios (0 = manual)', 'episodes (0 = manual)')}
          </span>
          <label title={tr('Gemma 4 escribe mejor en español; Qwen 3.5 lee mejor los cuadros del video', 'Gemma 4 writes better Spanish; Qwen 3.5 reads video frames better')}>
            <input type="checkbox" checked={cfg.two_models} disabled={busy !== null} onChange={() => save({ ...cfg, two_models: !cfg.two_models })} />{' '}
            {tr('Dos IA locales: Gemma 4 escribe y Qwen 3.5 mira los videos', 'Two local AIs: Gemma 4 writes, Qwen 3.5 watches the videos')}
          </label>
          <span>
            {tr('Modelo base local', 'Local base model')}{' '}
            <input style={{ width: 130 }} value={cfg.local_base_model} onChange={(e) => setCfg({ ...cfg, local_base_model: e.target.value })} onBlur={() => save(cfg)} />
          </span>
        </div>
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Playbook de la casa', 'House playbook')}</h3>
        {rules.length === 0 ? (
          <div style={{ fontSize: 12, color: 'var(--muted)' }}>
            {tr('Aún no hay reglas. Se crean solas tras unos episodios, o puedes escribir las tuyas.', 'No rules yet. They appear after a few episodes, or you can add your own.')}
          </div>
        ) : (
          <div className="grid" style={{ gap: 6 }}>
            {rules.map((r) => (
              <div key={r.id} style={{ display: 'flex', gap: 8, alignItems: 'flex-start', fontSize: 13, opacity: r.active ? 1 : 0.5 }} title={r.evidence}>
                <input
                  type="checkbox"
                  checked={r.active}
                  disabled={busy !== null}
                  onChange={() => run('rule', async () => { await apiPost('/api/v1/knowledge/rule', { id: r.id, active: !r.active }); })}
                />
                <span className="badge">{r.area}</span>
                <span style={{ flex: 1 }}>
                  {r.rule}
                  {(r.result || r.origin === 'owner:comentario') && (
                    <span style={{ fontSize: 11, marginLeft: 6, color: r.result === 'funciona' ? '#22c55e' : r.result === 'no_ayudo' ? '#ef4444' : 'var(--muted)' }}>
                      {r.result === 'funciona' ? `✓ ${tr('comprobada', 'proven')} (${r.outcome})` : r.result === 'no_ayudo' ? `✗ ${tr('no ayudó', 'did not help')} (${r.outcome})` : tr('de tu comentario', 'from your comment')}
                    </span>
                  )}
                </span>
                <span style={{ fontSize: 11, color: 'var(--muted)', whiteSpace: 'nowrap' }}>
                  {r.origin.startsWith('owner') ? tr('tuya', 'yours') : writerName(r.origin)} · {Math.round(r.confidence * 100)}%
                </span>
              </div>
            ))}
          </div>
        )}
        <div style={{ display: 'flex', gap: 8, marginTop: 10, flexWrap: 'wrap' }}>
          <select value={newArea} onChange={(e) => setNewArea(e.target.value)}>
            {['hook', 'structure', 'language', 'visual', 'accuracy', 'pacing', 'topic'].map((a) => (
              <option key={a} value={a}>
                {a}
              </option>
            ))}
          </select>
          <input style={{ flex: 1, minWidth: 220 }} placeholder={tr('Escribe una regla tuya (siempre se respeta)', 'Write your own rule (always kept)')} value={newRule} onChange={(e) => setNewRule(e.target.value)} />
          <button
            className="btn"
            disabled={busy !== null || !newRule.trim()}
            onClick={() =>
              run('add', async () => {
                await apiPost('/api/v1/knowledge/rule', { area: newArea, rule: newRule });
                setNewRule('');
              }, tr('Regla agregada', 'Rule added'))
            }
          >
            {tr('Agregar', 'Add')}
          </button>
          <label style={{ fontSize: 12 }}>
            <input type="checkbox" checked={showOld} onChange={() => setShowOld(!showOld)} /> {tr('Ver reglas retiradas', 'Show retired rules')}
          </label>
        </div>
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Memoria de episodios', 'Episode memory')}</h3>
        <div style={{ fontSize: 12, color: 'var(--muted)', marginBottom: 6 }}>
          {tr('Marca 👍 lo que te gusta y 👎 lo que no: pesa más que la nota del crítico.', 'Mark 👍 what you like and 👎 what you do not: it outweighs the critic score.')}
        </div>
        {st.examples.length === 0 ? (
          <div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('Todavía no hay episodios.', 'No episodes yet.')}</div>
        ) : (
          <table style={{ width: '100%', fontSize: 12 }}>
            <thead>
              <tr style={{ textAlign: 'left', color: 'var(--muted)' }}>
                <th>{tr('Episodio', 'Episode')}</th>
                <th>{tr('Escritor', 'Writer')}</th>
                <th>{tr('Crítico', 'Critic')}</th>
                <th>{tr('Rendimiento', 'Performance')}</th>
                <th>QA</th>
                <th>{tr('Fuerza', 'Strength')}</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {st.examples.map((e) => (
                <tr key={e.project_id} title={e.critic_issues.join('\n')}>
                  <td>{e.title}</td>
                  <td>{writerName(e.writer)}</td>
                  <td>
                    {e.critic_score != null ? Math.round(e.critic_score) : '—'}
                    {e.accuracy_risk === 'high' ? ' ⚠️' : ''}
                  </td>
                  <td>{e.perf_score != null ? Math.round(e.perf_score) : '—'}</td>
                  <td>
                    {Math.round(e.qa_total)} {e.qa_verdict === 'approved' ? '✅' : ''}
                  </td>
                  <td>{Math.round(e.strength)}</td>
                  <td style={{ whiteSpace: 'nowrap' }}>
                    {[1, -1].map((r) => (
                      <button
                        key={r}
                        className="btn"
                        style={{ padding: '2px 6px', marginLeft: 2, opacity: e.owner_rating === r ? 1 : 0.45 }}
                        disabled={busy !== null}
                        onClick={() =>
                          run('rate', async () => {
                            await apiPost('/api/v1/knowledge/rate', { project_id: e.project_id, rating: e.owner_rating === r ? 0 : r });
                          })
                        }
                      >
                        {r > 0 ? '👍' : '👎'}
                      </button>
                    ))}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}

function Stat({ label, value, sub }: { label: string; value: string; sub?: string }) {
  return (
    <div style={{ padding: 10, borderRadius: 10, background: 'var(--panel-2, rgba(127,127,127,0.08))' }}>
      <div style={{ fontSize: 11, color: 'var(--muted)' }}>{label}</div>
      <div style={{ fontSize: 22, fontWeight: 700 }}>{value}</div>
      {sub && <div style={{ fontSize: 11, color: 'var(--muted)' }}>{sub}</div>}
    </div>
  );
}
