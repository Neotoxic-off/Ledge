// @ts-check
import assert from "node:assert/strict";
import { test } from "node:test";

import { parseOrder } from "./orders.js";

test("the three orders are read", () => {
  for (const order of ["pause", "resume", "cancel"]) {
    assert.deepEqual(parseOrder({ type: "order", order, id: "7" }), { order, id: 7 });
  }
});

test("anything else is refused", () => {
  const messages = [
    undefined,
    null,
    "pause",
    [],
    {},
    { type: "downloads", order: "pause", id: "7" },
    { type: "order", order: "open", id: "7" },
    { type: "order", order: "removeFile", id: "7" },
    { type: "order", order: "constructor", id: "7" },
    { type: "order", order: ["pause"], id: "7" },
    { type: "order", order: "pause" },
    { type: "order", order: "pause", id: 7 },
    { type: "order", order: "pause", id: "" },
    { type: "order", order: "pause", id: "-7" },
    { type: "order", order: "pause", id: "7\n" },
    { type: "order", order: "pause", id: "1234567890123456" },
  ];
  for (const message of messages) {
    assert.equal(parseOrder(message), undefined, JSON.stringify(message));
  }
});
