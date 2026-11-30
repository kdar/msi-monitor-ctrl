// Type definitions for MSI Monitor Ctrl JavaScript API (v2 + legacy v1).

export interface MonitorCommandInfo {
  name: string;
  label: string;
  category: string;
  readable: boolean;
  writable: boolean;
}

export interface DiscoveredMonitorV2 {
  vendorId: number;
  productId: number;
  productName: string | null;
  manufacturer: string | null;
  modelId: number | null;
  modelName: string | null;
  fwVersion: string | null;
  uartVersion: number | null;
  panelName: string | null;
  currentInput: number | null;
  currentInputLabel: string | null;
  currentKvm: number | null;
  currentKvmLabel: string | null;
  supported: boolean;
  supportsKvm: boolean;
}

export interface MonitorDeviceInfoV2 {
  modelId: number | null;
  modelName: string | null;
  fwVersion: string | null;
  uartVersion: number | null;
  panelName: string | null;
  currentInput: number | null;
  currentInputLabel: string | null;
  currentKvm: number | null;
  currentKvmLabel: string | null;
  supportsKvm: boolean;
}

export interface MonitorDeviceV2 {
  get(feature: string): number | string;
  set(feature: string, value: number): void;
  info(): MonitorDeviceInfoV2;
  getInput(): number;
  setInput(position: number): void;
  getKvm(): number;
  setKvm(position: number): void;
  getModelId(): number;
  getModelName(): string;
  getFwVersion(): string;
  getUartVersion(): number;
  getPanelName(): string;
}

export type ScreenEdge = "n" | "s" | "w" | "e" | "ne" | "nw" | "se" | "sw";

export interface HotkeyEventV2 {
  id: number;
  binding: string;
}

export interface MouseHotkeyEventV2 {
  id: number;
  binding: string;
}

export interface HotplugEventV2 {
  id: number;
  status: "connected" | "disconnected";
  vendorId: number;
  productId: number;
}

export interface ScreenEdgeEventV2 {
  id: number;
  edge: ScreenEdge;
}

export interface TimerEventV2 {
  id: number;
}

/** Export a default `PluginV2` object (or named hook functions) to handle events. */
export interface PluginV2 {
  init?(): void | Promise<void>;
  onHotkey?(event: HotkeyEventV2): void | Promise<void>;
  onMouseHotkey?(event: MouseHotkeyEventV2): void | Promise<void>;
  onHotplug?(event: HotplugEventV2): void | Promise<void>;
  onScreenEdge?(event: ScreenEdgeEventV2): void | Promise<void>;
  onTimer?(event: TimerEventV2): void | Promise<void>;
  onShutdown?(): void | Promise<void>;
}

export interface ApiV2 {
  monitor: {
    open(vendorId?: number, productId?: number): MonitorDeviceV2;
    discover(): DiscoveredMonitorV2[];
    isConnected(vendorId?: number, productId?: number): boolean;
    commands(): MonitorCommandInfo[];
  };
  events: {
    hotkey(combo: string): number;
    mouseHotkey(combo: string): number;
    hotplug(): number;
    screenEdge(): number;
    cancel(id: number): void;
  };
  timers: {
    every(minMs: number, maxMs?: number): number;
    cancel(id: number): void;
    sleep(ms: number): void;
  };
  input: {
    key(key: string, direction?: "click" | "press" | "release" | "c" | "p" | "r"): void;
    moveMouse(x: number, y: number, seconds?: number, mode?: "abs" | "rel"): void;
    screenSize(): { width: number; height: number };
  };
  app: {
    exit(code?: number): never;
    autorun(appPath?: string, args?: string[]): void;
    alert(title: string, message: string, level?: "info" | "warning" | "error"): void;
  };
  process: {
    exec(program: string, args?: string[]): number;
  };
  host: {
    os: string;
    arch: string;
    family: string;
  };
}

declare module "ctrl:v2" {
  export const monitor: ApiV2["monitor"];
  export const events: ApiV2["events"];
  export const timers: ApiV2["timers"];
  export const input: ApiV2["input"];
  export const app: ApiV2["app"];
  export const process: ApiV2["process"];
  export const host: ApiV2["host"];
  const ctrl: ApiV2;
  export default ctrl;
}

declare global {
  const api: {
    v2: ApiV2;
  };
}
