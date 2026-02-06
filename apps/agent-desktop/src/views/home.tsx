import { useAgentStore } from "../lib/store";

export function HomePage() {
  const {
    config,
    busy,
    operationProgress,
    installOpenClaw,
    startDummy,
    stopService,
    resetInstall,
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
        {(operationProgress.active || operationProgress.percent > 0) ? (
          <div className="progress-wrap">
            <p>
              {operationProgress.operation.toUpperCase()} {operationProgress.percent}% -
              {" "}{operationProgress.message || operationProgress.step}
            </p>
            <div className="progress-track">
              <div
                className="progress-fill"
                style={{ width: `${Math.max(0, Math.min(100, operationProgress.percent))}%` }}
              />
            </div>
            {operationProgress.error ? <p className="error">{operationProgress.error}</p> : null}
          </div>
        ) : null}
      </div>
      <div className="actions">
        <button disabled={busy} onClick={() => void installOpenClaw()}>Install OpenClaw</button>
        <button disabled={busy} onClick={() => void startDummy()}>Start OpenClaw</button>
        <button disabled={busy} onClick={() => void stopService()}>Stop</button>
        <button disabled={busy} onClick={() => void resetInstall()}>Reset Install</button>
        <button disabled={busy} onClick={() => void openUi()}>Open UI</button>
        <button disabled={busy} onClick={() => void updateOpenClaw()}>Update OpenClaw</button>
        <button disabled={busy} onClick={() => void refreshState()}>Refresh</button>
        <button
          disabled={!config.installedPath}
          onClick={() => config.installedPath ? navigator.clipboard.writeText(config.installedPath) : undefined}
        >
          Copy Install Path
        </button>
      </div>
    </section>
  );
}
