// @ts-check
import assert from "node:assert/strict";
import { test } from "node:test";

import { DownloadFollower } from "./follower.js";

/** @import { DownloadsMessage, Message } from "./follower.js" */
/** @import { OrderAnswer } from "./orders.js" */
/** @import { DownloadItem } from "./progress.js" */

/**
 * @param {number} bytesReceived
 * @param {Partial<DownloadItem>} [changes]
 * @returns {DownloadItem}
 */
function download(bytesReceived, changes) {
  return {
    id: 1,
    filename: "/tmp/file.zip",
    bytesReceived,
    totalBytes: 300,
    state: "in_progress",
    paused: false,
    ...changes,
  };
}

/** A browser whose downloads change at every poll as `polls` says, then stay as in the last one. */
class FakeBrowser {
  /** @type {DownloadsMessage[]} */
  messages = [];
  /** @type {OrderAnswer[]} */
  answers = [];
  /** @type {[string, number][]} */
  obeyed = [];
  /** @type {(message: unknown) => void} */
  order = () => {};
  isOpen = true;
  /** @type {(poll: number) => void} Called at the end of each poll. */
  onWait = () => {};
  opened = 0;
  closed = 0;
  waits = 0;
  #polls;

  /** @param {DownloadItem[][]} polls */
  constructor(polls) {
    this.#polls = polls;
  }

  /**
   * @param {{ state?: "in_progress", id?: number }} query
   * @returns {Promise<DownloadItem[]>}
   */
  search = async (query) => {
    const items = this.#polls[Math.min(this.waits, this.#polls.length - 1)] ?? [];
    return items.filter((item) =>
      query.id === undefined ? item.state === query.state : item.id === query.id,
    );
  };

  /** @param {number} id */
  pause = async (id) => {
    this.obeyed.push(["pause", id]);
  };

  /** @param {number} id */
  resume = async (id) => {
    this.obeyed.push(["resume", id]);
  };

  /** @returns {Promise<void>} */
  cancel = async () => {
    throw new Error("refused by the browser");
  };

  /** @param {(message: unknown) => void} receive */
  openHost = (receive) => {
    this.opened += 1;
    this.order = receive;
    return {
      /** @param {Message} message */
      send: (message) => {
        if (message.type === "answer") {
          this.answers.push(message);
        } else {
          this.messages.push(message);
        }
      },
      isOpen: () => this.isOpen,
      close: () => {
        this.closed += 1;
      },
    };
  };

  now = () => this.waits * 1000;

  /**
   * @param {number} delay
   * @returns {Promise<void>}
   */
  wait = async (delay) => {
    assert.equal(delay, 1000);
    this.waits += 1;
    this.onWait(this.waits);
  };
}

test("a download is followed until it ends, then the polls stop", async () => {
  const complete = download(300, { state: "complete" });
  const browser = new FakeBrowser([[download(100)], [download(250)], [complete]]);
  await new DownloadFollower(browser).follow();
  const seen = browser.messages.map(({ items }) =>
    items.map(({ received, speed, state }) => [received, speed, state]),
  );
  assert.deepEqual(seen, [
    [[100, 0, "downloading"]],
    [[250, 150, "downloading"]],
    [[300, 0, "completed"]],
    [],
  ]);
  assert.equal(browser.waits, 4);
  assert.deepEqual([browser.opened, browser.closed], [1, 1]);
});

test("nothing is opened when nothing downloads", async () => {
  const browser = new FakeBrowser([[download(100, { paused: true })]]);
  await new DownloadFollower(browser).follow();
  assert.equal(browser.opened, 0);
  assert.equal(browser.waits, 2);
});

test("a paused download keeps the connection until it is gone", async () => {
  const paused = [download(100, { paused: true })];
  const browser = new FakeBrowser([[download(100)], paused, paused, paused, []]);
  await new DownloadFollower(browser).follow();
  const states = browser.messages.map(({ items }) => items.map(({ state }) => state));
  assert.deepEqual(states, [["downloading"], ["paused"], ["paused"], ["paused"], [], []]);
  assert.equal(browser.closed, 1);
});

test("a paused download ends the polls when Ledge has closed", async () => {
  const browser = new FakeBrowser([[download(100)], [download(100, { paused: true })]]);
  browser.isOpen = false;
  await new DownloadFollower(browser).follow();
  assert.equal(browser.waits, 3);
});

test("orders are obeyed for reported downloads only, and answered", async () => {
  const browser = new FakeBrowser([[download(100)], [download(200)], []]);
  browser.onWait = (poll) => {
    if (poll === 1) {
      browser.order({ type: "order", order: "pause", id: "1" });
      browser.order({ type: "order", order: "pause", id: "2" });
      browser.order({ type: "order", order: "cancel", id: "1" });
      browser.order({ type: "order", order: "open", id: "1" });
    }
  };
  await new DownloadFollower(browser).follow();
  assert.deepEqual(browser.obeyed, [["pause", 1]]);
  const answers = new Set(browser.answers.map(({ order, id, accepted }) => `${order} ${id} ${accepted}`));
  assert.deepEqual(answers, new Set(["pause 1 true", "pause 2 false", "cancel 1 false"]));
  assert.equal(browser.answers.length, 3);
});

test("a cancelled download disappears", async () => {
  const cancelled = download(100, { state: "interrupted", error: "USER_CANCELED" });
  const browser = new FakeBrowser([[download(100)], [cancelled]]);
  await new DownloadFollower(browser).follow();
  assert.deepEqual(browser.messages.at(1)?.items, []);
});

test("two calls share one series of polls", async () => {
  const complete = download(300, { state: "complete" });
  const browser = new FakeBrowser([[download(100)], [complete]]);
  const follower = new DownloadFollower(browser);
  await Promise.all([follower.follow(), follower.follow()]);
  assert.equal(browser.opened, 1);
});

test("the connection closes and the follower works again after a failure", async () => {
  const browser = new FakeBrowser([[download(100)], []]);
  const search = browser.search;
  browser.search = async (query) => {
    if (browser.waits === 1) {
      browser.waits += 1;
      throw new Error("browser failure");
    }
    return search(query);
  };
  const follower = new DownloadFollower(browser);
  await assert.rejects(follower.follow(), { message: "browser failure" });
  assert.equal(browser.closed, 1);
  await follower.follow();
  assert.equal(browser.closed, 1);
});
