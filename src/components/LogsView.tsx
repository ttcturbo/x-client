import { useEffect, useMemo, useRef, useState } from 'react';
import {
  formatClock,
  isKillLogLine,
  loadAppearance,
  loadKillLogsFilter,
  saveKillLogsFilter,
} from '../appearance';

const ERRORS_ONLY_KEY = 'xclient.logs.errorsOnly';

/** Error lines plus the exception / stack-trace lines that follow them. */
function isErrorLogLine(line: LogEntry) {
  if (line.level === 'error') return true;
  const t = String(line.text || '');
  return (
    /\b(ERROR|FATAL|SEVERE)\b/.test(t) ||
    /\b[\w.$]*(Exception|Error)\b(:|$)/.test(t) ||
    /^\s*(at [\w.$<>]+\(|Caused by:|\.\.\. \d+ more)/.test(t) ||
    /\b(exit code|exited with code)\s*-?\d+/i.test(t)
  );
}

export type LogEntry = {
  id: string;
  time: string;
  level: 'info' | 'warn' | 'error' | 'debug' | string;
  text: string;
};

type Props = {
  gameRunning: boolean;
  crashed?: boolean;
  onDismissCrash?: () => void;
};

const MAX_RENDER_LINES = 1500;

function formatTime(iso: string) {
  try {
    return formatClock(new Date(iso), loadAppearance().militaryTime);
  } catch {
    return '';
  }
}

export function LogsView({ gameRunning, crashed = false, onDismissCrash }: Props) {
  const [lines, setLines] = useState<LogEntry[]>([]);
  const [autoScroll, setAutoScroll] = useState(true);
  const [killOnly, setKillOnly] = useState(() => loadKillLogsFilter());
  const [errorsOnly, setErrorsOnly] = useState(() => {
    try {
      return localStorage.getItem(ERRORS_ONLY_KEY) === '1' && !loadKillLogsFilter();
    } catch {
      return false;
    }
  });
  const [copied, setCopied] = useState(false);
  const scrollerRef = useRef<HTMLDivElement>(null);
  const pendingRef = useRef<LogEntry[]>([]);
  const flushTimer = useRef<number | null>(null);

  useEffect(() => {
    if (!window.xclient?.getLogs) return;

    void window.xclient.getLogs().then((existing) => {
      setLines(Array.isArray(existing) ? existing : []);
    });

    const flush = () => {
      flushTimer.current = null;
      const batch = pendingRef.current;
      if (!batch.length) return;
      pendingRef.current = [];
      setLines((prev) => {
        const next = prev.length ? prev.concat(batch) : batch.slice();
        return next.length > 8000 ? next.slice(-8000) : next;
      });
    };

    const unsubscribe = window.xclient.onGameLog?.((entry) => {
      if (entry === null) {
        pendingRef.current = [];
        setLines([]);
        return;
      }
      pendingRef.current.push(entry);
      if (flushTimer.current == null) {
        flushTimer.current = window.setTimeout(flush, 80);
      }
    });

    return () => {
      unsubscribe?.();
      if (flushTimer.current != null) window.clearTimeout(flushTimer.current);
    };
  }, []);

  const filteredLines = useMemo(() => {
    if (killOnly) return lines.filter((l) => isKillLogLine(l.text));
    if (errorsOnly) return lines.filter(isErrorLogLine);
    return lines;
  }, [lines, killOnly, errorsOnly]);

  const visibleLines = useMemo(
    () =>
      filteredLines.length > MAX_RENDER_LINES
        ? filteredLines.slice(-MAX_RENDER_LINES)
        : filteredLines,
    [filteredLines],
  );

  useEffect(() => {
    if (!autoScroll) return;
    const el = scrollerRef.current;
    if (!el) return;
    el.scrollTop = el.scrollHeight;
  }, [visibleLines, autoScroll]);

  useEffect(() => {
    if (!crashed) return;
    setAutoScroll(true);
    const el = scrollerRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [crashed, lines.length]);

  const handleClear = () => {
    void window.xclient?.clearLogs?.();
    setLines([]);
    onDismissCrash?.();
  };

  const handleCopy = async () => {
    try {
      // The main-process copy only knows the kill filter; copy errors from here.
      if (window.xclient?.copyLogs && !errorsOnly) {
        const result = await window.xclient.copyLogs({ killOnly });
        if (result?.ok) {
          setCopied(true);
          window.setTimeout(() => setCopied(false), 1600);
          return;
        }
      }
      const text = (killOnly || errorsOnly ? filteredLines : lines).map((l) => l.text).join('\n');
      await navigator.clipboard.writeText(text);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      /* ignore */
    }
  };

  const setKillFilter = (enabled: boolean) => {
    setKillOnly(enabled);
    saveKillLogsFilter(enabled);
    if (enabled) setErrorFilter(false);
  };

  const setErrorFilter = (enabled: boolean) => {
    setErrorsOnly(enabled);
    try {
      localStorage.setItem(ERRORS_ONLY_KEY, enabled ? '1' : '0');
    } catch {
      /* ignore */
    }
    if (enabled && killOnly) {
      setKillOnly(false);
      saveKillLogsFilter(false);
    }
  };

  const crashLines = useMemo(
    () => lines.filter((l) => /crash report|minecraft crashed/i.test(l.text)),
    [lines],
  );

  const killCount = useMemo(() => lines.filter((l) => isKillLogLine(l.text)).length, [lines]);

  return (
    <div className="logs-view">
      {crashed && (
        <div className="crash-banner" role="alert">
          <div>
            <strong>Minecraft crashed</strong>
            <p>
              Exit was unexpected. Scroll the log for the crash report
              {crashLines.length ? ' (report loaded)' : ' / latest.log tail'}.
            </p>
          </div>
          <button type="button" className="btn btn-ghost" onClick={() => onDismissCrash?.()}>
            Dismiss
          </button>
        </div>
      )}

      <div className="logs-toolbar">
        <div className="logs-toolbar-meta">
          <span className={`logs-live${gameRunning ? ' on' : ''}${crashed ? ' crash' : ''}`}>
            {gameRunning ? 'Live' : crashed ? 'Crashed' : 'Idle'}
          </span>
          <span>
            {killOnly
              ? `${filteredLines.length} kill line${filteredLines.length === 1 ? '' : 's'} (${killCount} matched)`
              : errorsOnly
                ? `${filteredLines.length} error line${filteredLines.length === 1 ? '' : 's'} of ${lines.length}`
                : `${lines.length} lines`}
            {visibleLines.length < filteredLines.length
              ? ` · showing last ${MAX_RENDER_LINES}`
              : ''}
          </span>
        </div>
        <div className="logs-toolbar-actions">
          <label className="logs-autoscroll">
            <input
              type="checkbox"
              checked={killOnly}
              onChange={(e) => setKillFilter(e.target.checked)}
            />
            Kill logs
          </label>
          <label className="logs-autoscroll">
            <input
              type="checkbox"
              checked={errorsOnly}
              onChange={(e) => setErrorFilter(e.target.checked)}
            />
            Errors only
          </label>
          <label className="logs-autoscroll">
            <input
              type="checkbox"
              checked={autoScroll}
              onChange={(e) => setAutoScroll(e.target.checked)}
            />
            Auto-scroll
          </label>
          <button type="button" className="btn btn-ghost" onClick={() => void handleCopy()}>
            {copied ? 'Copied' : 'Copy'}
          </button>
          <button type="button" className="btn btn-ghost" onClick={handleClear}>
            Clear
          </button>
        </div>
      </div>

      <div
        className="logs-console"
        ref={scrollerRef}
        onScroll={(e) => {
          const el = e.currentTarget;
          const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
          if (autoScroll !== atBottom) setAutoScroll(atBottom);
        }}
      >
        {lines.length === 0 ? (
          <div className="logs-empty">
            Minecraft logs will appear here when you hit Play. If the game crashes, the crash report
            is pasted here automatically.
          </div>
        ) : errorsOnly && filteredLines.length === 0 ? (
          <div className="logs-empty">No errors so far.</div>
        ) : killOnly && filteredLines.length === 0 ? (
          <div className="logs-empty">
            No kill / death lines matched yet. Looking for chat lines like &quot;was slain by&quot;,
            &quot;died&quot;, &quot;killed&quot;, and similar Minecraft death messages.
          </div>
        ) : (
          visibleLines.map((line) => (
            <div
              key={line.id}
              className={`log-line level-${line.level}${isKillLogLine(line.text) ? ' kill' : ''}`}
            >
              <span className="log-time">{formatTime(line.time)}</span>
              <span className="log-text">{line.text || ' '}</span>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
