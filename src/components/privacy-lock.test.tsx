import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { DEFAULT_PRIVACY_LOCK_STATUS, usePrivacyLock } from "../lib/privacy-lock";
import { PrivacyLockOverlay } from "./privacy-lock-overlay";
import { PrivacyLockCard } from "./privacy-lock-card";

const ipc = vi.hoisted(() => ({
  privacyLockStatus: vi.fn(),
  privacyLockConfigure: vi.fn(),
  privacyLockVerifyPin: vi.fn(),
  privacyLockClear: vi.fn(),
  privacyLockBiometricUnlock: vi.fn(),
}));

vi.mock("../lib/typed-call", () => ({
  call: (fn: (commands: typeof ipc) => unknown) => fn(ipc),
}));

describe("Privacy Lock", () => {
  beforeEach(() => {
    ipc.privacyLockStatus.mockResolvedValue({ ...DEFAULT_PRIVACY_LOCK_STATUS });
    ipc.privacyLockConfigure.mockResolvedValue({ ...DEFAULT_PRIVACY_LOCK_STATUS, enabled: true });
    ipc.privacyLockVerifyPin.mockResolvedValue({ unlocked: true, failedAttempts: 0, lockedUntilEpochMs: 0 });
    ipc.privacyLockClear.mockResolvedValue({ ...DEFAULT_PRIVACY_LOCK_STATUS });
    ipc.privacyLockBiometricUnlock.mockResolvedValue(true);
    usePrivacyLock.setState({
      status: { ...DEFAULT_PRIVACY_LOCK_STATUS },
      hydrated: false,
      locked: false,
      lastActivityMs: Date.now(),
    });
  });

  it("unlocks overlay when valid PIN is submitted and triggers biometric button", async () => {
    usePrivacyLock.setState({
      status: {
        ...DEFAULT_PRIVACY_LOCK_STATUS,
        enabled: true,
        biometricEnabled: true,
        biometricAvailable: true,
      },
      hydrated: true,
      locked: true,
    });
    render(<PrivacyLockOverlay />);
    expect(screen.getByTestId("privacy-lock-overlay")).toBeInTheDocument();
    fireEvent.change(screen.getByTestId("privacy-lock-pin-input"), { target: { value: "4826" } });
    fireEvent.click(screen.getByTestId("privacy-lock-unlock"));
    await waitFor(() => {
      expect(ipc.privacyLockVerifyPin).toHaveBeenCalledWith("4826");
      expect(usePrivacyLock.getState().locked).toBe(false);
    });

    fireEvent.click(screen.getByTestId("privacy-lock-biometric"));
    await waitFor(() => {
      expect(ipc.privacyLockBiometricUnlock).toHaveBeenCalled();
    });
  });

  it("shows wrong PIN error and locks out on cooldown", async () => {
    const until = Date.now() + 15_000;
    ipc.privacyLockVerifyPin.mockResolvedValueOnce({ unlocked: false, failedAttempts: 5, lockedUntilEpochMs: until });
    usePrivacyLock.setState({
      status: { ...DEFAULT_PRIVACY_LOCK_STATUS, enabled: true },
      hydrated: true,
      locked: true,
    });
    render(<PrivacyLockOverlay />);
    fireEvent.change(screen.getByTestId("privacy-lock-pin-input"), { target: { value: "0000" } });
    fireEvent.click(screen.getByTestId("privacy-lock-unlock"));
    await waitFor(() => {
      expect(screen.getByRole("alert")).toBeInTheDocument();
      expect(screen.getByTestId("privacy-lock-unlock")).toBeDisabled();
    });
  });

  it("auto-locks after configured inactivity window", () => {
    usePrivacyLock.setState({
      status: { ...DEFAULT_PRIVACY_LOCK_STATUS, enabled: true, autoLockMinutes: 5 },
      hydrated: true,
      locked: false,
      lastActivityMs: Date.now() - 6 * 60_000,
    });
    usePrivacyLock.getState().checkAutoLock();
    expect(usePrivacyLock.getState().locked).toBe(true);
  });

  it("renders settings card and hydrates lock status", async () => {
    render(<PrivacyLockCard />);
    await waitFor(() => {
      expect(ipc.privacyLockStatus).toHaveBeenCalled();
      expect(screen.getByTestId("privacy-lock-card")).toBeInTheDocument();
    });
  });
});
