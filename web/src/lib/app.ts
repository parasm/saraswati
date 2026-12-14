// App-wide state: what the server reports about itself, the installed models, the look of the
// interface, and where in the app we are.

import { useEffect, useState } from 'react';
import { api, describeError, getToken } from './api';
import { createStore } from './store';
import type {
  InstalledModel,
  MachineLive,
  ModelsResponse,
  SettingsResponse,
  StatusResponse,
  UiSettings,
} from './types';

export interface AppState {
  status: StatusResponse | null;
  statusError: string | null;
  models: ModelsResponse | null;
  modelsError: string | null;
  modelsLoading: boolean;
  ui: UiSettings;
}

const UI_KEY = 'saraswati.ui';

/** The look as this browser remembers it. `own` is true once it was chosen on this device. */
interface StoredUi extends UiSettings {
  own?: boolean;
}

function readStoredUi(): StoredUi | null {
  try {
    const raw = JSON.parse(localStorage.getItem(UI_KEY) ?? 'null') as Partial<StoredUi> | null;
    if (raw && (raw.theme === 'dark' || raw.theme === 'light') && typeof raw.scale === 'number') {
      return { theme: raw.theme, scale: clampScale(raw.scale), own: raw.own === true };
    }
  } catch {
    // fall through to the defaults
  }
  return null;
}

function storedUi(): UiSettings {
  const stored = readStoredUi();
  return stored ? { theme: stored.theme, scale: stored.scale } : { theme: 'dark', scale: 1 };
}

/** A scale never leaves less than this many rem of width, so a phone stays usable at any setting. */
const MIN_WIDTH_REM = 22;

/** The scale actually applied on this screen: the chosen one, limited by the screen's width. */
export function effectiveScale(scale: number): number {
  const limit = window.innerWidth / (16 * MIN_WIDTH_REM);
  return Math.max(0.75, Math.min(scale, limit));
}

/** Re-applies the scale after the window changed size (rotation, a resized window). */
function fitScale(): void {
  const wanted = `${Math.round(effectiveScale(appStore.get().ui.scale) * 100)}%`;
  if (document.documentElement.style.fontSize !== wanted) document.documentElement.style.fontSize = wanted;
}

export function clampScale(scale: number): number {
  return Math.min(3, Math.max(0.75, Math.round(scale * 100) / 100));
}

export const appStore = createStore<AppState>({
  status: null,
  statusError: null,
  models: null,
  modelsError: null,
  modelsLoading: false,
  ui: storedUi(),
});

/** Applies theme and scale to the document. The scale is the root font size; all sizes are rem. */
export function applyUi(ui: UiSettings, own = readStoredUi()?.own === true): void {
  const root = document.documentElement;
  root.dataset['theme'] = ui.theme;
  root.style.fontSize = `${Math.round(effectiveScale(ui.scale) * 100)}%`;
  try {
    localStorage.setItem(UI_KEY, JSON.stringify({ ...ui, own }));
  } catch {
    // not remembered on this browser; the server copy still is
  }
  window.dispatchEvent(new Event('saraswati:layout'));
}

let saveTimer = 0;
/** The look waiting to be saved, if the save has not gone out yet. */
let unsaved: UiSettings | null = null;

// A change made just before the window closes is still saved: the request is sent as the page
// goes, marked to outlive it.
window.addEventListener('pagehide', () => {
  if (!unsaved) return;
  const token = getToken();
  void fetch('/api/settings', {
    method: 'PUT',
    keepalive: true,
    headers: { 'Content-Type': 'application/json', ...(token ? { Authorization: `Bearer ${token}` } : {}) },
    body: JSON.stringify({ ui: unsaved }),
  }).catch(() => undefined);
  unsaved = null;
});

/** Changes the look at once and saves it to the server shortly after (sliders fire often). */
export function setUi(change: Partial<UiSettings>, onError?: (message: string) => void): void {
  const ui = { ...appStore.get().ui, ...change };
  ui.scale = clampScale(ui.scale);
  appStore.set((s) => ({ ...s, ui }));
  // Chosen on this device: from now on this browser keeps its own look.
  applyUi(ui, true);
  window.clearTimeout(saveTimer);
  unsaved = ui;
  saveTimer = window.setTimeout(() => {
    unsaved = null;
    api('/settings', { method: 'PUT', body: { ui } }).catch((error: unknown) => onError?.(describeError(error)));
  }, 350);
}

/**
 * A browser that has not chosen a look of its own takes the server's (the most recent choice made
 * anywhere). One that has keeps it: the right size for a television is wrong for a phone.
 */
export async function loadUi(): Promise<void> {
  if (readStoredUi()?.own) return;
  const settings = await api<SettingsResponse>('/settings');
  const ui: UiSettings = {
    theme: settings.ui.theme === 'light' ? 'light' : 'dark',
    scale: clampScale(settings.ui.scale),
  };
  appStore.set((s) => ({ ...s, ui }));
  applyUi(ui);
}

/** Provider reachability and versions. Slow when a runtime is down (the server waits for it). */
export async function refreshStatus(): Promise<void> {
  try {
    const status = await api<StatusResponse>('/status');
    appStore.set((s) => ({ ...s, status, statusError: null }));
  } catch (error) {
    appStore.set((s) => ({ ...s, statusError: describeError(error) }));
  }
}

export async function refreshModels(): Promise<void> {
  appStore.set((s) => ({ ...s, modelsLoading: true }));
  try {
    const models = await api<ModelsResponse>('/models');
    appStore.set((s) => ({ ...s, models, modelsError: null, modelsLoading: false }));
  } catch (error) {
    appStore.set((s) => ({ ...s, modelsError: describeError(error), modelsLoading: false }));
  }
}

export function findModel(models: ModelsResponse | null, name: string | null | undefined): InstalledModel | null {
  if (!models || !name) return null;
  return models.installed.find((m) => m.name === name) ?? null;
}

// --- routing ------------------------------------------------------------------------------------

export type Screen = 'chat' | 'models' | 'machine' | 'tools' | 'settings' | 'studio' | 'lab' | 'guide';
export const SCREENS: Screen[] = ['chat', 'models', 'machine', 'tools', 'settings', 'studio', 'lab', 'guide'];

export interface Route {
  screen: Screen;
  /** For chat: the conversation id, if one is open. For the Lab: the job that is open. */
  id: string | null;
}

export function parseRoute(hash: string): Route {
  const parts = hash.replace(/^#\/?/, '').split('/').filter(Boolean);
  const screen = SCREENS.includes(parts[0] as Screen) ? (parts[0] as Screen) : 'chat';
  return { screen, id: screen === 'chat' || screen === 'lab' ? (parts[1] ?? null) : null };
}

let lastChat: string | null = null;

export function navigate(screen: Screen, id?: string | null): void {
  let target = `#/${screen}`;
  if (screen === 'chat') {
    const chat = id === undefined ? lastChat : id;
    if (chat) target += `/${chat}`;
  } else if (screen === 'lab' && id) {
    target += `/${id}`;
  }
  if (window.location.hash !== target) window.location.hash = target;
}

export function useRoute(): Route {
  const [route, setRoute] = useState(() => parseRoute(window.location.hash));
  useEffect(() => {
    const onChange = () => setRoute(parseRoute(window.location.hash));
    window.addEventListener('hashchange', onChange);
    return () => window.removeEventListener('hashchange', onChange);
  }, []);
  useEffect(() => {
    if (route.screen === 'chat') lastChat = route.id;
  }, [route]);
  return route;
}

// --- focus requests --------------------------------------------------------------------------------

export type FocusTarget = 'search' | 'composer';
let pendingFocus: FocusTarget | null = null;

/**
 * Asks for the conversation search or the message box to take focus. The target may not be on
 * screen yet (another screen is open, or the list is in a closed drawer), so the request is
 * remembered until the target appears and takes it.
 */
export function requestFocus(target: FocusTarget): void {
  pendingFocus = target;
  window.dispatchEvent(new CustomEvent<FocusTarget>('saraswati:focus', { detail: target }));
}

export function focusWanted(target: FocusTarget): boolean {
  return pendingFocus === target;
}

export function takeFocus(target: FocusTarget): boolean {
  if (pendingFocus !== target) return false;
  pendingFocus = null;
  return true;
}

/** Runs `focus` now if it was asked for, and again whenever it is asked for while mounted. */
export function useFocusRequest(target: FocusTarget, focus: () => void): void {
  useEffect(() => {
    const run = () => {
      if (takeFocus(target)) focus();
    };
    run();
    window.addEventListener('saraswati:focus', run);
    return () => window.removeEventListener('saraswati:focus', run);
    // `focus` only touches refs, so the first one is as good as any later one.
  }, [target]);
}

// --- layout -------------------------------------------------------------------------------------

export type Layout = 'wide' | 'medium' | 'compact';

export interface LayoutState {
  layout: Layout;
  /** Little height (a television at a large scale, or a phone with its keyboard up). */
  short: boolean;
  /** A phone-sized screen: bottom tab bar, slide-over conversation list, one options sheet. */
  phone: boolean;
}

/** Under this many CSS pixels of width the phone layout is used, whatever the scale. */
const PHONE_WIDTH = 700;

function measure(): LayoutState {
  // Media queries ignore the root font size, so the breakpoints are computed here in rem: a
  // 1920 px TV at 300% is only 40 rem wide and must get the compact layout.
  const rem = parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
  const width = window.innerWidth / rem;
  const height = window.innerHeight / rem;
  const phone = window.innerWidth < PHONE_WIDTH;
  // A phone always gets the stacked layout, even at a small scale.
  const layout: Layout = phone ? 'compact' : width >= 74 ? 'wide' : width >= 50 ? 'medium' : 'compact';
  return { layout, short: height < 30, phone };
}

/** The tallest the visible area has been at each width, to tell when a keyboard has taken some. */
const tallest = new Map<number, number>();

/**
 * On a phone the on-screen keyboard covers the bottom of the page without always resizing it.
 * The visible height is written to `--app-height` so the app ends exactly where the keyboard
 * begins, and `data-keyboard` lets the tab bar step aside while typing.
 */
function trackVisibleHeight(): void {
  const root = document.documentElement;
  const view = window.visualViewport;
  const height = view ? view.height : window.innerHeight;
  const width = window.innerWidth;
  const most = Math.max(tallest.get(width) ?? 0, height);
  tallest.set(width, most);
  root.style.setProperty('--app-height', `${Math.round(height)}px`);
  root.dataset['keyboard'] = String(width < PHONE_WIDTH && height < most - 140);
  // iOS scrolls the page to bring the focused box into view; the app is already sized to fit.
  if (width < PHONE_WIDTH && (window.scrollY !== 0 || window.scrollX !== 0)) window.scrollTo(0, 0);
}

export function useLayout(): LayoutState {
  const [state, setState] = useState(measure);
  useEffect(() => {
    const update = () => {
      // The scale may be limited by the width (see effectiveScale), so settle it first.
      fitScale();
      const next = measure();
      setState((current) =>
        current.layout === next.layout && current.short === next.short && current.phone === next.phone ? current : next,
      );
      const root = document.documentElement;
      root.dataset['layout'] = next.layout;
      root.dataset['short'] = String(next.short);
      root.dataset['phone'] = String(next.phone);
      trackVisibleHeight();
    };
    update();
    window.addEventListener('resize', update);
    window.addEventListener('saraswati:layout', update);
    window.visualViewport?.addEventListener('resize', trackVisibleHeight);
    window.visualViewport?.addEventListener('scroll', trackVisibleHeight);
    return () => {
      window.removeEventListener('resize', update);
      window.removeEventListener('saraswati:layout', update);
      window.visualViewport?.removeEventListener('resize', trackVisibleHeight);
      window.visualViewport?.removeEventListener('scroll', trackVisibleHeight);
    };
  }, []);
  return state;
}

// --- live machine readings ------------------------------------------------------------------------



export interface LiveState {
  live: MachineLive | null;
  error: string | null;
  /** Recent samples, oldest first. */
  history: { vram: number[]; ram: number[]; gpu: number[]; cpu: number[]; temp: number[]; power: number[] };
}

const HISTORY = 90;

export const liveStore = createStore<LiveState>({
  live: null,
  error: null,
  history: { vram: [], ram: [], gpu: [], cpu: [], temp: [], power: [] },
});

function push(list: number[], value: number | null | undefined): number[] {
  if (value == null) return list;
  return [...list, value].slice(-HISTORY);
}

async function sampleLive(): Promise<void> {
  try {
    const live = await api<MachineLive>('/machine/live');
    const gpu = live.gpus.find((g) => g.vram_total_bytes != null) ?? live.gpus[0];
    liveStore.set((s) => ({
      live,
      error: null,
      history: {
        vram: push(s.history.vram, gpu?.vram_used_bytes != null ? gpu.vram_used_bytes / 1e9 : null),
        ram: push(s.history.ram, (live.ram.total_bytes - live.ram.available_bytes) / 1e9),
        gpu: push(s.history.gpu, gpu?.utilization_percent),
        cpu: push(s.history.cpu, live.cpu_percent),
        temp: push(s.history.temp, gpu?.temperature_c),
        power: push(s.history.power, gpu?.power_watts),
      },
    }));
  } catch (error) {
    liveStore.set((s) => ({ ...s, error: describeError(error) }));
  }
}

const liveWanted = new Map<symbol, number>();
let liveTimer = 0;
let liveBusy = false;

function scheduleLive(): void {
  window.clearTimeout(liveTimer);
  if (!liveWanted.size) return;
  const interval = Math.min(...liveWanted.values());
  liveTimer = window.setTimeout(async () => {
    if (!document.hidden && !liveBusy) {
      liveBusy = true;
      await sampleLive();
      liveBusy = false;
    }
    scheduleLive();
  }, interval);
}

/** Keeps the live readings fresh while the caller is mounted. The fastest request wins. */
export function useLive(intervalMs: number): void {
  useEffect(() => {
    const key = Symbol('live');
    liveWanted.set(key, intervalMs);
    if (!liveBusy) {
      liveBusy = true;
      void sampleLive().finally(() => {
        liveBusy = false;
      });
    }
    scheduleLive();
    return () => {
      liveWanted.delete(key);
      scheduleLive();
    };
  }, [intervalMs]);
}

export function refreshLive(): Promise<void> {
  return sampleLive();
}
