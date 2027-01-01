import { i18n } from './i18n.svelte';
import { writable } from 'svelte/store';
import type { ScanParams } from './types';
import { goto } from '$app/navigation';
export const scanParams = writable<ScanParams | null>(null);
export const osPlatform = writable('');
export function scan(disk: string, mode = 'auto', snapshot?: number) {
  scanParams.set({ disk, mode, snapshot });
  return goto('/disk');
}
export const palette = [
  '#637ff7',
  '#23b2b0',
  '#a076eb',
  '#f0a553',
  '#e67f9d',
  '#8495b5',
  '#429eed',
  '#41c990',
  '#cb89ff',
  '#eba882',
];
export function bytes(n: number, signed = false) {
  const units =
    i18n.lang === 'ru'
      ? ['Б', 'КиБ', 'МиБ', 'ГиБ', 'ТиБ', 'ПиБ']
      : ['B', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB'];
  const power = Math.min(5, Math.floor(Math.log(Math.max(1, Math.abs(n))) / Math.log(1024)));
  const value =
    (signed && n > 0 ? '+' : '') +
    (n / 1024 ** power).toLocaleString(i18n.lang, { maximumFractionDigits: power ? 2 : 0 }) +
    ' ' +
    units[power];
  // Isolate signs and Latin units from the surrounding RTL sentence.
  return i18n.lang === 'ar' ? '\u2066' + value + '\u2069' : value;
}
export function delta(n: number | null) {
  return n === null ? '—' : bytes(n, true);
}
export function date(t: number, short = false) {
  if (short)
    return new Date(t * 1000).toLocaleDateString(i18n.lang, { day: 'numeric', month: 'numeric' });
  return new Date(t * 1000).toLocaleString(i18n.lang, { dateStyle: 'short', timeStyle: 'short' });
}
