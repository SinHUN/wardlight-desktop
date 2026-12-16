import { DisclosureSummary } from './Disclosure';
import { t, useI18n } from '../i18n';
import { useState } from 'react';
import type { FunctionalMap as MapData } from '../types';

function mermaidLabel(text: string): string {
  return Array.from(text.replaceAll('\n', ' ')).map(char => /[\p{L}\p{N} .,'?!():/-]/u.test(char) ? char : `#${char.codePointAt(0)};`).join('');
}

export function FunctionalMap({ map, highlighted, emptyMessage }: { map: MapData; highlighted: string[]; emptyMessage?: string }) {
  useI18n();
  const [selected, setSelected] = useState<string | null>(null);
  const feature = map.features.find(item => item.id === selected);
  const related = map.relationships.filter(edge => edge.from === selected || edge.to === selected);
  const columns = Math.max(1, Math.min(3, map.features.length));
  const width = columns * 280 - 16;
  const height = Math.max(1, Math.ceil(map.features.length / columns)) * 120 - 24;
  const position = (id: string) => {
    const index = map.features.findIndex(item => item.id === id);
    return { x: 132 + (index % columns) * 280, y: 48 + Math.floor(index / columns) * 120 };
  };
  const aliases = new Map(map.features.map((item, index) => [item.id, `feature_${index}`]));
  const mermaid = ['flowchart LR', ...map.features.map(item => `  ${aliases.get(item.id)}["${mermaidLabel(item.label)}"]`), ...map.relationships.map(edge => `  ${aliases.get(edge.from)} -->|"${mermaidLabel(edge.label || 'then')}"| ${aliases.get(edge.to)}`)].join('\n');
  function download() {
    const url = URL.createObjectURL(new Blob([mermaid], { type: 'text/plain;charset=utf-8' }));
    const anchor = document.createElement('a'); anchor.href = url; anchor.download = 'wardlight-functional-map.mmd'; anchor.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  if (!map.features.length) return <><h1 className="map-title">{t('nav.map')}</h1><p className="empty-small">{emptyMessage ?? t('map.empty')}</p></>;
  return <section className="map-panel" aria-label={t('nav.map')}>
    <div className="section-heading"><h1 className="map-title">{t('nav.map')}</h1><button className="secondary compact" onClick={download}>{t('map.export')}</button></div>
    <div className="map-scroll"><svg viewBox={`0 0 ${width} ${height}`} style={{ maxWidth: width, minWidth: Math.min(width, 640) }} role="group" aria-label={t('map.connections')}>
      <defs><marker id="arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M 0 0 L 10 5 L 0 10 z" fill="currentColor" /></marker></defs>
      {map.relationships.map(edge => {
        const from = position(edge.from); const to = position(edge.to);
        const direction = to.x > from.x ? 1 : -1;
        const vertical = to.y > from.y ? 1 : -1;
        const d = from.y === to.y ? `M ${from.x + direction * 116} ${from.y} L ${to.x - direction * 120} ${to.y}` : `M ${from.x} ${from.y + vertical * 32} C ${from.x} ${from.y + vertical * 68}, ${to.x} ${to.y - vertical * 68}, ${to.x} ${to.y - vertical * 35}`;
        return <path key={`${edge.from}-${edge.to}`} className={`map-edge ${related.includes(edge) ? 'active' : ''}`} d={d} markerEnd="url(#arrow)"><title>{edge.label}</title></path>;
      })}
      {map.features.map(item => { const p = position(item.id); return <g key={item.id} className={`map-node ${selected === item.id ? 'selected' : ''} ${highlighted.includes(item.id) ? 'highlighted' : ''}`} role="button" tabIndex={0} aria-label={item.label} aria-pressed={selected === item.id} onClick={() => setSelected(item.id === selected ? null : item.id)} onKeyDown={event => { if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); setSelected(item.id === selected ? null : item.id); } }}>
        <title>{item.label}</title><rect x={p.x - 116} y={p.y - 32} width={232} height={64} rx={14} />
        <foreignObject x={p.x - 106} y={p.y - 26} width={212} height={52}><div className="node-label">{item.label}</div></foreignObject>
      </g>; })}
    </svg></div>
    {feature && <div className="map-detail"><h4>{feature.label}</h4><p>{feature.description}</p>{related.length > 0 && <ul>{related.map(edge => <li key={`${edge.from}-${edge.to}`}>{map.features.find(item => item.id === edge.from)?.label} → {map.features.find(item => item.id === edge.to)?.label}{edge.label && ` · ${edge.label}`}</li>)}</ul>}</div>}
    <details><DisclosureSummary>{t('map.list')}</DisclosureSummary><ul className="flow-list">{map.relationships.map(edge => <li key={`${edge.from}-${edge.to}`}>{map.features.find(item => item.id === edge.from)?.label} → {map.features.find(item => item.id === edge.to)?.label}{edge.label && ` · ${edge.label}`}</li>)}</ul></details>
  </section>;
}
