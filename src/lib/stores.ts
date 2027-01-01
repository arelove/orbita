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
export function bytes(n: number) {
  const units = ['Б', 'КиБ', 'МиБ', 'ГиБ', 'ТиБ', 'ПиБ'];
  const power = Math.min(5, Math.floor(Math.log(Math.max(1, Math.abs(n))) / Math.log(1024)));
  return (
    (n / 1024 ** power).toLocaleString('ru', { maximumFractionDigits: power ? 2 : 0 }) +
    ' ' +
    units[power]
  );
}
export function delta(n: number | null) {
  return n === null ? '—' : (n > 0 ? '+' : '') + bytes(n);
}
export function date(t: number) {
  return new Date(t * 1000).toLocaleString('ru', { dateStyle: 'short', timeStyle: 'short' });
}
