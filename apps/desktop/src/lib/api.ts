import { invoke, isTauri } from '@tauri-apps/api/core';

/** In development the browser tests reach the same engine through a loopback bridge. */
const bridge = import.meta.env.DEV ? new URLSearchParams(location.search).get('bridge') : null;

export async function call<T = unknown>(method: string, params: object = {}): Promise<T> {
  if (isTauri()) return invoke<T>('call', { method, params });
  const response = await fetch(`http://127.0.0.1:${Number(bridge ?? 1431)}`, {
    method: 'POST',
    body: JSON.stringify({ method, params }),
  });
  const reply = (await response.json()) as { ok?: T; error?: string };
  if (reply.error !== undefined) throw new Error(reply.error);
  return reply.ok as T;
}

export async function pickFolder(): Promise<string | null> {
  if (!isTauri()) return null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  return open({ directory: true });
}

export async function pickFile(): Promise<string | null> {
  if (!isTauri()) return null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  return open({ multiple: false });
}

export async function pickSave(name: string): Promise<string | null> {
  if (!isTauri()) return null;
  const { save } = await import('@tauri-apps/plugin-dialog');
  return save({ defaultPath: name });
}

export async function notify(body: string) {
  if (!isTauri()) return;
  const native = await import('@tauri-apps/plugin-notification');
  if ((await native.isPermissionGranted()) || (await native.requestPermission()) === 'granted') {
    native.sendNotification({ title: 'FileForge Reforged', body });
  }
}
