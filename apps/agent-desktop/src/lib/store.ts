import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import type { AppConfig, LogLine, ModelProvider, OperationProgress } from "@agent-desktop/shared";

interface SaveModelArgs {
  provider: ModelProvider;
  model: string;
  apiKey?: string;
}

interface StoreState {
  config: AppConfig;
  logs: LogLine[];
  ollamaModels: string[];
  operationProgress: OperationProgress;
  busy: boolean;
  refreshState: () => Promise<void>;
  installOpenClaw: () => Promise<void>;
  updateOpenClaw: () => Promise<void>;
  startDummy: () => Promise<void>;
  stopService: () => Promise<void>;
  resetInstall: () => Promise<void>;
  openUi: () => Promise<void>;
  saveModelConfig: (args: SaveModelArgs) => Promise<void>;
  detectOllama: () => Promise<void>;
  pullOllamaModel: (model: string) => Promise<void>;
  clearLogs: () => void;
}

const defaultConfig: AppConfig = {
  installedPath: null,
  status: "not_installed",
  selectedModelProvider: "openai",
  selectedModel: "gpt-4o-mini",
  apiKeyRef: null,
  port: 3789,
  lastError: null
};

const defaultOperationProgress: OperationProgress = {
  active: false,
  operation: "idle",
  percent: 0,
  step: "",
  message: "",
  error: null
};

const sleep = (ms: number) => new Promise((resolve) => window.setTimeout(resolve, ms));

async function waitForOperationCompletion(
  operation: "install" | "update",
  setState: (updater: (state: StoreState) => Partial<StoreState>) => void
) {
  for (;;) {
    try {
      const progress = await invoke<OperationProgress>("get_operation_progress");
      setState(() => ({ operationProgress: progress }));
      if (!progress.active && progress.operation === operation) {
        break;
      }
    } catch {
      // Ignore polling errors during long-running operations.
    }
    await sleep(350);
  }
}

export const useAgentStore = create<StoreState>((set, get) => ({
  config: defaultConfig,
  logs: [],
  ollamaModels: [],
  operationProgress: defaultOperationProgress,
  busy: false,
  refreshState: async () => {
    try {
      const [config, logs] = await Promise.all([
        invoke<AppConfig>("get_config"),
        invoke<LogLine[]>("get_logs")
      ]);
      let operationProgress = defaultOperationProgress;
      try {
        operationProgress = await invoke<OperationProgress>("get_operation_progress");
      } catch {
        // Ignore if progress endpoint is temporarily unavailable.
      }
      set({ config, logs, operationProgress });
    } catch (err) {
      set((state) => ({
        config: { ...state.config, lastError: String(err) }
      }));
    }
  },
  installOpenClaw: async () => {
    set({ busy: true });
    try {
      await invoke("install_openclaw");
      await waitForOperationCompletion("install", (updater) => set((state) => updater(state)));
      await get().refreshState();
    } catch (err) {
      set((state) => ({
        config: { ...state.config, lastError: String(err) },
        operationProgress: {
          ...state.operationProgress,
          active: false,
          error: String(err)
        }
      }));
    } finally {
      try {
        const progress = await invoke<OperationProgress>("get_operation_progress");
        set({ operationProgress: progress });
      } catch {
        // Ignore final poll failure.
      }
      set({ busy: false });
    }
  },
  updateOpenClaw: async () => {
    set({ busy: true });
    try {
      await invoke("update_openclaw");
      await waitForOperationCompletion("update", (updater) => set((state) => updater(state)));
      await get().refreshState();
    } catch (err) {
      set((state) => ({
        config: { ...state.config, lastError: String(err) },
        operationProgress: {
          ...state.operationProgress,
          active: false,
          error: String(err)
        }
      }));
    } finally {
      try {
        const progress = await invoke<OperationProgress>("get_operation_progress");
        set({ operationProgress: progress });
      } catch {
        // Ignore final poll failure.
      }
      set({ busy: false });
    }
  },
  startDummy: async () => {
    set({ busy: true });
    try {
      await invoke("start_service");
      await get().refreshState();
    } catch (err) {
      set((state) => ({
        config: { ...state.config, lastError: String(err) }
      }));
    } finally {
      set({ busy: false });
    }
  },
  stopService: async () => {
    set({ busy: true });
    try {
      await invoke("stop_service");
      await get().refreshState();
    } catch (err) {
      set((state) => ({
        config: { ...state.config, lastError: String(err) }
      }));
    } finally {
      set({ busy: false });
    }
  },
  resetInstall: async () => {
    set({ busy: true });
    try {
      await invoke("reset_install");
      await get().refreshState();
    } catch (err) {
      set((state) => ({
        config: { ...state.config, lastError: String(err) }
      }));
    } finally {
      set({ busy: false });
    }
  },
  openUi: async () => {
    await invoke("open_ui");
  },
  saveModelConfig: async ({ provider, model, apiKey }) => {
    set({ busy: true });
    try {
      await invoke("save_model_config", { provider, model, apiKey });
      await get().refreshState();
    } catch (err) {
      set((state) => ({
        config: { ...state.config, lastError: String(err) }
      }));
    } finally {
      set({ busy: false });
    }
  },
  detectOllama: async () => {
    try {
      const models = await invoke<string[]>("detect_ollama_models");
      set({ ollamaModels: models });
    } catch (err) {
      set((state) => ({
        config: { ...state.config, lastError: String(err) }
      }));
    }
  },
  pullOllamaModel: async (model: string) => {
    set({ busy: true });
    try {
      await invoke("pull_ollama_model", { model });
      await get().detectOllama();
    } catch (err) {
      set((state) => ({
        config: { ...state.config, lastError: String(err) }
      }));
    } finally {
      set({ busy: false });
    }
  },
  clearLogs: () => set({ logs: [] })
}));

void useAgentStore.getState().refreshState();
