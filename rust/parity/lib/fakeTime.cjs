/**
 * Freeze Date.now (and stub setInterval) on the Node side, matching the Rust side's test
 * clock, so time-dependent modules can be compared step by step.
 */
const realNow = Date.now;
const realSetInterval = global.setInterval;
let fixed = null;

function install() {
  Date.now = () => (fixed == null ? realNow() : fixed);
  // Timers would fire between steps at real-time moments the Rust side can't reproduce;
  // the Rust port exposes the timer body as an explicit step instead.
  global.setInterval = () => ({ unref() {}, ref() {}, [Symbol.toPrimitive]: () => 0 });
}

function uninstall() {
  Date.now = realNow;
  global.setInterval = realSetInterval;
  fixed = null;
}

function setNow(ms) {
  fixed = ms;
}

function withNow(ms, fn) {
  const prev = fixed;
  fixed = ms;
  try {
    return fn();
  } finally {
    fixed = prev;
  }
}

const fakeApp = (dir) => ({ getPath: () => dir });

module.exports = { install, uninstall, setNow, withNow, fakeApp };
