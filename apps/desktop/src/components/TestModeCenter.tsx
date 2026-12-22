import React, { useEffect, useRef, useState } from 'react';
import { apiGet, apiPost, BASE_URL, LOCAL_TOKEN } from '../lib/api';
import { EpisodeCard, Episode, scoreColor } from './EpisodeCard';

type NicheStat = { name: string; promise: string; ai_score: number; episodes: number; avg_score: number; option: any };
type TM = { active: boolean; round: number; niche: string; started_at: string; last_message: string; niches: NicheStat[] };
type SkillState = { name: string; version: string; candidate: { rev: number; runs: number; rules: string[] } | null } | null;
type Status = { testmode: TM; operation: { running: boolean; stage: string; detail: string; title: string }; references: number; turns?: boolean; skill?: SkillState };
type Ref = { id: string; file_name: string; duration: number; metrics: { lufs: number | null; pauses_per_min: number; cuts_per_min: number }; style: any };

/** "Modo prueba": the whole team trains on the owner's reference videos; nothing is published. */
export function TestModeCenter({ lang, notify }: { lang: 'es' | 'en'; notify: (m: string, k?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [st, setSt] = useState<Status | null>(null);
  const [refs, setRefs] = useState<Ref[]>([]);
  const [eps, setEps] = useState<Episode[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [upload, setUpload] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  async function load() {
    try {
      setSt(await apiGet<Status>('/api/v1/testmode'));
    } catch {
      /* API restarting */
    }
  }
  async function loadLists() {
    try {
      const [r, e] = await Promise.all([apiGet<{ references: Ref[] }>('/api/v1/references'), apiGet<{ episodes: Episode[] }>('/api/v1/episodes?demo=1&limit=30')]);
      setRefs(r.references);
      setEps(e.episodes);
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    }
  }
  useEffect(() => {
    load();
    loadLists();
    const a = window.setInterval(load, 3000);
    const b = window.setInterval(loadLists, 20000);
    return () => {
      window.clearInterval(a);
      window.clearInterval(b);
    };
  }, []);

  async function act(id: string, fn: () => Promise<void>, ok?: string) {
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

  async function addFiles(files: FileList) {
    for (const f of Array.from(files)) {
      setUpload(tr(`Analizando «${f.name}»…`, `Analysing «${f.name}»…`));
      try {
        const res = await fetch(`${BASE_URL}/api/v1/references?name=${encodeURIComponent(f.name)}`, {
          method: 'POST',
          headers: { Authorization: `Bearer ${LOCAL_TOKEN}`, 'Content-Type': 'application/octet-stream' },
          body: f,
        });
        const j = await res.json().catch(() => ({}));
        if (!res.ok) throw new Error(j.error || `HTTP ${res.status}`);
        notify(tr(`Referencia agregada: ${f.name}`, `Reference added: ${f.name}`), 'ok');
      } catch (e: any) {
        notify(`${f.name}: ${e.message || e}`, 'err');
      }
    }
    setUpload(null);
    loadLists();
  }

  if (!st) return <div className="card">{tr('Cargando...', 'Loading...')}</div>;
  const tm = st.testmode;
  const niches = [...tm.niches].sort((a, b) => b.avg_score - a.avg_score || b.ai_score - a.ai_score);

  return (
    <div className="grid" style={{ gap: 14 }}>
      <div className="card">
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
          <div>
            <h2 style={{ margin: 0 }}>🧪 {tr('Modo prueba', 'Test mode')}</h2>
            <div style={{ fontSize: 13, color: 'var(--muted)', maxWidth: 640 }}>
              {tr(
                'Todo el equipo trabaja en bucle solo para aprender: busca el nicho más viral, produce episodios, los 4 auditores los comparan con tus videos de referencia y las correcciones pasan al playbook. Nada se publica en redes. Funciona cualquier día.',
                'The whole team loops only to learn: finds the most viral niche, produces episodes, 4 auditors compare them with your reference videos and the fixes go to the playbook. Nothing is published. Works any day.'
              )}
            </div>
          </div>
          {tm.active ? (
            <button className="btn btn-danger" disabled={busy !== null} onClick={() => act('stop', () => apiPost('/api/v1/testmode/stop', {}), tr('Deteniendo el Modo prueba', 'Stopping test mode'))}>
              ■ {tr('Detener modo prueba', 'Stop test mode')}
            </button>
          ) : (
            <button className="btn btn-primary" disabled={busy !== null} onClick={() => act('start', () => apiPost('/api/v1/testmode/start', {}), tr('Modo prueba en marcha', 'Test mode running'))}>
              🧪 {tr('Modo prueba', 'Test mode')}
            </button>
          )}
        </div>
        {tm.active && (
          <div style={{ marginTop: 12, padding: 10, borderRadius: 8, background: 'rgba(56,189,248,0.08)', border: '1px solid rgba(56,189,248,0.35)' }}>
            <b>
              <span className="btn-spin" /> {tr('Ejecutando modo prueba', 'Running test mode')} · {tr('ronda', 'round')} {tm.round}
            </b>
            {tm.niche && <span> · {tr('nicho', 'niche')} «{tm.niche}»</span>}
            {st.operation.running && (
              <div style={{ fontSize: 13, marginTop: 4 }}>
                {st.operation.stage} — {st.operation.detail}
              </div>
            )}
          </div>
        )}
        {st.skill && (
          <div style={{ fontSize: 13, marginTop: 8 }}>
            📘 {st.turns ? tr('Las skills se turnan; el próximo video es de', 'Skills take turns; next video by') : tr('Skill principal', 'Primary skill')}: <b>{st.skill.name}</b> v{st.skill.version}
            {st.skill.candidate
              ? ' · ' + tr(`probando la versión candidata r${st.skill.candidate.rev} (${st.skill.candidate.runs}/3 rondas)`, `trying candidate r${st.skill.candidate.rev} (${st.skill.candidate.runs}/3 rounds)`)
              : ' · ' + tr('el Modo prueba la afina sin cambiar su línea', 'test mode refines it without changing its line')}
          </div>
        )}
        {tm.last_message && <div style={{ fontSize: 12, color: 'var(--muted)', marginTop: 8 }}>{tm.last_message}</div>}
        {st.references === 0 && (
          <div style={{ fontSize: 13, marginTop: 8, color: '#f59e0b' }}>⚠️ {tr('Agrega videos de referencia abajo para que los auditores sepan qué estilo buscar.', 'Add reference videos below so the auditors know the target style.')}</div>
        )}
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>🏆 {tr('Nichos explorados', 'Explored niches')}</h3>
        {niches.length === 0 ? (
          <div style={{ fontSize: 13, color: 'var(--muted)' }}>{tr('Al iniciar, la IA propone nichos virales y prueba cada uno.', 'On start the AI proposes viral niches and tries each.')}</div>
        ) : (
          <table style={{ width: '100%', fontSize: 13, borderCollapse: 'collapse' }}>
            <thead>
              <tr style={{ textAlign: 'left', color: 'var(--muted)' }}>
                <th>{tr('Nicho', 'Niche')}</th>
                <th>{tr('Potencial IA', 'AI potential')}</th>
                <th>{tr('Episodios', 'Episodes')}</th>
                <th>{tr('Resultado', 'Result')}</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {niches.map((n, i) => (
                <tr key={n.name} style={{ borderTop: '1px solid var(--border)' }}>
                  <td style={{ padding: '6px 0' }}>
                    {i === 0 && n.episodes > 0 ? '🥇 ' : ''}
                    <b>{n.name}</b>
                    <div style={{ fontSize: 11, color: 'var(--muted)' }}>{n.promise}</div>
                  </td>
                  <td>{n.ai_score ? n.ai_score.toFixed(0) : '—'}</td>
                  <td>{n.episodes}</td>
                  <td style={{ color: scoreColor(n.episodes ? n.avg_score : null) }}>{n.episodes ? n.avg_score.toFixed(0) : '—'}</td>
                  <td>
                    <button
                      className="btn"
                      disabled={busy !== null || !n.option?.name}
                      onClick={() => act('apply', () => apiPost('/api/v1/niches', { name: n.name, option: n.option }), tr(`Canal alineado a «${n.name}»`, `Channel set to «${n.name}»`))}
                    >
                      {tr('Usar en el canal', 'Use for channel')}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      <div className="card">
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
          <h3 style={{ margin: 0 }}>🎬 {tr('Videos de referencia', 'Reference videos')} ({refs.length})</h3>
          <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
            {upload && (
              <span style={{ fontSize: 12 }}>
                <span className="btn-spin" /> {upload}
              </span>
            )}
            <button className="btn btn-primary" disabled={!!upload} onClick={() => fileRef.current?.click()}>
              + {tr('Agregar videos', 'Add videos')}
            </button>
            <input ref={fileRef} type="file" accept="video/*" multiple style={{ display: 'none' }} onChange={(e) => e.target.files && addFiles(e.target.files)} />
          </div>
        </div>
        <div style={{ fontSize: 12, color: 'var(--muted)', margin: '6px 0' }}>
          {tr('La IA local mira cada video, describe su estilo y mide volumen, pausas y cortes. Los auditores comparan cada episodio contra esto.', 'The local AI watches each video, describes its style and measures loudness, pauses and cuts.')}
        </div>
        {refs.map((r) => (
          <div key={r.id} style={{ padding: '8px 0', borderTop: '1px solid var(--border)', fontSize: 12 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', gap: 8 }}>
              <b>
                {r.file_name} · {r.duration.toFixed(0)} s · {r.metrics.lufs != null ? `${r.metrics.lufs.toFixed(1)} LUFS` : ''}
              </b>
              <button className="btn" style={{ padding: '1px 8px', fontSize: 11 }} onClick={() => act('del', async () => { await fetch(`${BASE_URL}/api/v1/references/${r.id}`, { method: 'DELETE', headers: { Authorization: `Bearer ${LOCAL_TOKEN}` } }); await loadLists(); })}>
                ✕
              </button>
            </div>
            {r.style?.error ? (
              <div style={{ color: '#f59e0b' }}>{tr('Pendiente de análisis (se reintenta al iniciar el Modo prueba)', 'Analysis pending')}</div>
            ) : (
              <div style={{ color: 'var(--muted)' }}>
                {r.style?.formato} — {r.style?.estilo_visual}
                {Array.isArray(r.style?.claves) && <div>✓ {r.style.claves.join(' · ')}</div>}
              </div>
            )}
          </div>
        ))}
      </div>

      <h3 style={{ margin: '6px 0 0' }}>{tr('Episodios de prueba — califícalos para que la IA aprenda', 'Test episodes — rate them so the AI learns')}</h3>
      {eps.length === 0 && <div className="card" style={{ fontSize: 13 }}>{tr('Aún no hay episodios de prueba.', 'No test episodes yet.')}</div>}
      {eps.map((e) => (
        <EpisodeCard key={e.id} ep={e} lang={lang} notify={notify} onRated={loadLists} />
      ))}
    </div>
  );
}
