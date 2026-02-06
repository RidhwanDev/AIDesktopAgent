export type InstallStep =
  | "choose_install_directory"
  | "download_source"
  | "dependency_checks"
  | "install_dependencies"
  | "generate_config"
  | "validate"
  | "done";

export type InstallStatus = "idle" | "running" | "failed" | "completed";

export interface InstallMachineState {
  currentStep: InstallStep;
  status: InstallStatus;
  error: string | null;
  completedSteps: InstallStep[];
}

export const initialInstallState: InstallMachineState = {
  currentStep: "choose_install_directory",
  status: "idle",
  error: null,
  completedSteps: []
};

const order: InstallStep[] = [
  "choose_install_directory",
  "download_source",
  "dependency_checks",
  "install_dependencies",
  "generate_config",
  "validate",
  "done"
];

export function startInstall(): InstallMachineState {
  return {
    ...initialInstallState,
    status: "running"
  };
}

export function completeCurrentStep(state: InstallMachineState): InstallMachineState {
  const idx = order.indexOf(state.currentStep);
  const next = order[Math.min(idx + 1, order.length - 1)];
  const completed = state.completedSteps.includes(state.currentStep)
    ? state.completedSteps
    : [...state.completedSteps, state.currentStep];

  return {
    ...state,
    currentStep: next,
    status: next === "done" ? "completed" : "running",
    completedSteps: completed,
    error: null
  };
}

export function failInstall(state: InstallMachineState, error: string): InstallMachineState {
  return {
    ...state,
    status: "failed",
    error
  };
}
