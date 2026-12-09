import { reactive, watchEffect } from 'vue';

export type ThemeMode = 'dark' | 'light';
export type AccentName = 'saloon' | 'gold' | 'sage' | 'sky' | 'dusk';
export type DensityMode = 'comfortable' | 'compact';
export type MotionMode = 'playful' | 'calm' | 'off';
export type ScoutVisibility = 'lively' | 'logo' | 'hidden';
export type SnippetLang = 'lua' | 'js' | 'cs' | 'invoke';
export type HashFormat = 'hex' | 'signed' | 'unsigned';
export type NativeCase = 'pascal' | 'screaming';

export interface ScoutPreferences {
  theme: ThemeMode;
  accent: AccentName;
  density: DensityMode;
  motion: MotionMode;
  scoutVisibility: ScoutVisibility;
  snippetLang: SnippetLang;
  hashFormat: HashFormat;
  nativeCase: NativeCase;
  formatOnSave: boolean;
  reopenLastWorkspace: boolean;
}

const STORAGE_KEY = 'scout-ide:prefs:v1';

const defaultPrefs: ScoutPreferences = {
  theme: 'dark',
  accent: 'saloon',
  density: 'comfortable',
  motion: 'playful',
  scoutVisibility: 'lively',
  snippetLang: 'lua',
  hashFormat: 'hex',
  nativeCase: 'pascal',
  formatOnSave: false,
  reopenLastWorkspace: true,
};

function loadPrefs(): ScoutPreferences {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { ...defaultPrefs };
    return { ...defaultPrefs, ...JSON.parse(raw) };
  } catch {
    return { ...defaultPrefs };
  }
}

export const prefs = reactive<ScoutPreferences>(loadPrefs());

export function initPreferencesSync() {
  watchEffect(() => {
    const root = document.documentElement;
    root.dataset.theme = prefs.theme;
    root.dataset.accent = prefs.accent;
    root.dataset.density = prefs.density;
    root.dataset.motion = prefs.motion;
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
    } catch {
      // ignore storage errors
    }
  });
}

export const ACCENT_SWATCHES: Array<{ id: AccentName; label: string; hex: string }> = [
  { id: 'saloon', label: 'Saloon red', hex: '#E76B6B' },
  { id: 'gold', label: 'Gold rush', hex: '#E0A44A' },
  { id: 'sage', label: 'Sage', hex: '#6FB98A' },
  { id: 'sky', label: 'Big sky', hex: '#6FA8E8' },
  { id: 'dusk', label: 'Dusk', hex: '#B48CE8' },
];
