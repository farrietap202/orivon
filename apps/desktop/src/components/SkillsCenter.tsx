import React, { useEffect, useRef, useState } from 'react';
import { apiGet, apiPost, BASE_URL, LOCAL_TOKEN } from '../lib/api';
import { scoreColor } from './EpisodeCard';

type Revision = {
  skill_id: string;
  rev: number;
  status: 'champion' | 'candidate' | 'retired';
  rules: string[];
  targets: Record<string, number>;
  rationale: string;
  created_at: string;
  decided_at: string | null;
  runs: number;
  avg_score: number | null;
};
type Skill = {
  id: string;
  name: string;
  description: string;
  version: string;
  version_label: string;
  enabled: boolean;
  primary: boolean;
  in_rotation: boolean;
  drives_format: boolean;
  kind: string;
  episodes: number;
  builtin: boolean;
  has_targets: boolean;
  has_compact_prompt: boolean;
  files: string[];
  champion: Revision | null;
  candidate: Revision | null;
};
type Check = { metric: string; value: number | null; unit: string; target: number | null; min: number | null; max: number | null; verdict: string };
type Report = { score: number; words: number; duration: number; checks: Check[]; fixes: string[] };

const VERDICT: Record<string, string> = { ok: '✓', borde: '⚠', fuera: '✗', 'sin dato': '–' };
const VCOLOR: Record<string, string> = { ok: '#22c55e', borde: '#f59e0b', fuera: '#ef4444', 'sin dato': 'var(--muted)' };

/** Skills: packaged know-how (like the owner's style bible) that every agent follows. */
export function SkillsCenter({ lang, notify }: { lang: 'es' | 'en'; notify: (m: string, k?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [skills, setSkills] = useState<Skill[]>([]);
  const [sel, setSel] = useState<string>('');
  const [revs, setRevs] = useState<Revision[]>([]);
  const [file, setFile] = useState<{ path: string; text: string } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [mode, setMode] = useState<'rotate' | 'fixed'>('rotate');
  const [next, setNext] = useState<string | null>(null);
  const [script, setScript] = useState('');
  const [report, setReport] = useState<Report | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  async function load() {
    try {
      const j = await apiGet<{ skills: Skill[]; mode: 'rotate' | 'fixed'; next: string | null }>('/api/v1/skills');
      setSkills(j.skills);
      setMode(j.mode);
      setNext(j.next);
      const cur = j.skills.find((s) => s.id === sel) || j.skills.find((s) => s.primary) || j.skills[0];
      if (cur && cur.id !== sel) setSel(cur.id);
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    }
  }
  async function loadRevs(id: string) {
    try {
      setRevs((await apiGet<{ revisions: Revision[] }>(`/api/v1/skills/${id}/revisions`)).revisions);
    } catch {
      setRevs([]);
    }
  }
  useEffect(() => {
    load();
    const t = window.setInterval(load, 15000);
    return () => window.clearInterval(t);
  }, []);
  useEffect(() => {
    if (!sel) return;
    loadRevs(sel);
    setFile(null);
  }, [sel]);

  async function act(id: string, fn: () => Promise<unknown>, ok?: string) {
    setBusy(id);
    try {
      await fn();
      if (ok) notify(ok, 'ok');
      await load();
      if (sel) await loadRevs(sel);
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(null);
    }
  }

  async function install(files: FileList) {
    for (const f of Array.from(files)) {
      await act(
        'install',
        async () => {
          const res = await fetch(`${BASE_URL}/api/v1/skills?name=${encodeURIComponent(f.name)}`, {
            method: 'POST',
            headers: { Authorization: `Bearer ${LOCAL_TOKEN}`, 'Content-Type': 'application/octet-stream' },
            body: f,
          });
          const j = await res.json().catch(() => ({}));
          if (!res.ok) throw new Error(j.error || `HTTP ${res.status}`);
          setSel(j.id);
        },
        tr(`Skill instalada: ${f.name}`, `Skill installed: ${f.name}`)
      );
    }
  }

  async function openFile(id: string, path: string) {
    try {
      setFile(await apiGet<{ path: string; text: string }>(`/api/v1/skills/${id}/file?path=${encodeURIComponent(path)}`));
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    }
  }

  async function validate() {
    try {
      const j = await apiPost<{ report: Report }>('/api/v1/skills/check', { text: script });
      setReport(j.report);
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    }
  }

  const s = skills.find((x) => x.id === sel);
  const textFiles = (s?.files || []).filter((f) => /\.(md|json|txt|py)$/i.test(f) || f === 'Modelfile');

  return (
    <div className="grid" style={{ gap: 14 }}>
      <div className="card">
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
          <div>
            <h2 style={{ margin: 0 }}>📘 {tr('Skills', 'Skills')}</h2>
            <div style={{ fontSize: 13, color: 'var(--muted)', maxWidth: 680 }}>
              {tr(
                'Una skill es conocimiento empaquetado que sigue todo el equipo. Cada video lo dirige UNA skill: el guionista escribe en su formato, su validador mide el guion y el Auditor de la skill mide el video terminado. Si activas «Turnarse», se alternan. Las skills que no definen un formato propio se suman como guía extra.',
                'A skill is packaged know-how the whole team follows. ONE skill leads each video: the writer uses its format, its validator measures the script and the Skill auditor measures the finished video. With “Take turns” they alternate. Skills without a format of their own are added as extra guidance.'
              )}
            </div>
          </div>
          <div>
            <input ref={fileRef} type="file" accept=".skill,.zip" multiple style={{ display: 'none' }} onChange={(e) => e.target.files && install(e.target.files)} />
            <button className="btn btn-primary" disabled={busy !== null} onClick={() => fileRef.current?.click()}>
              {busy === 'install' ? <span className="btn-spin" /> : '+'} {tr('Agregar skill (.skill o .zip)', 'Add skill (.skill or .zip)')}
            </button>
          </div>
        </div>
        <div style={{ fontSize: 12, color: 'var(--muted)', marginTop: 8 }}>
          🔒 {tr('Orivon lee el texto y los objetivos de la skill. Nunca ejecuta los scripts que trae: usa su propio validador.', 'Orivon reads the skill text and targets. It never runs the scripts inside: it uses its own validator.')}
        </div>
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>🔁 {tr('Qué skill hace cada video', 'Which skill makes each video')}</h3>
        <div style={{ display: 'flex', gap: 18, flexWrap: 'wrap', fontSize: 14 }}>
          <label>
            <input type="radio" name="skill-mode" checked={mode === 'rotate'} disabled={busy !== null} onChange={() => act('mode', () => apiPost('/api/v1/skills/mode', { mode: 'rotate' }), tr('Las skills se turnan: una por video', 'Skills take turns: one per video'))} />{' '}
            <b>{tr('Turnarse', 'Take turns')}</b> — {tr('un video con cada una', 'one video each')}
          </label>
          <label>
            <input type="radio" name="skill-mode" checked={mode === 'fixed'} disabled={busy !== null} onChange={() => act('mode', () => apiPost('/api/v1/skills/mode', { mode: 'fixed' }), tr('Todos los videos usan la skill principal', 'Every video uses the primary skill'))} />{' '}
            <b>{tr('Solo la principal', 'Primary only')}</b>
          </label>
        </div>
        {mode === 'rotate' && next && (
          <div style={{ marginTop: 8, fontSize: 13 }}>
            {tr('El próximo video lo hace', 'The next video is made by')} <b>«{skills.find((k) => k.id === next)?.name || next}»</b>.{' '}
            <span style={{ color: 'var(--muted)' }}>{tr('Marca abajo cuáles entran en el turno.', 'Tick below which ones take part.')}</span>
          </div>
        )}
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Instaladas', 'Installed')}</h3>
        <table style={{ width: '100%', fontSize: 13, borderCollapse: 'collapse' }}>
          <thead>
            <tr style={{ textAlign: 'left', color: 'var(--muted)' }}>
              <th>{tr('Skill', 'Skill')}</th>
              <th>{tr('Versión', 'Version')}</th>
              <th>{tr('Activa', 'Enabled')}</th>
              <th>{tr('Se turna', 'In turn')}</th>
              <th>{tr('Principal', 'Primary')}</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {skills.map((k) => (
              <tr key={k.id} style={{ borderTop: '1px solid var(--border)', background: k.id === sel ? 'rgba(56,189,248,0.06)' : undefined, cursor: 'pointer' }} onClick={() => setSel(k.id)}>
                <td style={{ padding: '6px 4px' }}>
                  <b>{k.name}</b>{' '}
                  <span className="badge">{k.kind === 'sketch' ? tr('sketch de dos personajes', 'two-character sketch') : k.kind === 'narrado' ? tr('video narrado', 'narrated video') : tr('guía', 'guide')}</span>{' '}
                  {k.episodes > 0 && <span style={{ fontSize: 11, color: 'var(--muted)' }}>{k.episodes} {tr('videos', 'videos')}</span>} {k.builtin && <span style={{ fontSize: 11, color: 'var(--muted)' }}>· {tr('incluida', 'bundled')}</span>}
                  <div style={{ fontSize: 12, color: 'var(--muted)', maxWidth: 520 }}>{k.description.slice(0, 180)}{k.description.length > 180 ? '…' : ''}</div>
                </td>
                <td>
                  v{k.version_label}
                  {k.candidate && <div style={{ fontSize: 11, color: '#f59e0b' }}>{tr(`candidata r${k.candidate.rev} en prueba`, `candidate r${k.candidate.rev} in trial`)}</div>}
                </td>
                <td onClick={(e) => e.stopPropagation()}>
                  <input type="checkbox" checked={k.enabled} disabled={busy !== null} onChange={(e) => act('en', () => apiPost(`/api/v1/skills/${k.id}/enable`, { enabled: e.target.checked }))} />
                </td>
                <td onClick={(e) => e.stopPropagation()}>
                  {k.drives_format ? (
                    <input type="checkbox" checked={k.in_rotation && k.enabled} disabled={busy !== null || !k.enabled || mode !== 'rotate'} onChange={(e) => act('rot', () => apiPost(`/api/v1/skills/${k.id}/rotation`, { enabled: e.target.checked }))} />
                  ) : (
                    <span style={{ color: 'var(--muted)' }}>—</span>
                  )}
                </td>
                <td onClick={(e) => e.stopPropagation()}>
                  <input type="radio" name="primary-skill" checked={k.primary} disabled={busy !== null} onChange={() => act('pr', () => apiPost(`/api/v1/skills/${k.id}/primary`, {}), tr(`«${k.name}» define ahora los videos`, `«${k.name}» now drives the videos`))} />
                </td>
                <td onClick={(e) => e.stopPropagation()}>
                  {!k.builtin && (
                    <button
                      className="btn"
                      style={{ padding: '1px 8px', fontSize: 11 }}
                      disabled={busy !== null}
                      onClick={() =>
                        window.confirm(tr(`¿Borrar la skill «${k.name}»? Se borran sus archivos y su historial de versiones.`, `Delete «${k.name}»? Its files and version history are removed.`)) &&
                        act('del', async () => {
                          const r = await fetch(`${BASE_URL}/api/v1/skills/${k.id}`, { method: 'DELETE', headers: { Authorization: `Bearer ${LOCAL_TOKEN}` } });
                          if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error || `HTTP ${r.status}`);
                        })
                      }
                    >
                      {tr('Borrar', 'Delete')}
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {skills.length > 0 && !skills.some((k) => k.primary) && (
          <div style={{ marginTop: 8, fontSize: 13, color: '#f59e0b' }}>⚠️ {tr('No hay skill principal: los videos usan el estilo genérico.', 'No primary skill: videos use the generic style.')}</div>
        )}
      </div>

      {s && (
        <div className="card">
          <h3 style={{ marginTop: 0 }}>
            🧬 {tr('Evolución de', 'Evolution of')} «{s.name}»
          </h3>
          <div style={{ fontSize: 13, color: 'var(--muted)', marginBottom: 8, maxWidth: 720 }}>
            {tr(
              'El Modo prueba mejora la skill sin cambiar su línea: cada 3 rondas el editor de la skill propone ajustes (reglas extra y objetivos movidos solo dentro de los rangos medidos), un guardián descarta lo que contradiga la skill, y la versión candidata se prueba 3 rondas. Solo queda vigente si iguala o supera a la actual (cumplimiento, auditores, QA y tus estrellas). Los videos normales siempre usan la versión vigente. Los archivos originales nunca se modifican.',
              'Test mode improves the skill without changing its line: every 3 rounds the skill editor proposes adjustments (extra rules and targets moved only inside the measured ranges), a guardian drops anything that contradicts the skill, and the candidate is tried for 3 rounds. It becomes current only if it matches or beats the current one. Normal videos always use the current version. The original files are never modified.'
            )}
          </div>
          {revs.length === 0 ? (
            <div style={{ fontSize: 13, color: 'var(--muted)' }}>{tr('Sin versiones todavía.', 'No versions yet.')}</div>
          ) : (
            <table style={{ width: '100%', fontSize: 13, borderCollapse: 'collapse' }}>
              <thead>
                <tr style={{ textAlign: 'left', color: 'var(--muted)' }}>
                  <th>{tr('Versión', 'Version')}</th>
                  <th>{tr('Estado', 'Status')}</th>
                  <th>{tr('Ajustes aprendidos', 'Learned adjustments')}</th>
                  <th>{tr('Rondas', 'Rounds')}</th>
                  <th>{tr('Puntaje', 'Score')}</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {revs.map((r) => (
                  <tr key={r.rev} style={{ borderTop: '1px solid var(--border)', verticalAlign: 'top' }}>
                    <td style={{ padding: '6px 4px' }}>{r.rev === 0 ? tr('original', 'original') : `r${r.rev}`}</td>
                    <td style={{ color: r.status === 'champion' ? '#22c55e' : r.status === 'candidate' ? '#f59e0b' : 'var(--muted)' }}>
                      {r.status === 'champion' ? tr('vigente', 'current') : r.status === 'candidate' ? tr('en prueba', 'in trial') : tr('archivada', 'archived')}
                    </td>
                    <td style={{ maxWidth: 460 }}>
                      {r.rules.length === 0 && Object.keys(r.targets || {}).length === 0 ? (
                        <span style={{ color: 'var(--muted)' }}>{r.rationale || '—'}</span>
                      ) : (
                        <>
                          <ul style={{ margin: 0, paddingLeft: 18 }}>
                            {r.rules.map((x, i) => (
                              <li key={i}>{x}</li>
                            ))}
                          </ul>
                          {Object.keys(r.targets || {}).length > 0 && (
                            <div style={{ fontSize: 12, color: 'var(--muted)' }}>
                              {tr('Objetivos', 'Targets')}: {Object.entries(r.targets).map(([k, v]) => `${k.replace(/^(guion|sketch)\./, '')} → ${v}`).join(' · ')}
                            </div>
                          )}
                          {r.rationale && <div style={{ fontSize: 12, color: 'var(--muted)', fontStyle: 'italic' }}>{r.rationale}</div>}
                        </>
                      )}
                    </td>
                    <td>{r.runs}</td>
                    <td style={{ color: scoreColor(r.avg_score) }}>{r.avg_score != null ? r.avg_score.toFixed(0) : '—'}</td>
                    <td style={{ whiteSpace: 'nowrap' }}>
                      {r.status !== 'champion' && (
                        <button className="btn" style={{ padding: '1px 8px', fontSize: 11 }} disabled={busy !== null} onClick={() => act('prom', () => apiPost(`/api/v1/skills/${s.id}/revisions/${r.rev}/promote`, {}), tr('Versión vigente actualizada', 'Current version updated'))}>
                          {r.rev === 0 ? tr('Volver a la original', 'Back to original') : tr('Usar esta', 'Use this')}
                        </button>
                      )}{' '}
                      {r.status === 'candidate' && (
                        <button className="btn" style={{ padding: '1px 8px', fontSize: 11 }} disabled={busy !== null} onClick={() => act('ret', () => apiPost(`/api/v1/skills/${s.id}/revisions/${r.rev}/retire`, {}), tr('Candidata descartada', 'Candidate discarded'))}>
                          {tr('Descartar', 'Discard')}
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      )}

      {s && s.primary && s.kind === 'narrado' && (
        <div className="card">
          <h3 style={{ marginTop: 0 }}>✅ {tr('Validar un guion con la skill', 'Check a script with the skill')}</h3>
          <div style={{ fontSize: 13, color: 'var(--muted)', marginBottom: 6 }}>
            {tr('Pega un guion (con bloques [0:00–0:04] GANCHO y líneas VOZ:, o texto plano) y Orivon lo mide con los objetivos de la skill.', 'Paste a script (with [0:00–0:04] HOOK blocks and VOZ: lines, or plain text) and Orivon measures it with the skill targets.')}
          </div>
          <textarea value={script} onChange={(e) => setScript(e.target.value)} rows={8} style={{ width: '100%', fontFamily: 'monospace', fontSize: 12 }} placeholder="[0:00–0:04] GANCHO&#10;VOZ: …" />
          <button className="btn" style={{ marginTop: 6 }} disabled={!script.trim()} onClick={validate}>
            {tr('Validar', 'Check')}
          </button>
          {report && (
            <div style={{ marginTop: 10 }}>
              <b style={{ color: scoreColor(report.score) }}>{report.score.toFixed(0)}/100</b> · {report.words} {tr('palabras', 'words')} · {report.duration} s
              <table style={{ width: '100%', fontSize: 12, borderCollapse: 'collapse', marginTop: 6 }}>
                <tbody>
                  {report.checks.map((c, i) => (
                    <tr key={i} style={{ borderTop: '1px solid var(--border)' }}>
                      <td style={{ color: VCOLOR[c.verdict], width: 22 }}>{VERDICT[c.verdict] || c.verdict}</td>
                      <td>{c.metric}</td>
                      <td>
                        {c.value ?? '—'} {c.unit}
                      </td>
                      <td style={{ color: 'var(--muted)' }}>
                        {c.target != null ? `${tr('objetivo', 'target')} ${c.target}` : ''} {c.min != null && c.max != null ? `(${c.min}–${c.max})` : ''}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {report.fixes.length > 0 && (
                <ul style={{ fontSize: 12, marginTop: 6 }}>
                  {report.fixes.map((f, i) => (
                    <li key={i}>{f}</li>
                  ))}
                </ul>
              )}
            </div>
          )}
        </div>
      )}

      {s && (
        <div className="card">
          <h3 style={{ marginTop: 0 }}>📄 {tr('Contenido', 'Contents')}</h3>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
            {textFiles.map((f) => (
              <button key={f} className="btn" style={{ padding: '2px 8px', fontSize: 12, opacity: file?.path === f ? 1 : 0.8 }} onClick={() => openFile(s.id, f)}>
                {f}
              </button>
            ))}
          </div>
          {file && <pre style={{ marginTop: 10, maxHeight: 420, overflow: 'auto', fontSize: 12, whiteSpace: 'pre-wrap', background: 'rgba(0,0,0,0.2)', padding: 10, borderRadius: 8 }}>{file.text}</pre>}
        </div>
      )}
    </div>
  );
}
