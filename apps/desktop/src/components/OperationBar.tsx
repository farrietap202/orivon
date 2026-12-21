import React, { useEffect, useState } from 'react';
import { apiGet, apiPost } from '../lib/api';

type Op = { running: boolean; stage: string; detail: string; started_at: string; title: string; last_result: string; last_finished_at: string; cancelled: boolean };
type Status = { operation: Op; emergency_stop: boolean; autonomy_enabled: boolean; waiting_reason?: string };

/** Always-visible bar: "Operando · etapa" while working, "Detener todo" / "Reanudar", last result. */
export function OperationBar({ lang, notify, onFinished }: { lang: 'es' | 'en'; notify: (msg: string, kind?: 'ok' | 'err' | 'info') => void; onFinished?: () => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [st, setSt] = useState<Status | null>(null);
  const [now, setNow] = useState(Date.now());
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let alive = true;
    let lastDone: string | null = null;
    const pull = async () => {
      try {
        const s = await apiGet<Status>('/api/v1/operation');
        if (!alive) return;
        setSt(s);
        // notify only when a run really finished (skipped daemon ticks keep the old timestamp)
        if (lastDone !== null && s.operation.last_finished_at && s.operation.last_finished_at !== lastDone) {
          const r = s.operation.last_result;
          notify(r || tr('Operación terminada', 'Operation finished'), /error|Detenido/i.test(r) ? 'err' : 'ok');
          onFinished?.();
        }
        lastDone = s.operation.last_finished_at || '';
      } catch {
        /* connection errors are shown elsewhere */
      }
    };
    pull();
    const a = window.setInterval(pull, 2000);
    const b = window.setInterval(() => setNow(Date.now()), 1000);
    return () => {
      alive = false;
      window.clearInterval(a);
      window.clearInterval(b);
    };
  }, []);

  async function call(path: string, ok: string) {
    setBusy(true);
    try {
      await apiPost(path, {});
      notify(ok, 'info');
      setSt(await apiGet<Status>('/api/v1/operation'));
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(false);
    }
  }

  if (!st) return null;
  const op = st.operation;
  const secs = op.running && op.started_at ? Math.max(0, Math.round((now - Date.parse(op.started_at)) / 1000)) : 0;
  const elapsed = `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')}`;
  const bar: React.CSSProperties = {
    display: 'flex',
    alignItems: 'center',
    gap: 10,
    flexWrap: 'wrap',
    padding: '8px 12px',
    borderRadius: 10,
    marginBottom: 12,
    fontSize: 13,
    border: '1px solid',
  };

  if (st.emergency_stop) {
    return (
      <div style={{ ...bar, background: 'rgba(127,29,29,.35)', borderColor: '#ef4444' }}>
        <b>⛔ {tr('Todo detenido', 'Everything stopped')}</b>
        <span style={{ color: 'var(--muted)' }}>{op.running ? tr('Terminando la operación en curso…', 'Finishing the current step…') : tr('Nada se produce ni se publica hasta que reanudes.', 'Nothing is produced or published until you resume.')}</span>
        <span style={{ flex: 1 }} />
        <button className="btn btn-primary" disabled={busy} onClick={() => call('/api/v1/operation/resume', tr('Operaciones reanudadas', 'Operations resumed'))}>
          ▶ {tr('Reanudar', 'Resume')}
        </button>
      </div>
    );
  }

  return (
    <div style={{ ...bar, background: op.running ? 'rgba(14,116,144,.25)' : 'rgba(15,23,42,.6)', borderColor: op.running ? '#22d3ee' : 'var(--border)' }}>
      {op.running ? (
        <>
          <span className="btn-spin" />
          <b>{tr('Operando', 'Operating')}</b>
          <span>
            · {op.stage}
            {op.detail ? ` — ${op.detail}` : ''}
          </span>
          {op.title && <span style={{ color: 'var(--muted)' }}>· «{op.title}»</span>}
          <span style={{ color: 'var(--muted)' }}>· {elapsed}</span>
        </>
      ) : (
        <>
          <b>{tr('En espera', 'Idle')}</b>
          {st.waiting_reason && <span style={{ color: '#fbbf24' }}>· {st.waiting_reason}</span>}
          {op.last_result && (
            <span style={{ color: 'var(--muted)' }}>
              · {tr('Último:', 'Last:')} {op.last_result}
            </span>
          )}
        </>
      )}
      <span style={{ flex: 1 }} />
      {!op.running && (
        <button className="btn btn-primary" disabled={busy} onClick={() => call('/api/v1/operation/run', tr('Operando: la empresa empezó a trabajar', 'Operating: the company started working'))}>
          ▶ {tr('Operar ahora', 'Operate now')}
        </button>
      )}
      <button
        className="btn"
        style={{ background: '#7f1d1d', borderColor: '#ef4444', color: '#fff' }}
        disabled={busy}
        onClick={() => call('/api/v1/operation/stop', tr('Deteniendo todo…', 'Stopping everything…'))}
      >
        ■ {tr('Detener todo', 'Stop everything')}
      </button>
    </div>
  );
}
