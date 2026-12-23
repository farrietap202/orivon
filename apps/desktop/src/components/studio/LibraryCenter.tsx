import React, { useEffect, useRef, useState } from 'react';
import { apiGet } from '../../lib/api';
import { KnowledgeGraph, Library, LibraryGroup, LibraryNode, describeNode, injectGraphStyles } from '../../office/knowledgeGraph';

/** Full view of the knowledge library: drag, zoom, search and open each point. */
export function LibraryCenter({ lang }: { lang: 'es' | 'en' }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const cv = useRef<HTMLCanvasElement>(null);
  const graph = useRef<KnowledgeGraph | null>(null);
  const [lib, setLib] = useState<Library | null>(null);
  const [error, setError] = useState('');
  const [hidden, setHidden] = useState<Set<string>>(new Set());
  const [query, setQuery] = useState('');
  const [sel, setSel] = useState<{ n: LibraryNode; g?: LibraryGroup } | null>(null);
  useEffect(() => {
    injectGraphStyles();
    const g = new KnowledgeGraph(cv.current!);
    g.onOpen = (n, group) => setSel(n ? { n, g: group } : null);
    graph.current = g;
    const load = () => apiGet<Library>('/api/v1/library').then((l) => { setLib(l); setError(''); g.setData(l); }).catch((e) => setError(e.message || String(e)));
    load();
    const t = window.setInterval(load, 15000);
    return () => {
      window.clearInterval(t);
      g.destroy();
    };
  }, []);
  useEffect(() => graph.current?.setFilter(hidden, query), [hidden, query]);
  const toggle = (id: string) => {
    const h = new Set(hidden);
    if (!h.delete(id)) h.add(id);
    setHidden(h);
  };
  return (
    <div className="lib">
      <div className="lib-bar">
        <h2 style={{ margin: 0 }}>{tr('Biblioteca de conocimiento', 'Knowledge library')}</h2>
        <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder={tr('Buscar en lo aprendido', 'Search')} />
        <button className="btn" onClick={() => graph.current?.fit()}>{tr('Centrar', 'Centre')}</button>
      </div>
      <div className="lib-groups">
        {lib?.groups.map((g) => {
          const n = lib.nodes.filter((x) => x.group === g.id).length;
          return n ? <button key={g.id} className={hidden.has(g.id) ? 'off' : ''} aria-pressed={!hidden.has(g.id)} onClick={() => toggle(g.id)}><i style={{ background: g.color }} />{g.name} {n}</button> : null;
        })}
      </div>
      <div className="lib-main">
        <div className="lib-map"><canvas ref={cv} />{error && <div className="cal-note">{error}</div>}</div>
        <aside className="lib-side">
          {sel ? <div className="kg-detail" dangerouslySetInnerHTML={{ __html: describeNode(sel.n, sel.g) }} /> : <div className="kg-detail"><h4>{tr('Todo lo que sabe tu empresa', 'Everything your company knows')}</h4><p>{tr('Arrastra los puntos, acerca con la rueda o con dos dedos, y toca uno para leer qué es y de dónde salió. Los que laten son de las últimas 24 horas.', 'Drag points, zoom with the wheel or two fingers, tap one to read it. Pulsing points are from the last 24 hours.')}</p></div>}
        </aside>
      </div>
    </div>
  );
}
