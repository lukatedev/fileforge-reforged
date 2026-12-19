export type Block<T> = { item: T; x: number; y: number; w: number; h: number };

/** Halves the list by size and cuts the rectangle along its longer side. Units are percent. */
export function treemap<T extends { size: number }>(items: T[], x = 0, y = 0, w = 100, h = 100): Block<T>[] {
  if (items.length < 2) return items.map((item) => ({ item, x, y, w, h }));
  const total = items.reduce((n, i) => n + i.size, 0);
  let split = 0;
  let sum = 0;
  while (split < items.length - 1 && sum + items[split].size / 2 < total / 2) sum += items[split++].size;
  split = Math.max(split, 1);
  const share = items.slice(0, split).reduce((n, i) => n + i.size, 0) / total;
  // The map is about three times as wide as it is tall.
  return w * 3 > h
    ? [...treemap(items.slice(0, split), x, y, w * share, h), ...treemap(items.slice(split), x + w * share, y, w * (1 - share), h)]
    : [...treemap(items.slice(0, split), x, y, w, h * share), ...treemap(items.slice(split), x, y + h * share, w, h * (1 - share))];
}
