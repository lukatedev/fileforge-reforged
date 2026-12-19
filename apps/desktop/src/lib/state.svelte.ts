import en from './en.json';
import spanish from './es.json';
import { call } from './api';

export type Key = keyof typeof en;
// A missing Spanish string fails the type check.
const es: Record<Key, string> = spanish;

export type Settings = {
  mode: 'Move' | 'Copy';
  conflicts: 'Rename' | 'Skip' | 'Overwrite';
  keep: 'Newest' | 'Oldest';
  language: 'En' | 'Es';
  theme: 'System' | 'Light' | 'Dark';
  notifications: boolean;
  exclusions: { folders: string[]; patterns: string[]; paths: string[] };
  watches: { folder: string; destination: string; recursive: boolean }[];
  recent: string[];
  [other: string]: unknown;
};

export const screens = ['summary', 'clean', 'space', 'duplicates', 'organize', 'system', 'history', 'settings'] as const;
export type Screen = (typeof screens)[number];

export const app = $state({
  screen: 'summary' as Screen,
  settings: null as Settings | null,
});

export function t(key: Key, values: Record<string, string | number> = {}): string {
  const words = app.settings?.language === 'Es' ? es : en;
  return words[key].replace(/\{(\w+)\}/g, (_, name: string) => String(values[name] ?? ''));
}

/** For names that come from data; unknown ones are shown as they are. */
export function label(prefix: string, name: string): string {
  const key = `${prefix}.${name}`;
  return key in en ? t(key as Key) : name;
}

export function locale() {
  return app.settings?.language === 'Es' ? 'es' : 'en';
}

export function size(bytes: number): string {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let n = bytes;
  let unit = 0;
  while (n >= 1000 && unit < units.length - 1) {
    n /= 1000;
    unit++;
  }
  return `${n.toLocaleString(locale(), { maximumFractionDigits: unit ? 1 : 0 })} ${units[unit]}`;
}

export function when(seconds: number): string {
  return new Date(seconds * 1000).toLocaleString(locale(), { dateStyle: 'medium', timeStyle: 'short' });
}

/** One long task of a screen: whether it runs and why it failed. */
export class Task {
  busy = $state(false);
  error = $state('');

  async run<T>(work: () => Promise<T>): Promise<T | undefined> {
    this.busy = true;
    this.error = '';
    try {
      return await work();
    } catch (e) {
      this.error = String(e instanceof Error ? e.message : e);
    } finally {
      this.busy = false;
    }
  }
}

export async function saveSettings(settings: Settings) {
  app.settings = await call<Settings>('settings.save', { settings });
}
