import { useState } from 'react';
import { ChevronDown, ChevronRight, CloudDownload, LoaderCircle, Plus, Search } from 'lucide-react';
import { api, demoComponents, isTauri } from '../lib/api';
import type { MetadataComponent, MetadataGroups } from '../types';
import { InlineError } from './ui';

interface Props {
  groups: MetadataGroups;
  sourceOrgId: string;
  selected: MetadataComponent[];
  onChange: (components: MetadataComponent[]) => void;
}

export default function MetadataPicker({ groups, sourceOrgId, selected, onChange }: Props) {
  const [expanded, setExpanded] = useState<Set<string>>(new Set(['Apex']));
  const [loaded, setLoaded] = useState<Record<string, string[]>>({});
  const [loading, setLoading] = useState<string | null>(null);
  const [error, setError] = useState('');
  const [query, setQuery] = useState('');
  const [manualType, setManualType] = useState('ApexClass');
  const [manualName, setManualName] = useState('');
  const allTypes = Object.values(groups).flat();

  const namesFor = (type: string) => loaded[type] ?? (!isTauri ? demoComponents.filter((item) => item.type === type).map((item) => item.name) : []);
  const isSelected = (type: string, name: string) => selected.some((item) => item.type === type && item.name === name);
  const toggle = (type: string, name: string) => {
    onChange(isSelected(type, name) ? selected.filter((item) => !(item.type === type && item.name === name)) : [...selected, { type, name }]);
  };
  const load = async (type: string) => {
    if (!sourceOrgId) { setError('Choose a source org before browsing metadata.'); return; }
    setLoading(type); setError('');
    try { setLoaded((current) => ({ ...current, [type]: [] })); const names = await api.listMetadata(sourceOrgId, type); setLoaded((current) => ({ ...current, [type]: names })); }
    catch (reason) { setError(String(reason)); }
    finally { setLoading(null); }
  };
  const addManual = () => {
    const name = manualName.trim();
    if (!name) return;
    if (!isSelected(manualType, name)) onChange([...selected, { type: manualType, name }]);
    setManualName('');
  };

  return <div className="metadata-picker">
    <div className="picker-toolbar"><label className="search-field"><Search size={16} /><span className="sr-only">Filter metadata</span><input value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Filter components" /></label><span className="selection-count">{selected.length} selected</span></div>
    {error && <InlineError>{error}</InlineError>}
    <div className="metadata-groups">
      {Object.entries(groups).map(([group, types]) => {
        const isOpen = expanded.has(group);
        const visibleTypes = types.filter((type) => type.toLowerCase().includes(query.toLowerCase()) || namesFor(type).some((name) => name.toLowerCase().includes(query.toLowerCase())) || selected.some((item) => item.type === type));
        if (query && visibleTypes.length === 0) return null;
        return <section className="metadata-group" key={group}>
          <button className="metadata-group-heading" onClick={() => setExpanded((current) => { const next = new Set(current); if (next.has(group)) next.delete(group); else next.add(group); return next; })} aria-expanded={isOpen}>
            {isOpen ? <ChevronDown size={16} /> : <ChevronRight size={16} />}<span>{group}</span><span className="muted-count">{types.length}</span>
          </button>
          {isOpen && <div className="metadata-types">{(query ? visibleTypes : types).map((type) => <div className="metadata-type" key={type}>
            <div className="metadata-type-heading"><span>{type}</span><button className="text-button small" onClick={() => void load(type)} disabled={loading === type}>{loading === type ? <LoaderCircle className="spin" size={14} /> : <CloudDownload size={14} />}{loaded[type] ? 'Refresh' : 'Browse'}</button></div>
            {namesFor(type).filter((name) => name.toLowerCase().includes(query.toLowerCase())).map((name) => <label className="component-checkbox" key={name}><input type="checkbox" checked={isSelected(type, name)} onChange={() => toggle(type, name)} /><span>{name}</span></label>)}
            {loaded[type]?.length === 0 && <p className="subtle empty-line">No components returned by the org.</p>}
          </div>)}</div>}
        </section>;
      })}
    </div>
    <div className="manual-component"><span>Add by API name</span><div className="manual-row"><label><span className="sr-only">Metadata type</span><select value={manualType} onChange={(event) => setManualType(event.target.value)}>{allTypes.map((type) => <option key={type}>{type}</option>)}</select></label><label className="grow"><span className="sr-only">Component API name</span><input value={manualName} onChange={(event) => setManualName(event.target.value)} onKeyDown={(event) => { if (event.key === 'Enter') { event.preventDefault(); addManual(); } }} placeholder="e.g. BillingService" /></label><button className="button secondary" onClick={addManual} disabled={!manualName.trim()}><Plus size={16} />Add</button></div></div>
  </div>;
}
