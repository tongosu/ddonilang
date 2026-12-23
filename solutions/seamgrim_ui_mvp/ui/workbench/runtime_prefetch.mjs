const listeners = new Set();
let progress = navigator.serviceWorker ? 0 : null;

function update(value) {
  if (progress === value) return;
  progress = value;
  for (const listener of listeners) listener();
}

export function startRuntimePrefetch(worker) {
  if (!worker) {
    update(null);
    return;
  }
  const channel = new MessageChannel();
  let timer;
  function finish() {
    clearTimeout(timer);
    channel.port1.close();
    update(null);
  }
  // Registration can initially be controlled by the preceding release.
  timer = setTimeout(finish, 2000);
  channel.port1.onmessage = ({ data }) => {
    if (data?.done || data?.failed) {
      finish();
    } else if (Number.isInteger(data?.percent) && data.percent >= 0 && data.percent < 100) {
      clearTimeout(timer);
      timer = setTimeout(finish, 30000);
      update(data.percent);
    }
  };
  try {
    worker.postMessage('prefetch-seamgrim-runtime', [channel.port2]);
  } catch {
    finish();
  }
}

export function readRuntimePrefetchProgress() { return progress; }

export function onRuntimePrefetchProgress(listener) {
  listeners.add(listener);
}
