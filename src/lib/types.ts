export interface DiskMeta {
  name: string;
  sMountPoint: string;
  totalSpace: number;
  availableSpace: number;
  isRemovable: boolean;
}
export interface ScanParams {
  disk: string;
  mode: string;
  snapshot?: number;
}
export interface Item {
  id: number;
  name: string;
  path: string;
  size: number;
  stamp: number;
  dir: boolean;
  locked: boolean;
  delta: number | null;
}
export interface Slice {
  item: Item | null;
  size: number;
  parts: number[];
}
export interface Page {
  crumbs: Item[];
  items: Item[];
  total: number;
  slices: Slice[];
  engine: string;
  count: number;
  skipped: number;
  errors: string[];
  time: number;
  baseline: number | null;
  readonly: boolean;
}
export interface Progress {
  run: string;
  count: number;
  bytes: number;
  skipped: number;
  folder: string;
}
export interface HistoryEntry {
  id: number;
  cached: boolean;
  skipped: number;
  growth: number | null;
  path: string;
  scannedAt: number;
  totalBytes: number;
  itemCount: number;
}
