import { useAgentStore } from "../lib/store";

export function HomePage() {
  const {
    config,
    busy,
    installOpenClaw,
    startDummy,
    stopService,
    openUi,
    updateOpenClaw,
    refreshState
  } = useAgentStore();

  return (
    <section>
      <h2>OpenClaw Status</h2>
      <div className="status-card">
        <p>Status: <strong>{config.status}</strong></p>
        <p>Install Path: {config.installedPath ?? "Not set"}</p>
        <p>Port: {config.port}</p>
        <p>Last Error: {config.lastError ?? "None"}</p>
      </div>
      <div className="actions">
        <button disabled={busy} onClick={() => void installOpenClaw()}>Install OpenClaw</button>
        <button disabled={busy} onClick={() => void startDummy()}>Start OpenClaw</button>
        <button disabled={busy} onClick={() => void stopService()}>Stop</button>
        <button disabled={busy} onClick={() => void openUi()}>Open UI</button>
        <button disabled={busy} onClick={() => void updateOpenClaw()}>Update OpenClaw</button>
        <button disabled={busy} onClick={() => void refreshState()}>Refresh</button>
      </div>
    </section>
  );
}
