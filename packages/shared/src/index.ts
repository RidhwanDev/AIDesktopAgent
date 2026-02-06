export type OpenClawStatus = "not_installed" | "installed" | "running" | "error";

export type ModelProvider = "openai" | "anthropic" | "ollama";

export interface AppConfig {
  installedPath: string | null;
  status: OpenClawStatus;
  selectedModelProvider: ModelProvider;
  selectedModel: string;
  apiKeyRef: string | null;
  port: number;
  lastError: string | null;
}

export interface LogLine {
  ts: string;
  source: "stdout" | "stderr" | "system";
  line: string;
}

export interface InstallStepResult {
  step: string;
  ok: boolean;
  message: string;
}

export interface OperationProgress {
  active: boolean;
  operation: "install" | "update" | "idle";
  percent: number;
  step: string;
  message: string;
  error: string | null;
}

export interface EngineAdapter {
  install(): Promise<InstallStepResult[]>;
  update(): Promise<InstallStepResult[]>;
  start(): Promise<void>;
  stop(): Promise<void>;
  writeConfig(): Promise<void>;
  detectHealth(): Promise<boolean>;
}
