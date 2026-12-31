// @ts-check
// Follows the downloads until none is left, and obeys the orders of Ledge about them. The browser is injected.

import { parseOrder } from "./orders.js";
import { isCancelled, isDownloading, isUnfinished, toTransfer } from "./progress.js";

/** @import { Order, OrderAnswer } from "./orders.js" */
/** @import { DownloadItem, Sample, Transfer } from "./progress.js" */

/** @typedef {{ type: "downloads", items: Transfer[] }} DownloadsMessage */
/** @typedef {DownloadsMessage | OrderAnswer} Message */

/**
 * An open connection to Ledge.
 * @typedef {object} Host
 * @property {(message: Message) => void} send
 * @property {() => boolean} isOpen False once Ledge has closed.
 * @property {() => void} close
 */

/**
 * @typedef {object} Browser
 * @property {(query: { state?: "in_progress", id?: number }) => Promise<DownloadItem[]>} search
 * @property {(id: number) => Promise<void>} pause
 * @property {(id: number) => Promise<void>} resume
 * @property {(id: number) => Promise<void>} cancel
 * @property {(receive: (message: unknown) => void) => Host} openHost
 * @property {() => number} now Milliseconds.
 * @property {(delay: number) => Promise<void>} wait
 */

const POLL_INTERVAL = 1000;
/** The second quiet poll gives the last message the time to leave before the connection closes. */
const QUIET_POLLS_BEFORE_STOP = 2;

export class DownloadFollower {
  /** @type {Browser} */
  #browser;
  /**
   * The unfinished downloads of the last list: the only ones that Ledge may give orders about.
   * @type {Map<number, Sample>}
   */
  #samples = new Map();
  #isPolling = false;
  #quietPolls = 0;

  /** @param {Browser} browser */
  constructor(browser) {
    this.#browser = browser;
  }

  /**
   * Polls until nothing downloads any more. A download that is paused meanwhile keeps the connection open, so that
   * Ledge can resume it. Does nothing but keep the polls going when they already run.
   * @returns {Promise<void>}
   */
  async follow() {
    this.#quietPolls = 0;
    if (this.#isPolling) {
      return;
    }
    this.#isPolling = true;
    /** @type {Host | undefined} */
    let host;
    try {
      while (this.#quietPolls < QUIET_POLLS_BEFORE_STOP) {
        this.#quietPolls += 1;
        const { items, transfers } = await this.#poll();
        if (items.some(isDownloading)) {
          host ??= this.#openHost();
        }
        if (items.some(isDownloading) || (host?.isOpen() && items.some(isUnfinished))) {
          this.#quietPolls = 0;
        }
        host?.send({ type: "downloads", items: transfers });
        await this.#browser.wait(POLL_INTERVAL);
      }
    } finally {
      host?.close();
      this.#samples.clear();
      this.#isPolling = false;
    }
  }

  /** @returns {Host} */
  #openHost() {
    const host = this.#browser.openHost(async (message) => {
      const order = parseOrder(message);
      if (order === undefined) {
        console.warn("Ledge sent an unknown message.");
        return;
      }
      const accepted = await this.#obey(order);
      host.send({ type: "answer", order: order.order, id: String(order.id), accepted });
    });
    return host;
  }

  /**
   * @param {Order} order
   * @returns {Promise<boolean>} False when the browser refuses, or when this download was not reported.
   */
  async #obey({ order, id }) {
    if (!this.#samples.has(id)) {
      return false;
    }
    try {
      await this.#browser[order](id);
      return true;
    } catch (error) {
      console.warn(`Cannot ${order} a download:`, error);
      return false;
    }
  }

  /** @returns {Promise<{ items: DownloadItem[], transfers: Transfer[] }>} */
  async #poll() {
    const running = await this.#browser.search({ state: "in_progress" });
    const items = [...running, ...(await this.#ended(running))];
    const now = this.#browser.now();
    const transfers = items.map((item) => toTransfer(item, this.#samples.get(item.id), now));
    this.#samples = new Map(
      running.map((item) => [item.id, { received: item.bytesReceived, at: now }]),
    );
    return { items, transfers };
  }

  /**
   * The downloads of the last poll that are over now. Each one is given once.
   * @param {DownloadItem[]} running
   * @returns {Promise<DownloadItem[]>}
   */
  async #ended(running) {
    const runningIds = new Set(running.map((item) => item.id));
    const endedIds = [...this.#samples.keys()].filter((id) => !runningIds.has(id));
    const found = await Promise.all(endedIds.map((id) => this.#browser.search({ id })));
    return found.flat().filter((item) => !isCancelled(item));
  }
}
