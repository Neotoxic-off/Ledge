// @ts-check
import assert from "node:assert/strict";
import { test } from "node:test";

import { isResumption, toTransfer } from "./progress.js";

/** @import { DownloadItem } from "./progress.js" */

/**
 * @param {Partial<DownloadItem>} [changes]
 * @returns {DownloadItem}
 */
function download(changes) {
  return {
    id: 7,
    filename: "C:\\Users\\me\\file.zip",
    bytesReceived: 500,
    totalBytes: 1000,
    state: "in_progress",
    paused: false,
    ...changes,
  };
}

test("a running download gives its base name, sizes and speed", () => {
  const transfer = toTransfer(download(), { received: 100, at: 1000 }, 1500);
  assert.deepEqual(transfer, {
    id: "7",
    name: "file.zip",
    received: 500,
    total: 1000,
    speed: 800,
    state: "downloading",
  });
});

test("the speed is zero without progress, time or a previous sample", () => {
  for (const previous of [undefined, { received: 100, at: 2000 }, { received: 600, at: 1000 }]) {
    assert.equal(toTransfer(download(), previous, 2000).speed, 0);
  }
});

test("an unknown size is null", () => {
  assert.equal(toTransfer(download({ totalBytes: -1 }), undefined, 0).total, null);
});

test("names come from Windows and Unix paths, with a fallback", () => {
  const paths = ["/home/me/a.zip", "D:\\b.zip", ""];
  const names = paths.map((filename) => toTransfer(download({ filename }), undefined, 0).name);
  assert.deepEqual(names, ["a.zip", "b.zip", "Download"]);
});

test("every browser state has a transfer state", () => {
  const states = [
    toTransfer(download({ paused: true }), undefined, 0).state,
    toTransfer(download({ state: "complete" }), undefined, 0).state,
    toTransfer(download({ state: "interrupted" }), undefined, 0).state,
  ];
  assert.deepEqual(states, ["paused", "completed", "failed"]);
});

test("only a resumed download restarts the polls", () => {
  assert.equal(isResumption({ paused: { current: false } }), true);
  assert.equal(isResumption({ state: { current: "in_progress" } }), true);
  assert.equal(isResumption({ paused: { current: true } }), false);
  assert.equal(isResumption({ state: { current: "complete" } }), false);
  assert.equal(isResumption({}), false);
});
