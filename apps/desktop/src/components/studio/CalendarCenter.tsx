import React, { useEffect, useMemo, useState } from 'react';
import { apiGet, apiPost, mediaUrl } from '../../lib/api';
import { scoreColor } from '../EpisodeCard';
import { NichePicker } from './NichePicker';

export type Notify = (msg: string, kind?: 'ok' | 'err' | 'info') => void;
type Post = { id: string; platform: string; status: string; at: string; url: string; note: string };
export type Slot = {
  id: string; track: 'redes' | 'youtube'; time: string; kind: 'video' | 'novela'; skill: string; title: string; idea: string; status: string; project_id: string;
  chapter: number; note: string; posts: Post[]; qa: number | null; stars: number | null; secs: number; can_remove: boolean;
};
type Day = { day: string; label: string; today: boolean; items: Slot[] };
export type PlanConfig = {
  enabled: boolean; per_day: number; social_hours: string[]; youtube_hours: string[]; youtube_minutes: number; novels: boolean; novel_per_day: number; novel_minutes: number; novel_idea: string; niche: string;
};
type Week = { id: string; status: string; total: number; ready: number; report: any };
type Plan = {
  from: string; today: string; days: Day[]; removed: { day: string; title: string; track: string; note: string }[]; weeks: Week[]; config: PlanConfig; waiting: string | null;
  operation: { running: boolean; stage: string; detail: string; title: string }; emergency: boolean; autonomy: boolean; networks: { platform: string; connected: boolean }[];
};

const NET: Record<string, string> = { youtube: 'YouTube', tiktok: 'TikTok', instagram: 'Instagram', facebook: 'Facebook' };
const STATUS: Record<string, [string, string, string]> = {
  idea: ['Por hacer', 'To do', '#64748b'],
  produciendo: ['Haciéndose', 'In progress', '#38bdf8'],
  listo: ['Listo', 'Ready', '#22c55e'],
  publicado: ['Publicado', 'Published', '#a78bfa'],
  fallido: ['Con fallas', 'Failed', '#ef4444'],
  vencido: ['No se hizo', 'Missed', '#94a3b8'],
};
const POST_ES: Record<string, string> = {
  queued: 'programado', scheduled_external: 'en el calendario de la red', awaiting_approval: 'espera tu aprobación', publishing: 'subiendo', processing: 'procesando',
  published: 'publicado', sent_to_inbox: 'en tu bandeja de TikTok', failed: 'falló', draft_ready: 'borrador',
};

const addDays = (day: string, n: number) => {
  const d = new Date(day + 'T12:00:00');
  d.setDate(d.getDate() + n);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
};
const mmss = (s: number) => `${Math.floor(s / 60)}:${String(Math.round(s % 60)).padStart(2, '0')}`;

/** The week of the channel: what goes out each day on every network, and what the owner changes in it. */
export function CalendarCenter({ lang, notify }: { lang: 'es' | 'en'; notify: Notify }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [plan, setPlan] = useState<Plan | null>(null);
  const [from, setFrom] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [settings, setSettings] = useState(false);
  const [error, setError] = useState('');

  async function load(f = from) {
    try {
      setPlan(await apiGet<Plan>(`/api/v1/plan?days=7${f ? `&from=${f}` : ''}`));
      setError('');
    } catch (e: any) {
      setError(e.message || String(e));
    }
  }
  useEffect(() => {
    load(from);
    const t = window.setInterval(() => load(from), 5000);
    return () => window.clearInterval(t);
  }, [from]);

  async function act(id: string, fn: () => Promise<unknown>, ok?: string) {
    setBusy(id);
    try {
      await fn();
      if (ok) notify(ok, 'ok');
      await load();
      return true;
    } catch (e: any) {
      notify(e.message || String(e), 'err');
      return false;
    } finally {
      setBusy(null);
    }
  }
  const save = (patch: Partial<PlanConfig>, ok?: string) => act('config', () => apiPost('/api/v1/plan/config', patch), ok ?? tr('Guardado', 'Saved'));

  const slot = useMemo(() => {
    for (const d of plan?.days ?? []) for (const s of d.items) if (s.id === open) return { s, d };
    return null;
  }, [plan, open]);

  if (!plan) return <div className="card">{error || tr('Abriendo el calendario…', 'Opening the calendar…')}</div>;
  const c = plan.config;
  const all = plan.days.flatMap((d) => d.items);
  const ready = all.filter((s) => s.status === 'listo' || s.status === 'publicado').length;
  const off = plan.networks.filter((n) => !n.connected).map((n) => NET[n.platform] || n.platform);
  const paused = plan.emergency || !plan.autonomy || !c.enabled;
  const report = plan.weeks.find((w) => w.status === 'analizada');

  return (
    <div className="grid cal" style={{ gap: 14 }}>
      <div className="card">
        <div className="cal-head">
          <div style={{ flex: 1, minWidth: 220 }}>
            <h2 style={{ margin: 0 }}>{tr('Calendario', 'Calendar')}</h2>
            <div className="cal-sub">
              {paused
                ? plan.emergency
                  ? tr('Todo está detenido: pulsa Reanudar para que el equipo siga.', 'Everything is stopped: press Resume.')
                  : tr('El equipo está en pausa.', 'The team is paused.')
                : plan.operation.running
                  ? <><span className="btn-spin" /> {plan.operation.stage}{plan.operation.detail ? ` · ${plan.operation.detail}` : ''}</>
                  : plan.waiting || tr('El equipo sigue solo con el próximo video.', 'The team goes on with the next video by itself.')}
            </div>
          </div>
          <button className={`btn ${c.enabled && plan.autonomy ? '' : 'btn-primary'}`} disabled={busy !== null}
            onClick={() => act('auto', async () => {
              const on = !(c.enabled && plan.autonomy);
              await apiPost('/api/v1/plan/config', { enabled: on });
              if (on) await apiPost('/api/v1/autonomy/toggle', { enabled: true });
            }, c.enabled && plan.autonomy ? tr('El calendario quedó en pausa', 'Calendar paused') : tr('El equipo trabaja solo', 'The team works by itself'))}>
            {c.enabled && plan.autonomy ? tr('Pausar', 'Pause') : tr('Trabajar solo', 'Work by itself')}
          </button>
          <button className="btn" onClick={() => setSettings(!settings)}>{settings ? tr('Cerrar ajustes', 'Close settings') : tr('Ajustes', 'Settings')}</button>
        </div>

        <div className="cal-switches">
          <label className={`cal-switch ${c.novels ? 'on' : ''}`}>
            <input type="checkbox" checked={c.novels} disabled={busy !== null} onChange={(e) => save({ novels: e.target.checked }, e.target.checked ? tr('Novelas activadas: saldrán en YouTube', 'Novels on: they go to YouTube') : tr('Novelas desactivadas: YouTube tendrá solo videos', 'Novels off'))} />
            <span><b>{tr('Novelas', 'Novels')}</b><small>{c.novels ? tr(`${c.novel_per_day} capítulo al día en YouTube`, `${c.novel_per_day} chapter a day on YouTube`) : tr('Desactivadas', 'Off')}</small></span>
          </label>
          <NichePicker lang={lang} notify={notify} value={c.niche} onChange={() => load()} />
        </div>

        {settings && <Settings c={c} tr={tr} save={save} busy={busy !== null} />}
        {off.length > 0 && <div className="cal-note">{tr(`Sin conectar: ${off.join(', ')}. Los videos se hacen y quedan programados; empiezan a salir cuando conectes cada red en Publicación.`, `Not connected: ${off.join(', ')}. Videos are made and queued; they go out once each network is connected.`)}</div>}
      </div>

      <div className="cal-nav">
        <button className="btn" onClick={() => setFrom(addDays(plan.from, -7))} aria-label={tr('Semana anterior', 'Previous week')}>‹</button>
        <b>{plan.days[0].label.replace(/^\S+ /, '')} – {plan.days[6].label.replace(/^\S+ /, '')}</b>
        <button className="btn" onClick={() => setFrom(addDays(plan.from, 7))} aria-label={tr('Semana siguiente', 'Next week')}>›</button>
        {plan.from !== plan.today && <button className="btn" onClick={() => setFrom(null)}>{tr('Hoy', 'Today')}</button>}
        {all.length > 0 && <span className="cal-sub" style={{ marginLeft: 'auto' }}>{tr(`${ready} de ${all.length} videos listos`, `${ready} of ${all.length} ready`)}</span>}
      </div>

      {all.length === 0 && <div className="card cal-empty">{tr('Todavía no hay videos en estos días. Cuando el equipo termine la semana actual, planea la siguiente con lo que aprendió.', 'Nothing planned for these days yet.')}</div>}
      {all.length > 0 && (
        <div className="cal-week">
          {plan.days.map((d) => (
            <section key={d.day} className={`cal-day ${d.today ? 'today' : ''}`}>
              <header>{d.label.split(' ')[0]} <b>{d.label.split(' ')[1]}</b>{d.today && <i>{tr('hoy', 'today')}</i>}</header>
              {(['redes', 'youtube'] as const).map((track) => {
                const items = d.items.filter((s) => s.track === track);
                return items.length ? (
                  <div key={track} className="cal-track">
                    <span className="cal-track-name">{track === 'youtube' ? 'YouTube' : 'TikTok · Instagram · Facebook'}</span>
                    {items.map((s) => <Item key={s.id} s={s} lang={lang} active={open === s.id} onClick={() => setOpen(open === s.id ? null : s.id)} />)}
                  </div>
                ) : null;
              })}
              {d.items.length === 0 && <div className="cal-sub" style={{ padding: 6 }}>—</div>}
            </section>
          ))}
        </div>
      )}

      {plan.removed.length > 0 && (
        <details className="card">
          <summary>{tr(`Quitados estos días (${plan.removed.length})`, `Removed (${plan.removed.length})`)}</summary>
          {plan.removed.map((r, i) => <div key={i} className="cal-sub" style={{ marginTop: 6 }}><s>{r.title}</s> · {r.day} · {r.note}</div>)}
        </details>
      )}

      {report && <WeekReport w={report} tr={tr} />}

      {slot && <Detail key={slot.s.id} s={slot.s} day={slot.d.label} lang={lang} notify={notify} busy={busy !== null} onClose={() => setOpen(null)}
        onRemove={async (reason) => {
          if (await act('remove', () => apiPost(`/api/v1/plan/slot/${slot.s.id}/remove`, { reason }), tr('Quitado. El equipo hará otro para ese lugar.', 'Removed. The team will make another one.'))) setOpen(null);
        }}
        onEdit={(title, idea) => act('edit', () => apiPost(`/api/v1/plan/slot/${slot.s.id}/edit`, { title, idea }), tr('El equipo hará ese video', 'The team will make that video'))}
        onRated={() => load()} />}
    </div>
  );
}

function Item({ s, lang, active, onClick }: { s: Slot; lang: 'es' | 'en'; active: boolean; onClick: () => void }) {
  const st = STATUS[s.status] || STATUS.idea;
  return (
    <button className={`cal-item ${active ? 'on' : ''}`} style={{ ['--st' as any]: st[2] }} onClick={onClick}>
      {s.project_id && s.status !== 'produciendo' && <img loading="lazy" src={mediaUrl(s.project_id, 'thumbnail')} alt="" onError={(e) => ((e.target as HTMLElement).style.display = 'none')} />}
      <span className="cal-line"><b>{s.time}</b><i>{s.status === 'produciendo' && <span className="btn-spin" />}{lang === 'es' ? st[0] : st[1]}</i></span>
      <span className="cal-title">{s.title || (lang === 'es' ? 'El equipo está pensando la idea' : 'Thinking of an idea')}</span>
      <span className="cal-meta">{s.kind === 'novela' ? (lang === 'es' ? 'Novela' : 'Novel') : s.secs ? mmss(s.secs) : ''}{s.qa != null && <em style={{ color: scoreColor(s.qa) }}>{s.qa.toFixed(0)}</em>}{s.stars ? <em style={{ color: '#fbbf24' }}>{s.stars}★</em> : null}</span>
    </button>
  );
}

function Detail({ s, day, lang, notify, busy, onClose, onRemove, onEdit, onRated }: {
  s: Slot; day: string; lang: 'es' | 'en'; notify: Notify; busy: boolean; onClose: () => void; onRemove: (reason: string) => void; onEdit: (title: string, idea: string) => void; onRated: () => void;
}) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [asking, setAsking] = useState(false);
  const [reason, setReason] = useState('');
  const [title, setTitle] = useState(s.title);
  const [idea, setIdea] = useState(s.idea);
  const [note, setNote] = useState('');
  const [stars, setStars] = useState(s.stars ?? 0);
  const made = !!s.project_id && s.status !== 'produciendo';
  const editable = s.status === 'idea' && s.kind === 'video';
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && onClose();
    window.addEventListener('keydown', esc);
    return () => window.removeEventListener('keydown', esc);
  }, []);
  async function rate(n: number) {
    setStars(n);
    try {
      await apiPost(`/api/v1/episodes/${s.project_id}/rate`, { stars: n, note });
      notify(tr('Guardado: la IA lo tendrá en cuenta', 'Saved: the AI will use it'), 'ok');
      onRated();
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    }
  }
  return (
    <div className="cal-sheet" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div className="cal-box" role="dialog" aria-label={s.title}>
        <div className="cal-head">
          <div style={{ flex: 1 }}>
            <div className="cal-sub">{day} · {s.time} · {s.track === 'youtube' ? 'YouTube' : 'TikTok, Instagram, Facebook'}</div>
            <h3 style={{ margin: '2px 0 0' }}>{s.title || tr('Sin idea todavía', 'No idea yet')}</h3>
          </div>
          <button className="btn" onClick={onClose} aria-label={tr('Cerrar', 'Close')}>✕</button>
        </div>
        {made && <video className={s.track === 'youtube' ? 'wide' : ''} src={mediaUrl(s.project_id, 'video')} poster={mediaUrl(s.project_id, 'thumbnail')} controls preload="none" playsInline />}
        {editable ? (
          <>
            <label className="cal-field">{tr('Tema', 'Topic')}<input value={title} onChange={(e) => setTitle(e.target.value)} placeholder={tr('Escribe el tema que quieras', 'Write the topic you want')} /></label>
            <label className="cal-field">{tr('Idea', 'Idea')}<textarea rows={3} value={idea} onChange={(e) => setIdea(e.target.value)} /></label>
            {(title !== s.title || idea !== s.idea) && <button className="btn btn-primary" disabled={busy || title.trim().length < 4} onClick={() => onEdit(title, idea)}>{tr('Guardar tema', 'Save topic')}</button>}
          </>
        ) : (
          s.idea && <p style={{ margin: 0, fontSize: 13 }}>{s.idea}</p>
        )}
        {s.note && <div className="cal-sub">{s.note}</div>}
        {s.posts.length > 0 && (
          <div className="cal-posts">
            {s.posts.map((p) => (
              <div key={p.id}><b>{NET[p.platform] || p.platform}</b><span>{lang === 'es' ? POST_ES[p.status] || p.status : p.status}</span>{p.url && <a href={p.url} target="_blank" rel="noreferrer">{tr('ver', 'open')}</a>}{p.status === 'failed' && p.note && <small>{p.note}</small>}</div>
            ))}
          </div>
        )}
        {made && (
          <div>
            <div style={{ display: 'flex', gap: 4, alignItems: 'center' }}>
              <span style={{ fontSize: 13 }}>{tr('Tu nota', 'Your rating')}</span>
              {[1, 2, 3, 4, 5].map((n) => <button key={n} className="cal-star" style={{ color: n <= stars ? '#fbbf24' : 'var(--muted)' }} aria-label={`${n}`} onClick={() => rate(n)}>★</button>)}
            </div>
            <input value={note} onChange={(e) => setNote(e.target.value)} placeholder={tr('Qué mejorarías (escribe y toca las estrellas)', 'What would you improve? (type, then tap the stars)')} />
          </div>
        )}
        {s.can_remove && (asking ? (
          <div className="cal-ask">
            <b>{tr('¿Quitar este video?', 'Remove this video?')}</b>
            <span className="cal-sub">{s.kind === 'novela' ? tr('El equipo volverá a hacer este capítulo de otra forma.', 'The team will redo this chapter.') : tr('Se cancela en todas las redes y el equipo hará otro para ese lugar.', 'It is cancelled on every network and the team makes another one.')}</span>
            <input value={reason} onChange={(e) => setReason(e.target.value)} placeholder={tr('Por qué (opcional, ayuda a la IA)', 'Why (optional, helps the AI)')} />
            <div style={{ display: 'flex', gap: 8 }}>
              <button className="btn btn-danger" disabled={busy} onClick={() => onRemove(reason)}>{tr('Sí, quitar', 'Yes, remove')}</button>
              <button className="btn" onClick={() => setAsking(false)}>{tr('No', 'No')}</button>
            </div>
          </div>
        ) : (
          <button className="btn" style={{ alignSelf: 'flex-start' }} onClick={() => setAsking(true)}>{tr('Quitar del calendario', 'Remove from calendar')}</button>
        ))}
      </div>
    </div>
  );
}

function Settings({ c, tr, save, busy }: { c: PlanConfig; tr: (es: string, en: string) => string; save: (p: Partial<PlanConfig>) => void; busy: boolean }) {
  const [d, setD] = useState(c);
  const set = (p: Partial<PlanConfig>) => setD({ ...d, ...p });
  const hours = (k: 'social_hours' | 'youtube_hours') => (
    <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
      {Array.from({ length: d.per_day }, (_, i) => (
        <input key={i} type="time" style={{ width: 110 }} value={d[k][i] || '12:00'} onChange={(e) => { const h = [...d[k]]; while (h.length < d.per_day) h.push('12:00'); h[i] = e.target.value; set({ [k]: h } as any); }} />
      ))}
    </div>
  );
  return (
    <div className="cal-settings">
      <label className="cal-field">{tr('Videos al día en cada red', 'Videos a day on each network')}<input type="number" min={1} max={6} value={d.per_day} onChange={(e) => set({ per_day: Math.max(1, Math.min(6, +e.target.value || 1)) })} /></label>
      <label className="cal-field">{tr('Minutos de los videos de YouTube', 'Length of YouTube videos (min)')}<input type="number" min={3} max={11} step={1} value={d.youtube_minutes} onChange={(e) => set({ youtube_minutes: +e.target.value })} /><small>{tr('Desde 8 minutos YouTube permite anuncios en medio.', 'From 8 minutes YouTube allows mid-roll ads.')}</small></label>
      <label className="cal-field">{tr('Capítulos de novela al día', 'Novel chapters a day')}<input type="number" min={1} max={d.per_day} value={d.novel_per_day} onChange={(e) => set({ novel_per_day: Math.max(1, +e.target.value || 1) })} /></label>
      <label className="cal-field">{tr('Minutos por capítulo', 'Minutes per chapter')}<input type="number" min={4} max={11} value={d.novel_minutes} onChange={(e) => set({ novel_minutes: +e.target.value })} /></label>
      <div className="cal-field">{tr('Horas en TikTok, Instagram y Facebook', 'Hours on TikTok, Instagram and Facebook')}{hours('social_hours')}</div>
      <div className="cal-field">{tr('Horas en YouTube', 'Hours on YouTube')}{hours('youtube_hours')}</div>
      <button className="btn btn-primary" disabled={busy} onClick={() => save({ per_day: d.per_day, youtube_minutes: d.youtube_minutes, novel_per_day: d.novel_per_day, novel_minutes: d.novel_minutes, social_hours: d.social_hours.slice(0, d.per_day), youtube_hours: d.youtube_hours.slice(0, d.per_day) })}>{tr('Guardar ajustes', 'Save settings')}</button>
    </div>
  );
}

function WeekReport({ w, tr }: { w: Week; tr: (es: string, en: string) => string }) {
  const r = w.report || {};
  const list = (k: string) => (Array.isArray(r[k]) ? (r[k] as string[]) : []);
  return (
    <details className="card" open>
      <summary><b>{tr('Lo que el equipo aprendió de la última semana', 'What the team learned last week')}</b></summary>
      <p style={{ fontSize: 13 }}>{r.resumen}</p>
      <div className="grid grid-3" style={{ fontSize: 13 }}>
        {([['aciertos', 'Funcionó', 'Worked'], ['errores', 'Falló', 'Failed'], ['cambios', 'Cambia desde ahora', 'Changes from now on']] as const).map(([k, es, en]) => (
          <div key={k}><b>{tr(es, en)}</b><ul style={{ margin: '4px 0', paddingLeft: 18 }}>{list(k).map((x, i) => <li key={i}>{x}</li>)}</ul></div>
        ))}
      </div>
      {r.calidad != null && <div className="cal-sub">{tr('Calidad media', 'Average quality')}: {r.calidad}/100 · {r.videos} videos</div>}
    </details>
  );
}
