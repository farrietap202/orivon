import React, { useEffect, useState } from 'react';
import { apiGet, apiPost } from '../lib/api';

type Revision = { rev: number; status: string; rules: string[]; targets: Record<string, number>; rationale: string; runs: number; avg_score: number | null };
type Rule = { id: string; rule: string; origin: string; active: boolean; result: string; outcome: string };

/** Real experiments of the company: skill versions competing and rules proven or discarded. */
export function EvolutionCenter({ lang, notify }: { lang: 'es' | 'en'; notify: (msg: string, kind?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [skills, setSkills] = useState<{ id: string; name: string; revs: Revision[] }[]>([]);
  const [rules, setRules] = useState<Rule[]>([]);
  const [busy, setBusy] = useState(false);
  const [loaded, setLoaded] = useState(false);

  async function load() {
    try {
      const s = await apiGet<{ skills: { id: string; name: string; drives_format: boolean }[] }>('/api/v1/skills');
      const list = await Promise.all(
        s.skills.filter((k) => k.drives_format).map(async (k) => ({ id: k.id, name: k.name, revs: (await apiGet<{ revisions: Revision[] }>(`/api/v1/skills/${k.id}/revisions`)).revisions }))
      );
      setSkills(list);
      const k = await apiGet<{ playbook: Rule[] }>('/api/v1/knowledge');
      setRules(k.playbook.filter((r) => r.result));
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setLoaded(true);
    }
  }
  useEffect(() => {
    load();
  }, []);

  async function evaluate() {
    setBusy(true);
    try {
      const r = await apiPost<{ notes: string[] }>('/api/v1/evolution', {});
      notify(r.notes.length ? r.notes.join(' · ') : tr('Nada nuevo que decidir: faltan videos auditados para comparar', 'Nothing to decide yet: more audited videos are needed'), r.notes.length ? 'ok' : 'info');
      await load();
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(false);
    }
  }
  const STATE: Record<string, [string, string]> = {
    champion: [tr('vigente', 'current'), '#22c55e'],
    candidate: [tr('compitiendo', 'competing'), '#f59e0b'],
    retired: [tr('superada', 'beaten'), 'var(--muted)'],
  };
  return (
    <div className="grid" style={{ gap: 14 }}>
      <div className="card">
        <h2 style={{ marginTop: 0 }}>🧪 {tr('Laboratorio de evolución', 'Evolution lab')}</h2>
        <div style={{ fontSize: 13, color: 'var(--muted)', maxWidth: 740 }}>
          {tr(
            'Cada mejora se pone a prueba contra lo que ya funciona, con notas de videos reales. En el Modo prueba, la skill propone una versión nueva que compite 3 rondas con la vigente; las reglas de los auditores se comprueban a los 4 videos. Lo que no mejora se descarta.',
            'Every improvement is tested against what already works, with marks from real videos. In Test mode the skill proposes a new version that competes 3 rounds with the current one; auditor rules are checked after 4 videos. What does not improve is dropped.'
          )}
        </div>
        <button className="btn btn-primary" style={{ marginTop: 10 }} disabled={busy} onClick={evaluate}>
          {busy && <span className="btn-spin" />}
          {tr('Leer mis comentarios y evaluar ahora', 'Read my comments and evaluate now')}
        </button>
      </div>
      {skills.map((s) => (
        <div className="card" key={s.id}>
          <h3 style={{ marginTop: 0 }}>«{s.name}»</h3>
          {s.revs.length <= 1 ? (
            <div style={{ fontSize: 13, color: 'var(--muted)' }}>{tr('Solo existe la versión original. Enciende el Modo prueba para que proponga mejoras.', 'Only the original version exists. Start Test mode so it proposes improvements.')}</div>
          ) : (
            s.revs.map((r) => (
              <div key={r.rev} style={{ padding: '7px 0', borderTop: '1px solid var(--border)', fontSize: 13 }}>
                <b>{r.rev === 0 ? tr('original', 'original') : `r${r.rev}`}</b> <span style={{ color: (STATE[r.status] || ['', ''])[1] }}>{(STATE[r.status] || [r.status])[0]}</span> · {r.runs} {tr('rondas', 'rounds')} · {tr('nota', 'mark')}{' '}
                <b>{r.avg_score != null ? r.avg_score.toFixed(0) : '—'}</b>
                {r.rationale && <div style={{ fontSize: 12, color: 'var(--muted)' }}>{r.rationale}</div>}
              </div>
            ))
          )}
        </div>
      ))}
      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Reglas ya comprobadas', 'Rules already checked')}</h3>
        {loaded && rules.length === 0 && <div style={{ fontSize: 13, color: 'var(--muted)' }}>{tr('Todavía ninguna: cada regla necesita 4 videos para comprobarse.', 'None yet: each rule needs 4 videos to be checked.')}</div>}
        {rules.map((r) => (
          <div key={r.id} style={{ padding: '6px 0', borderTop: '1px solid var(--border)', fontSize: 13 }}>
            <span style={{ color: r.result === 'funciona' ? '#22c55e' : '#ef4444' }}>{r.result === 'funciona' ? '✓' : '✗'}</span> {r.rule} <span style={{ color: 'var(--muted)', fontSize: 12 }}>({r.outcome})</span>
          </div>
        ))}
      </div>
    </div>
  );
}
