import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';

export type SelectOption = {
  value: string;
  label: string;
};

export type SelectGroup = {
  label: string;
  options: SelectOption[];
};

type Props = {
  id?: string;
  label: string;
  value: string;
  groups?: SelectGroup[];
  options?: SelectOption[];
  onChange: (value: string) => void;
  /** Show a filter box (auto-enabled when there are many options) */
  searchable?: boolean;
};

type MenuPos = { top: number; left: number; minWidth: number };

export function SelectMenu({
  id,
  label,
  value,
  groups,
  options,
  onChange,
  searchable,
}: Props) {
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState<MenuPos | null>(null);
  const [filter, setFilter] = useState('');
  const rootRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const filterRef = useRef<HTMLInputElement>(null);
  const listId = useId();
  const triggerId = id ?? listId;

  const flat = groups?.flatMap((g) => g.options) ?? options ?? [];
  const selected = flat.find((o) => o.value === value)?.label ?? value;
  const showSearch = searchable ?? flat.length > 40;

  const filteredGroups = useMemo(() => {
    const q = filter.trim().toLowerCase();
    if (!groups) return null;
    if (!q) return groups;
    return groups
      .map((g) => ({
        ...g,
        options: g.options.filter(
          (o) => o.label.toLowerCase().includes(q) || o.value.toLowerCase().includes(q),
        ),
      }))
      .filter((g) => g.options.length > 0);
  }, [groups, filter]);

  const filteredOptions = useMemo(() => {
    if (groups) return null;
    const q = filter.trim().toLowerCase();
    if (!q) return options ?? [];
    return (options ?? []).filter(
      (o) => o.label.toLowerCase().includes(q) || o.value.toLowerCase().includes(q),
    );
  }, [groups, options, filter]);

  const updatePos = () => {
    const el = triggerRef.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    const width = Math.max(200, r.width + 72);
    let left = r.right - width;
    left = Math.max(8, Math.min(left, window.innerWidth - width - 8));
    let top = r.bottom + 8;
    const estimatedHeight = 360;
    if (top + estimatedHeight > window.innerHeight - 8) {
      top = Math.max(8, r.top - estimatedHeight - 8);
    }
    setPos({ top, left, minWidth: width });
  };

  useLayoutEffect(() => {
    if (!open) return;
    updatePos();
  }, [open]);

  useEffect(() => {
    if (!open) {
      setFilter('');
      return;
    }
    if (showSearch) {
      window.setTimeout(() => filterRef.current?.focus(), 0);
    }

    const onPointerDown = (e: MouseEvent) => {
      const t = e.target as Node;
      if (rootRef.current?.contains(t) || menuRef.current?.contains(t)) return;
      setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    const onReposition = () => updatePos();

    document.addEventListener('mousedown', onPointerDown);
    document.addEventListener('keydown', onKey);
    window.addEventListener('resize', onReposition);
    window.addEventListener('scroll', onReposition, true);
    return () => {
      document.removeEventListener('mousedown', onPointerDown);
      document.removeEventListener('keydown', onKey);
      window.removeEventListener('resize', onReposition);
      window.removeEventListener('scroll', onReposition, true);
    };
  }, [open, showSearch]);

  const renderOptions = () => {
    const g = filteredGroups;
    if (g) {
      if (g.length === 0) {
        return <div className="select-empty">No versions match</div>;
      }
      return g.map((group) => (
        <div className="select-group" key={group.label}>
          <div className="select-group-label">{group.label}</div>
          {group.options.map((opt) => (
            <button
              key={opt.value}
              type="button"
              role="option"
              aria-selected={opt.value === value}
              className={`select-option${opt.value === value ? ' selected' : ''}`}
              onClick={() => {
                onChange(opt.value);
                setOpen(false);
              }}
            >
              {opt.label}
            </button>
          ))}
        </div>
      ));
    }

    const opts = filteredOptions ?? [];
    if (opts.length === 0) {
      return <div className="select-empty">No matches</div>;
    }
    return opts.map((opt) => (
      <button
        key={opt.value}
        type="button"
        role="option"
        aria-selected={opt.value === value}
        className={`select-option${opt.value === value ? ' selected' : ''}`}
        onClick={() => {
          onChange(opt.value);
          setOpen(false);
        }}
      >
        {opt.label}
      </button>
    ));
  };

  return (
    <div className={`picker select-menu${open ? ' open' : ''}`} ref={rootRef}>
      <label htmlFor={triggerId}>{label}</label>
      <button
        type="button"
        id={triggerId}
        ref={triggerRef}
        className="select-trigger"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={listId}
        onClick={() => setOpen((v) => !v)}
      >
        <span>{selected}</span>
        <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" aria-hidden>
          <path d="M6 9l6 6 6-6" />
        </svg>
      </button>

      {open &&
        pos &&
        createPortal(
          <div
            className="select-dropdown select-dropdown-portal"
            role="listbox"
            id={listId}
            aria-label={label}
            ref={menuRef}
            style={{ top: pos.top, left: pos.left, minWidth: pos.minWidth }}
          >
            {showSearch && (
              <div className="select-search">
                <input
                  ref={filterRef}
                  value={filter}
                  onChange={(e) => setFilter(e.target.value)}
                  placeholder="Search versions…"
                  aria-label={`Search ${label}`}
                  onKeyDown={(e) => e.stopPropagation()}
                />
              </div>
            )}
            <div className="select-options-scroll">{renderOptions()}</div>
          </div>,
          document.body,
        )}
    </div>
  );
}
