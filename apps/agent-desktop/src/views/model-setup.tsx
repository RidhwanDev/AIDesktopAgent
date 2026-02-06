import { FormEvent, useMemo, useState } from "react";
import type { ModelProvider } from "@agent-desktop/shared";
import { useAgentStore } from "../lib/store";

const cloudModels: Record<Exclude<ModelProvider, "ollama">, string[]> = {
  openai: ["gpt-4o-mini", "gpt-4.1-mini"],
  anthropic: ["claude-3-5-haiku-latest", "claude-3-7-sonnet-latest"]
};

export function ModelSetupPage() {
  const { config, saveModelConfig, detectOllama, ollamaModels, pullOllamaModel, busy } = useAgentStore();
  const [provider, setProvider] = useState<ModelProvider>(config.selectedModelProvider);
  const [model, setModel] = useState(config.selectedModel);
  const [apiKey, setApiKey] = useState("");
  const [ollamaPull, setOllamaPull] = useState("llama3.2:3b");

  const isCloud = provider !== "ollama";
  const modelOptions = useMemo(() => {
    if (provider === "ollama") return ollamaModels;
    return cloudModels[provider];
  }, [provider, ollamaModels]);

  function onSubmit(e: FormEvent) {
    e.preventDefault();
    void saveModelConfig({ provider, model, apiKey: apiKey || undefined });
  }

  return (
    <section>
      <h2>Model Setup</h2>
      <form onSubmit={onSubmit} className="stack">
        <label>
          Provider
          <select value={provider} onChange={(e) => setProvider(e.target.value as ModelProvider)}>
            <option value="openai">OpenAI</option>
            <option value="anthropic">Anthropic</option>
            <option value="ollama">Ollama (Local)</option>
          </select>
        </label>

        {isCloud ? (
          <>
            <label>
              API Key
              <input
                type="password"
                value={apiKey}
                onChange={(e) => setApiKey(e.target.value)}
                placeholder="Paste API key"
              />
            </label>
            <label>
              Model
              <select value={model} onChange={(e) => setModel(e.target.value)}>
                {modelOptions.map((m) => <option key={m} value={m}>{m}</option>)}
              </select>
            </label>
          </>
        ) : (
          <>
            <p>Local Ollama setup.</p>
            <div className="actions">
              <button type="button" disabled={busy} onClick={() => void detectOllama()}>Detect Ollama</button>
              <input value={ollamaPull} onChange={(e) => setOllamaPull(e.target.value)} placeholder="model:tag" />
              <button type="button" disabled={busy} onClick={() => void pullOllamaModel(ollamaPull)}>Pull model</button>
            </div>
            <label>
              Model
              <select value={model} onChange={(e) => setModel(e.target.value)}>
                {modelOptions.map((m) => <option key={m} value={m}>{m}</option>)}
              </select>
            </label>
          </>
        )}
        <button disabled={busy} type="submit">Save Config</button>
      </form>
    </section>
  );
}
