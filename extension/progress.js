// @ts-check
// Turns the downloads of the browser into the transfers that Ledge shows. No browser API here.

/**
 * The fields used from `downloads.DownloadItem`.
 * @typedef {object} DownloadItem
 * @property {number} id
 * @property {string} filename Full path, empty until the browser chose it.
 * @property {number} bytesReceived
 * @property {number} totalBytes -1 when unknown.
 * @property {"in_progress" | "interrupted" | "complete"} state
 * @property {boolean} paused
 * @property {string} [error]
 */

/**
 * The fields used from the event `downloads.onChanged`.
 * @typedef {object} DownloadChange
 * @property {{ current?: boolean }} [paused]
 * @property {{ current?: string }} [state]
 */

/** @typedef {"downloading" | "paused" | "completed" | "failed"} TransferState */

/**
 * Same shape as `Transfer` in the Rust crate `ledge-net`.
 * @typedef {object} Transfer
 * @property {string} id
 * @property {string} name
 * @property {number} received Bytes.
 * @property {number | null} total Bytes.
 * @property {number} speed Bytes per second.
 * @property {TransferState} state
 */

/**
 * How much of a download was there at a given time.
 * @typedef {object} Sample
 * @property {number} received Bytes.
 * @property {number} at Milliseconds.
 */

const MILLISECONDS_PER_SECOND = 1000;
const NAMELESS = "Download";
const CANCELLED = "USER_CANCELED";

/**
 * @param {DownloadItem} item
 * @returns {boolean}
 */
export function isDownloading(item) {
  return isUnfinished(item) && !item.paused;
}

/**
 * @param {DownloadItem} item
 * @returns {boolean} True for a paused download too.
 */
export function isUnfinished(item) {
  return item.state === "in_progress";
}

/**
 * @param {DownloadItem} item
 * @returns {boolean}
 */
export function isCancelled(item) {
  return item.error === CANCELLED;
}

/**
 * True when a change makes a quiet download move again.
 * @param {DownloadChange} change
 * @returns {boolean}
 */
export function isResumption(change) {
  return change.paused?.current === false || change.state?.current === "in_progress";
}

/**
 * @param {DownloadItem} item
 * @param {Sample | undefined} previous The sample of the last poll, if any.
 * @param {number} now Milliseconds.
 * @returns {Transfer}
 */
export function toTransfer(item, previous, now) {
  return {
    id: String(item.id),
    name: fileName(item.filename),
    received: item.bytesReceived,
    total: item.totalBytes >= 0 ? item.totalBytes : null,
    speed: isDownloading(item) ? speedSince(previous, item.bytesReceived, now) : 0,
    state: transferState(item),
  };
}

/**
 * @param {Sample | undefined} previous
 * @param {number} received
 * @param {number} now
 * @returns {number} A whole number, never negative.
 */
function speedSince(previous, received, now) {
  if (previous === undefined || now <= previous.at || received <= previous.received) {
    return 0;
  }
  const elapsed = now - previous.at;
  return Math.round(((received - previous.received) * MILLISECONDS_PER_SECOND) / elapsed);
}

/**
 * The last part of a Windows or Unix path.
 * @param {string} path
 * @returns {string}
 */
function fileName(path) {
  return path.split(/[\\/]/).at(-1) || NAMELESS;
}

/**
 * @param {DownloadItem} item
 * @returns {TransferState}
 */
function transferState(item) {
  switch (item.state) {
    case "complete":
      return "completed";
    case "interrupted":
      return "failed";
    case "in_progress":
      return item.paused ? "paused" : "downloading";
  }
}
