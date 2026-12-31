// @ts-check
// Connects the follower to the browser and to Ledge.

import { DownloadFollower } from "./follower.js";
import { isResumption } from "./progress.js";

/** @import { Browser, Host, Message } from "./follower.js" */
/** @import { DownloadChange, DownloadItem } from "./progress.js" */

/**
 * @template {unknown[]} Arguments
 * @typedef {{ addListener: (listener: (...values: Arguments) => void) => void }} BrowserEvent
 */

/**
 * @typedef {object} Port
 * @property {(message: Message) => void} postMessage
 * @property {() => void} disconnect
 * @property {BrowserEvent<[unknown]>} onMessage
 * @property {BrowserEvent<[]>} onDisconnect
 */

/**
 * The parts of the extension API in use. Firefox offers them under the same name.
 * @typedef {object} ExtensionApi
 * @property {{
 *   search: Browser["search"],
 *   pause: Browser["pause"],
 *   resume: Browser["resume"],
 *   cancel: Browser["cancel"],
 *   onCreated: BrowserEvent<[DownloadItem]>,
 *   onChanged: BrowserEvent<[DownloadChange]>,
 * }} downloads
 * @property {{
 *   connectNative: (host: string) => Port,
 *   onStartup: BrowserEvent<[]>,
 *   lastError?: { message?: string },
 * }} runtime
 */

const HOST_NAME = "com.ledge.downloads";

const { chrome } = /** @type {{ chrome: ExtensionApi }} */ (/** @type {unknown} */ (globalThis));

/**
 * After a disconnection, messages are dropped until the next series of downloads: Ledge may be closed or not installed.
 * @param {(message: unknown) => void} receive
 * @returns {Host}
 */
function openHost(receive) {
  const port = chrome.runtime.connectNative(HOST_NAME);
  let isConnected = true;
  port.onMessage.addListener(receive);
  port.onDisconnect.addListener(() => {
    isConnected = false;
    console.warn("Ledge is not reachable:", chrome.runtime.lastError?.message ?? "closed");
  });
  return {
    send: (message) => {
      if (isConnected) {
        port.postMessage(message);
      }
    },
    isOpen: () => isConnected,
    close: () => {
      isConnected = false;
      port.disconnect();
    },
  };
}

const follower = new DownloadFollower({
  search: (query) => chrome.downloads.search(query),
  pause: (id) => chrome.downloads.pause(id),
  resume: (id) => chrome.downloads.resume(id),
  cancel: (id) => chrome.downloads.cancel(id),
  openHost,
  now: () => Date.now(),
  wait: (delay) => new Promise((resolve) => setTimeout(resolve, delay)),
});

/** @returns {void} */
function follow() {
  follower.follow().catch((error) => console.error("Cannot follow the downloads:", error));
}

chrome.downloads.onCreated.addListener(follow);
chrome.downloads.onChanged.addListener((change) => {
  if (isResumption(change)) {
    follow();
  }
});
chrome.runtime.onStartup.addListener(follow);
// Downloads may already run when the extension is installed or its worker restarts.
follow();
