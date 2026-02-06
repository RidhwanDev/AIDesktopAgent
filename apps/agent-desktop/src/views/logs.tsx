import { useMemo } from "react";
import { useAgentStore } from "../lib/store";

export function LogsPage() {
  const { logs, clearLogs } = useAgentStore();
  const text = useMemo(() => logs.map((l) => `[${l.ts}] ${l.source}: ${l.line}`).join("\n"), [logs]);

  return (
    <section>
      <h2>Logs</h2>
      <div className="actions">
        <button onClick={() => navigator.clipboard.writeText(text)}>Copy</button>
        <button onClick={clearLogs}>Clear</button>
      </div>
      <pre className="logs">{text || "No logs yet"}</pre>
    </section>
  );
}
