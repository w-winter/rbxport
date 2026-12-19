import type { SortItemsOrder } from "@/ipc/types";

/**
 * Sort Items' commands, each with the order it puts a folder's children in.
 * `sortItems` is rekordbox's own, command 0x500d, by name A to Z; the others
 * are this app's, and take no key.
 */
export const SORT_ITEMS_ORDERS = {
  sortItems: { by: "name", direction: "ascending" },
  sortItemsByNameReversed: { by: "name", direction: "descending" },
  sortItemsByModified: { by: "modified", direction: "descending" },
  sortItemsByModifiedOldest: { by: "modified", direction: "ascending" },
  sortItemsByCreated: { by: "created", direction: "descending" },
  sortItemsByCreatedOldest: { by: "created", direction: "ascending" },
} as const satisfies Record<string, SortItemsOrder>;

export type SortItemsAction = keyof typeof SORT_ITEMS_ORDERS;

export function isSortItemsAction(action: string): action is SortItemsAction {
  return Object.hasOwn(SORT_ITEMS_ORDERS, action);
}
