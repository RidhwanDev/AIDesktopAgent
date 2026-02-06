import { describe, expect, it } from "vitest";
import {
  completeCurrentStep,
  failInstall,
  initialInstallState,
  startInstall
} from "../installMachine";

describe("install machine", () => {
  it("walks steps in order and completes", () => {
    let state = startInstall();
    expect(state.status).toBe("running");

    for (let i = 0; i < 6; i += 1) {
      state = completeCurrentStep(state);
    }

    expect(state.status).toBe("completed");
    expect(state.currentStep).toBe("done");
    expect(state.completedSteps).toContain("validate");
  });

  it("captures failure", () => {
    const failed = failInstall(initialInstallState, "port in use");
    expect(failed.status).toBe("failed");
    expect(failed.error).toBe("port in use");
  });
});
