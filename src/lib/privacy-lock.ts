import { create } from "zustand";
import { call } from "./typed-call";

export interface PrivacyLockStatus {
  enabled: boolean;
  vaultOnly: boolean;
  autoLockMinutes: number;
  blockScreenshots: boolean;
  biometricEnabled: boolean;
  biometricAvailable: boolean;
  failedAttempts: number;
  lockedUntilEpochMs: number;
  storageKind: string;
}

export interface PrivacyLockConfigInput {
  enabled: boolean;
  pin: string | null;
  currentPin: string | null;
  vaultOnly: boolean;
  autoLockMinutes: number;
  blockScreenshots: boolean;
  biometricEnabled: boolean;
}

export interface VerifyPinResult {
  unlocked: boolean;
  failedAttempts: number;
  lockedUntilEpochMs: number;
}

export const DEFAULT_PRIVACY_LOCK_STATUS: PrivacyLockStatus = {
  enabled: false,
  vaultOnly: false,
  autoLockMinutes: 5,
  blockScreenshots: true,
  biometricEnabled: false,
  biometricAvailable: false,
  failedAttempts: 0,
  lockedUntilEpochMs: 0,
  storageKind: "none",
};

interface PrivacyLockState {
  status: PrivacyLockStatus;
  hydrated: boolean;
  locked: boolean;
  lastActivityMs: number;
  hydrate: () => Promise<void>;
  configure: (input: PrivacyLockConfigInput) => Promise<PrivacyLockStatus>;
  verifyPin: (pin: string) => Promise<VerifyPinResult>;
  clear: (currentPin: string | null) => Promise<PrivacyLockStatus>;
  unlockBiometric: (title: string, subtitle: string) => Promise<boolean>;
  lockNow: () => void;
  recordActivity: () => void;
  checkAutoLock: () => void;
}

export const usePrivacyLock = create<PrivacyLockState>((set, get) => ({
  status: DEFAULT_PRIVACY_LOCK_STATUS,
  hydrated: false,
  locked: false,
  lastActivityMs: Date.now(),

  hydrate: async () => {
    try {
      const status = await call<PrivacyLockStatus>((c) => c.privacyLockStatus());
      if (status && typeof status === "object" && typeof status.enabled === "boolean") {
        set({ status, hydrated: true, locked: status.enabled, lastActivityMs: Date.now() });
      } else {
        set({ hydrated: true });
      }
    } catch {
      set({ hydrated: true });
    }
  },

  configure: async (input) => {
    const status = await call<PrivacyLockStatus>((c) => c.privacyLockConfigure(input));
    set({ status, hydrated: true, locked: false, lastActivityMs: Date.now() });
    return status;
  },

  verifyPin: async (pin) => {
    const result = await call<VerifyPinResult>((c) => c.privacyLockVerifyPin(pin));
    set((state) => ({
      locked: !result.unlocked,
      lastActivityMs: result.unlocked ? Date.now() : state.lastActivityMs,
      status: {
        ...state.status,
        failedAttempts: result.failedAttempts,
        lockedUntilEpochMs: result.lockedUntilEpochMs,
      },
    }));
    return result;
  },

  clear: async (currentPin) => {
    const status = await call<PrivacyLockStatus>((c) => c.privacyLockClear(currentPin));
    set({ status, hydrated: true, locked: false, lastActivityMs: Date.now() });
    return status;
  },

  unlockBiometric: async (title, subtitle) => {
    const unlocked = await call<boolean>((c) => c.privacyLockBiometricUnlock(title, subtitle));
    if (unlocked) {
      set((state) => ({
        locked: false,
        lastActivityMs: Date.now(),
        status: { ...state.status, failedAttempts: 0, lockedUntilEpochMs: 0 },
      }));
    }
    return unlocked;
  },

  lockNow: () => {
    if (get().status.enabled) {
      set({ locked: true });
    }
  },

  recordActivity: () => {
    if (!get().locked) {
      set({ lastActivityMs: Date.now() });
    }
  },

  checkAutoLock: () => {
    const { status, locked, lastActivityMs } = get();
    if (!status.enabled || locked || status.autoLockMinutes <= 0) return;
    if (Date.now() - lastActivityMs >= status.autoLockMinutes * 60_000) {
      set({ locked: true });
    }
  },
}));
