// @ts-check
// Checks the orders that Ledge sends. No browser API here.

/** @typedef {"pause" | "resume" | "cancel"} OrderName There is none to open, start or delete a file. */

/** @typedef {{ order: OrderName, id: number }} Order */

/** @typedef {{ type: "answer", order: OrderName, id: string, accepted: boolean }} OrderAnswer */

/** @type {readonly OrderName[]} */
const ORDER_NAMES = ["pause", "resume", "cancel"];
/** Short enough to be an exact number. */
const DOWNLOAD_ID = /^\d{1,15}$/;

/**
 * @param {unknown} message
 * @returns {Order | undefined} Nothing when the message is not exactly an order.
 */
export function parseOrder(message) {
  if (typeof message !== "object" || message === null) {
    return undefined;
  }
  const { type, order, id } = /** @type {Record<string, unknown>} */ (message);
  const name = ORDER_NAMES.find((known) => known === order);
  if (type !== "order" || name === undefined || typeof id !== "string" || !DOWNLOAD_ID.test(id)) {
    return undefined;
  }
  return { order: name, id: Number(id) };
}
