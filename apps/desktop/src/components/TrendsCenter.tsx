import React, { useEffect, useState } from 'react';
import { apiGet, apiPost } from '../lib/api';
import { RadarPanel } from './studio/RadarPanel';

type NicheOption = { name: string; promise: string; audience: string; pillars: string[]; tone: string; why_viral: string; score: number; sample_titles: string[] };
type Charter = { channel_promise: string; audience: string; pillars: string[]; tone: string; banned: string[] };
type Config = {
  enabled: boolean;
  regions: string[];
  wiki_lang: string;
  use_google_trends: boolean;
  use_wikipedia: boolean;
  use_youtube: boolean;
  use_gemini_research: boolean;
  refresh_hours: number;
  auto_approve_min_score: number;
  charter: Charter;
};
type Proposal = {
  id: string;
  title: string;
  pillar: string;
  angle: string;
  hook: string;
  why_now: string;
  signals: string[];
  fit: number;
  timeliness: number;
  novelty: number;
  balance_penalty: number;
  score: number;
  risk: string;
  status: string;
  provider: string;
  created_at: string;
};
type Signal = { source: string; region: string; term: string; detail: string; traffic: number; url: string };
type State = { config: Config; proposals: Proposal[]; signals: Signal[]; last_refresh_at: string; youtube_key_set: boolean };

const SOURCE_LABEL: Record<string, string> = {
  google_trends: 'Google Trends',
  wikipedia: 'Wikipedia',
  youtube: 'YouTube',
  gemini_search: 'Gemini + Google',
};

export function TrendsCenter({ lang, notify }: { lang: 'es' | 'en'; notify: (msg: string, kind?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [st, setSt] = useState<State | null>(null);
  const [cfg, setCfg] = useState<Config | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [niche, setNiche] = useState<{ options: NicheOption[]; recommended: number; provider: string } | null>(null);
  const [ytKey, setYtKey] = useState('');
  const [showClosed, setShowClosed] = useState(false);
  const [showCharter, setShowCharter] = useState(false);

  async function load() {
    try {
      const s = await apiGet<State>('/api/v1/trends');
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
  const save = (next: Config, msg?: string) => {
    setCfg(next);
    run('save', async () => {
      await apiPost('/api/v1/trends', next);
    }, msg ?? tr('Guardado', 'Saved'));
  };
  const setStatus = (id: string, status: string) =>
    run('status_' + id, async () => {
      await apiPost('/api/v1/trends/proposal', { id, status });
    });

  if (!st || !cfg) return <div className="card">{tr('Cargando tendencias...', 'Loading trends...')}</div>;
  const ch = cfg.charter;
  const proposals = st.proposals.filter((p) => showClosed || p.status === 'pending' || p.status === 'approved');
  const statusLabel: Record<string, string> = {
    pending: tr('pendiente', 'pending'),
    approved: tr('aprobado', 'approved'),
    rejected: tr('descartado', 'rejected'),
    used: tr('producido', 'produced'),
    expired: tr('vencido', 'expired'),
  };
  const lines = (v: string) => v.split('\n').map((x) => x.trim()).filter(Boolean);

  return (
    <div className="grid" style={{ gap: 14 }}>
      <RadarPanel lang={lang} notify={notify} />
      <div className="card">
        <h2 style={{ marginTop: 0 }}>{tr('De qué habla la gente', 'Trend radar')}</h2>
        <div style={{ fontSize: 13, color: 'var(--muted)' }}>
          {tr(
            'Orivon mira lo que la gente busca, lee y ve hoy, y lo convierte en episodios de ciencia que respetan tu línea editorial. Las tendencias se adaptan al canal, no al revés.',
            'Orivon watches what people search, read and watch today and turns it into science episodes that respect your editorial line. Trends bend to the channel, not the other way round.'
          )}
        </div>
        <div style={{ display: 'flex', gap: 8, marginTop: 12, flexWrap: 'wrap', alignItems: 'center' }}>
          <button
            className="btn btn-primary"
            disabled={busy !== null}
            onClick={() =>
              run('refresh', async () => {
                const r = await apiPost<{ message: string; source_errors: string[]; signals_by_source: [string, number][] }>('/api/v1/trends/refresh', {});
                const total = r.signals_by_source.reduce((a, [, n]) => a + n, 0);
                notify(`${r.message} · ${total} ${tr('señales', 'signals')}${r.source_errors.length ? ' · ⚠️ ' + r.source_errors.join('; ') : ''}`, 'info');
              })
            }
          >
            {busy === 'refresh' && <span className="btn-spin" />}
            {busy === 'refresh' ? tr('Buscando tendencias...', 'Scanning trends...') : tr('Buscar tendencias ahora', 'Scan trends now')}
          </button>
          <span style={{ fontSize: 12, color: 'var(--muted)' }}>
            {st.last_refresh_at ? tr('Última búsqueda: ', 'Last scan: ') + new Date(st.last_refresh_at).toLocaleString() : tr('Nunca se ha buscado', 'Never scanned')} ·{' '}
            {tr('automática cada', 'automatic every')} {cfg.refresh_hours} h
          </span>
        </div>
      </div>

      <div className="card">
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
          <h3 style={{ margin: 0 }}>{tr('Episodios propuestos', 'Proposed episodes')}</h3>
          <label style={{ fontSize: 12 }}>
            <input type="checkbox" checked={showClosed} onChange={() => setShowClosed(!showClosed)} /> {tr('Ver cerrados', 'Show closed')}
          </label>
        </div>
        <div style={{ fontSize: 12, color: 'var(--muted)', margin: '6px 0 10px' }}>
          {cfg.auto_approve_min_score > 0
            ? tr(
                `El ciclo autónomo usa primero los que apruebes; si no hay, toma solo los de puntaje ≥ ${cfg.auto_approve_min_score} y riesgo no alto.`,
                `The autonomous loop uses approved ones first; otherwise only score ≥ ${cfg.auto_approve_min_score} and non-high risk.`
              )
            : tr('El ciclo autónomo solo usa los que apruebes.', 'The autonomous loop only uses the ones you approve.')}
        </div>
        {proposals.length === 0 ? (
          <div style={{ fontSize: 12, color: 'var(--muted)' }}>
            {tr('No hay propuestas. Pulsa "Buscar tendencias ahora".', 'No proposals. Press "Scan trends now".')}
          </div>
        ) : (
          <div className="grid" style={{ gap: 10 }}>
            {proposals.map((p) => (
              <div key={p.id} style={{ padding: 10, borderRadius: 10, background: 'var(--panel-2, rgba(127,127,127,0.08))', opacity: p.status === 'pending' || p.status === 'approved' ? 1 : 0.6 }}>
                <div style={{ display: 'flex', gap: 8, alignItems: 'baseline', flexWrap: 'wrap' }}>
                  <strong style={{ fontSize: 15 }}>{p.title}</strong>
                  <span className="badge">{p.pillar}</span>
                  <span className="badge">{statusLabel[p.status] || p.status}</span>
                  {p.risk !== 'low' && <span className="badge">⚠️ {tr('riesgo', 'risk')} {p.risk}</span>}
                  <span style={{ marginLeft: 'auto', fontWeight: 700, fontSize: 18 }}>{Math.round(p.score)}</span>
                </div>
                <div style={{ fontSize: 12, marginTop: 4 }}>
                  <em>“{p.hook}”</em>
                </div>
                <div style={{ fontSize: 12, color: 'var(--muted)', marginTop: 4 }}>
                  {p.angle}
                  <br />
                  {tr('Por qué ahora', 'Why now')}: {p.why_now}
                </div>
                <div style={{ fontSize: 11, color: 'var(--muted)', marginTop: 4 }}>
                  {tr('encaje', 'fit')} {Math.round(p.fit)} · {tr('oportunidad', 'timeliness')} {Math.round(p.timeliness)} · {tr('novedad', 'novelty')}{' '}
                  {Math.round(p.novelty)}
                  {p.balance_penalty > 0 ? ` · −${Math.round(p.balance_penalty)} ${tr('pilar repetido', 'pillar overused')}` : ''}
                  {p.signals.length ? ` · ${tr('señales', 'signals')}: ${p.signals.join(', ')}` : ''}
                </div>
                {(p.status === 'pending' || p.status === 'approved') && (
                  <div style={{ display: 'flex', gap: 6, marginTop: 8, flexWrap: 'wrap' }}>
                    {p.status === 'pending' && (
                      <button className="btn" disabled={busy !== null} onClick={() => setStatus(p.id, 'approved')}>
                        ✅ {tr('Aprobar', 'Approve')}
                      </button>
                    )}
                    <button className="btn" disabled={busy !== null} onClick={() => setStatus(p.id, 'rejected')}>
                      ✖ {tr('Descartar', 'Reject')}
                    </button>
                    <button
                      className="btn btn-primary"
                      disabled={busy !== null}
                      onClick={() =>
                        run('produce_' + p.id, async () => {
                          const r = await apiPost<{ quality_review: { total_score: number; verdict: string } }>('/api/v1/trends/produce', { id: p.id });
                          notify(`${tr('Episodio producido', 'Episode produced')} · QA ${Math.round(r.quality_review.total_score)} (${r.quality_review.verdict})`, 'ok');
                        })
                      }
                    >
                      {busy === 'produce_' + p.id && <span className="btn-spin" />}
                      {busy === 'produce_' + p.id ? tr('Produciendo...', 'Producing...') : tr('Producir ahora', 'Produce now')}
                    </button>
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </div>

      <div className="card">
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
          <h3 style={{ margin: 0 }}>{tr('Línea editorial', 'Editorial line')}</h3>
          <span style={{ flex: 1 }} />
          <button
            className="btn btn-primary"
            style={{ marginRight: 8 }}
            disabled={busy !== null}
            onClick={() =>
              run('niche', async () => {
                setNiche(await apiPost('/api/v1/trends/niche/suggest', {}));
              })
            }
          >
            {busy === 'niche' && <span className="btn-spin" />}
            {tr('Elegir nicho viral con IA', 'Pick viral niche with AI')}
          </button>
          <button className="btn" onClick={() => setShowCharter(!showCharter)}>
            {showCharter ? tr('Cerrar', 'Close') : tr('Editar', 'Edit')}
          </button>
        </div>
        {niche && (
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(240px, 1fr))', gap: 10, margin: '10px 0' }}>
            {niche.options.map((o, i) => (
              <div key={i} style={{ border: '1px solid ' + (i === niche.recommended ? '#facc15' : 'var(--border)'), borderRadius: 10, padding: 10, fontSize: 13 }}>
                <div style={{ fontWeight: 700 }}>
                  {i === niche.recommended ? '⭐ ' : ''}
                  {o.name} <span style={{ color: 'var(--muted)', fontWeight: 400 }}>· {Math.round(o.score)}/100</span>
                </div>
                <div style={{ margin: '4px 0' }}>{o.promise}</div>
                <div style={{ fontSize: 12, color: 'var(--muted)' }}>{o.why_viral}</div>
                <div style={{ fontSize: 12, marginTop: 4 }}>{o.pillars.join(' · ')}</div>
                <ul style={{ fontSize: 12, margin: '6px 0', paddingLeft: 18 }}>
                  {o.sample_titles.slice(0, 3).map((t, k) => (
                    <li key={k}>{t}</li>
                  ))}
                </ul>
                <button
                  className={i === niche.recommended ? 'btn btn-primary' : 'btn'}
                  disabled={busy !== null}
                  onClick={() =>
                    run('apply', async () => {
                      await apiPost('/api/v1/niches', { name: o.name, option: o });
                      setNiche(null);
                    }, tr('Nicho aplicado: toda la empresa se alinea a él', 'Niche applied: the whole company follows it'))
                  }
                >
                  {tr('Usar este nicho', 'Use this niche')}
                </button>
              </div>
            ))}
            <div style={{ fontSize: 11, color: 'var(--muted)', gridColumn: '1 / -1' }}>{tr('Propuesto por', 'Proposed by')} {niche.provider}</div>
          </div>
        )}
        {!showCharter ? (
          <div style={{ fontSize: 13, marginTop: 8 }}>
            <div>{ch.channel_promise}</div>
            <div style={{ marginTop: 6, display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              {ch.pillars.map((p) => (
                <span key={p} className="badge">
                  {p}
                </span>
              ))}
            </div>
            <div style={{ fontSize: 12, color: 'var(--muted)', marginTop: 6 }}>
              {tr('Prohibido', 'Banned')}: {ch.banned.join(' · ')}
            </div>
          </div>
        ) : (
          <div className="grid" style={{ gap: 8, marginTop: 8, fontSize: 12 }}>
            <label>
              {tr('Promesa del canal', 'Channel promise')}
              <textarea rows={2} style={{ width: '100%' }} value={ch.channel_promise} onChange={(e) => setCfg({ ...cfg, charter: { ...ch, channel_promise: e.target.value } })} />
            </label>
            <label>
              {tr('Audiencia', 'Audience')}
              <input style={{ width: '100%' }} value={ch.audience} onChange={(e) => setCfg({ ...cfg, charter: { ...ch, audience: e.target.value } })} />
            </label>
            <label>
              {tr('Tono', 'Tone')}
              <input style={{ width: '100%' }} value={ch.tone} onChange={(e) => setCfg({ ...cfg, charter: { ...ch, tone: e.target.value } })} />
            </label>
            <label>
              {tr('Pilares (uno por línea)', 'Pillars (one per line)')}
              <textarea rows={5} style={{ width: '100%' }} value={ch.pillars.join('\n')} onChange={(e) => setCfg({ ...cfg, charter: { ...ch, pillars: lines(e.target.value) } })} />
            </label>
            <label>
              {tr('Temas prohibidos (uno por línea)', 'Banned topics (one per line)')}
              <textarea rows={4} style={{ width: '100%' }} value={ch.banned.join('\n')} onChange={(e) => setCfg({ ...cfg, charter: { ...ch, banned: lines(e.target.value) } })} />
            </label>
            <div>
              <button className="btn btn-primary" disabled={busy !== null} onClick={() => save(cfg, tr('Línea editorial guardada', 'Editorial line saved'))}>
                {tr('Guardar línea editorial', 'Save editorial line')}
              </button>
            </div>
          </div>
        )}
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Fuentes', 'Sources')}</h3>
        <div style={{ display: 'flex', gap: 14, flexWrap: 'wrap', fontSize: 13, alignItems: 'center' }}>
          <label>
            <input type="checkbox" checked={cfg.enabled} disabled={busy !== null} onChange={() => save({ ...cfg, enabled: !cfg.enabled })} /> {tr('Radar activado', 'Radar enabled')}
          </label>
          <label>
            <input type="checkbox" checked={cfg.use_google_trends} disabled={busy !== null} onChange={() => save({ ...cfg, use_google_trends: !cfg.use_google_trends })} /> Google Trends
          </label>
          <label>
            <input type="checkbox" checked={cfg.use_wikipedia} disabled={busy !== null} onChange={() => save({ ...cfg, use_wikipedia: !cfg.use_wikipedia })} /> Wikipedia
          </label>
          <label>
            <input type="checkbox" checked={cfg.use_gemini_research} disabled={busy !== null} onChange={() => save({ ...cfg, use_gemini_research: !cfg.use_gemini_research })} />{' '}
            Gemini + Google {tr('(requiere clave de Gemini)', '(needs Gemini key)')}
          </label>
          <label>
            <input type="checkbox" checked={cfg.use_youtube} disabled={busy !== null} onChange={() => save({ ...cfg, use_youtube: !cfg.use_youtube })} /> YouTube
          </label>
        </div>
        <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap', fontSize: 13, alignItems: 'center', marginTop: 10 }}>
          <span>
            {tr('Países', 'Countries')}{' '}
            <input style={{ width: 160 }} value={cfg.regions.join(', ')} onChange={(e) => setCfg({ ...cfg, regions: e.target.value.split(/[ ,]+/).filter(Boolean) })} onBlur={() => save(cfg)} />
          </span>
          <span>
            {tr('Buscar cada', 'Scan every')}{' '}
            <input type="number" style={{ width: 55 }} value={cfg.refresh_hours} onChange={(e) => setCfg({ ...cfg, refresh_hours: Number(e.target.value) })} onBlur={() => save(cfg)} /> h
          </span>
          <span>
            {tr('Autoaprobar desde puntaje', 'Auto-approve from score')}{' '}
            <input type="number" style={{ width: 55 }} value={cfg.auto_approve_min_score} onChange={(e) => setCfg({ ...cfg, auto_approve_min_score: Number(e.target.value) })} onBlur={() => save(cfg)} />{' '}
            {tr('(0 = solo manual)', '(0 = manual only)')}
          </span>
        </div>
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', fontSize: 12, alignItems: 'center', marginTop: 10 }}>
          <span>{st.youtube_key_set ? '✅ ' + tr('Clave de YouTube guardada', 'YouTube key stored') : '⚠️ ' + tr('YouTube necesita una clave gratuita de YouTube Data API v3 (Google Cloud Console)', 'YouTube needs a free YouTube Data API v3 key (Google Cloud Console)')}</span>
          <input type="password" placeholder="AIza..." value={ytKey} onChange={(e) => setYtKey(e.target.value)} />
          <button
            className="btn"
            disabled={busy !== null || !ytKey.trim()}
            onClick={() =>
              run('yt', async () => {
                await apiPost('/api/v1/vault/secret', { key_name: 'youtube_api_key', value: ytKey.trim() });
                setYtKey('');
              }, tr('Clave guardada en la bóveda', 'Key saved to vault'))
            }
          >
            {tr('Guardar', 'Save')}
          </button>
        </div>
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Señales recientes (48 h)', 'Recent signals (48 h)')}</h3>
        {st.signals.length === 0 ? (
          <div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('Sin señales todavía.', 'No signals yet.')}</div>
        ) : (
          <table style={{ width: '100%', fontSize: 12 }}>
            <tbody>
              {st.signals.slice(0, 40).map((s, i) => (
                <tr key={i} title={s.detail}>
                  <td style={{ whiteSpace: 'nowrap' }}>
                    {SOURCE_LABEL[s.source] || s.source} · {s.region}
                  </td>
                  <td>{s.url ? <a href={s.url} target="_blank" rel="noreferrer">{s.term}</a> : s.term}</td>
                  <td style={{ textAlign: 'right' }}>{s.traffic > 0 ? s.traffic.toLocaleString() : ''}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}
