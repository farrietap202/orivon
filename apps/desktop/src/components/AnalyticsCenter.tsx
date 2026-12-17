import React, { useEffect, useState } from 'react';
import { apiGet } from '../lib/api';
import { Episode, scoreColor } from './EpisodeCard';

type Summary = { episodes: number; demos: number; published: number; rated: number; avg_qa: number | null; avg_audit: number | null; avg_stars: number | null; views: number; likes: number };

/** Analytics lab: every episode with its quality, auditors, owner rating and real platform numbers. */
export function AnalyticsCenter({ lang, notify }: { lang: 'es' | 'en'; notify: (m: string, k?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [data, setData] = useState<{ summary: Summary; episodes: Episode[] } | null>(null);
  const [filter, setFilter] = useState<'all' | '1' | '0'>('all');

  async function load(f = filter) {
    try {
      setData(await apiGet(`/api/v1/episodes?demo=${f}&limit=120`));
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    }
  }
  useEffect(() => {
    load();
  }, []);

  const s = data?.summary;
  const tile = (label: string, value: React.ReactNode, color?: string) => (
    <div className="card" style={{ padding: 12, minWidth: 130, flex: 1 }}>
      <div style={{ fontSize: 11, color: 'var(--muted)' }}>{label}</div>
      <div style={{ fontSize: 22, fontWeight: 700, color }}>{value}</div>
    </div>
  );
  // niche ranking from the same rows
  const byNiche: Record<string, { n: number; sum: number }> = {};
  for (const e of data?.episodes || []) {
    const v = e.stars != null ? e.stars * 20 : e.audit ?? e.qa;
    if (v == null) continue;
    byNiche[e.niche] = byNiche[e.niche] || { n: 0, sum: 0 };
    byNiche[e.niche].n++;
    byNiche[e.niche].sum += v;
  }
  const niches = Object.entries(byNiche)
    .map(([k, v]) => ({ niche: k, n: v.n, avg: v.sum / v.n }))
    .sort((a, b) => b.avg - a.avg);

  return (
    <div className="grid" style={{ gap: 14 }}>
      <div className="card">
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
          <h3 style={{ margin: 0 }}>{tr('Laboratorio Analítico', 'Analytics Lab')}</h3>
          <div style={{ display: 'flex', gap: 6 }}>
            {(['all', '0', '1'] as const).map((f) => (
              <button key={f} className={'btn' + (filter === f ? ' btn-primary' : '')} onClick={() => { setFilter(f); load(f); }}>
                {f === 'all' ? tr('Todos', 'All') : f === '0' ? tr('Reales', 'Real') : tr('De prueba', 'Test')}
              </button>
            ))}
            <button className="btn" onClick={() => load()}>↻</button>
          </div>
        </div>
        <div style={{ fontSize: 12, color: 'var(--muted)', marginTop: 6 }}>
          {tr('Vistas y likes llegan cuando las redes están conectadas y hay videos publicados (nunca se inventan).', 'Views and likes arrive once networks are connected and videos are published (never simulated).')}
        </div>
      </div>
      {s && (
        <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
          {tile(tr('Episodios', 'Episodes'), s.episodes)}
          {tile(tr('De prueba', 'Test'), s.demos)}
          {tile(tr('Publicados', 'Published'), s.published)}
          {tile(tr('QA medio', 'Avg QA'), s.avg_qa ?? '—', scoreColor(s.avg_qa))}
          {tile(tr('Auditores medio', 'Avg auditors'), s.avg_audit ?? '—', scoreColor(s.avg_audit))}
          {tile(tr('Tus estrellas', 'Your stars'), s.avg_stars != null ? `${s.avg_stars}★ (${s.rated})` : '—')}
          {tile(tr('Vistas', 'Views'), s.views)}
          {tile('Likes', s.likes)}
        </div>
      )}
      {niches.length > 0 && (
        <div className="card">
          <h4 style={{ marginTop: 0 }}>{tr('Nichos por resultado', 'Niches by result')}</h4>
          {niches.map((n) => (
            <div key={n.niche} style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 13, margin: '4px 0' }}>
              <span style={{ width: 260 }}>{n.niche}</span>
              <div style={{ flex: 1, height: 8, background: 'rgba(255,255,255,0.06)', borderRadius: 4 }}>
                <div style={{ width: `${Math.min(100, n.avg)}%`, height: 8, borderRadius: 4, background: scoreColor(n.avg) }} />
              </div>
              <b style={{ width: 70, textAlign: 'right' }}>
                {n.avg.toFixed(0)} · {n.n}
              </b>
            </div>
          ))}
        </div>
      )}
      <div className="card" style={{ overflowX: 'auto' }}>
        {!data ? (
          tr('Cargando...', 'Loading...')
        ) : data.episodes.length === 0 ? (
          <div>{tr('Todavía no hay episodios. Pulsa «Operar ahora» o inicia el Modo prueba.', 'No episodes yet. Press «Run now» or start the test mode.')}</div>
        ) : (
          <table style={{ width: '100%', fontSize: 12, borderCollapse: 'collapse' }}>
            <thead>
              <tr style={{ textAlign: 'left', color: 'var(--muted)' }}>
                <th>{tr('Episodio', 'Episode')}</th>
                <th>{tr('Nicho', 'Niche')}</th>
                <th>QA</th>
                <th>{tr('Auditores', 'Auditors')}</th>
                <th>★</th>
                <th>{tr('Vistas', 'Views')}</th>
                <th>Likes</th>
                <th>{tr('Estado', 'Status')}</th>
              </tr>
            </thead>
            <tbody>
              {data.episodes.map((e) => (
                <tr key={e.id} style={{ borderTop: '1px solid var(--border)' }}>
                  <td style={{ padding: '6px 4px 6px 0' }}>
                    {e.demo ? '🧪 ' : ''}
                    {e.title}
                    <div style={{ fontSize: 10, color: 'var(--muted)' }}>{new Date(e.created_at).toLocaleDateString()}</div>
                  </td>
                  <td>{e.niche}</td>
                  <td style={{ color: scoreColor(e.qa) }}>{e.qa != null ? e.qa.toFixed(0) : '—'}</td>
                  <td style={{ color: scoreColor(e.audit) }}>{e.audit != null ? e.audit.toFixed(0) : '—'}</td>
                  <td>{e.stars ? '★'.repeat(e.stars) : '—'}</td>
                  <td>{e.views || '—'}</td>
                  <td>{e.likes || '—'}</td>
                  <td>{e.demo ? tr('Prueba', 'Test') : e.published ? tr('Publicado', 'Published') : tr('Sin publicar', 'Not published')}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}
