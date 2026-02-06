import { useEffect, useMemo, useState } from "react";
import { useAgentStore } from "../lib/store";

export function LogDrawer() {
  const { logs, refreshState } = useAgentStore();
  const [open, setOpen] = useState(false);

  useEffect(() => {
    const timer = window.setInterval(() => {
      void refreshState();
    }, 1200);
    return () => window.clearInterval(timer);
  }, [refreshState]);

  const text = useMemo(
    () => logs.map((l) => `[${l.ts}] ${l.source}: ${l.line}`).join("\n"),
    [logs]
  );

  return (
    <div className={`log-drawer ${open ? "open" : ""}`}>
      <button className="log-drawer-handle" onClick={() => setOpen((v) => !v)}>
        {open ? "Hide Logs" : "Show Logs"} ({logs.length})
      </button>
      <div className="log-drawer-body">
        <pre>{text || "No logs yet"}</pre>
      </div>
    </div>
  );
}
