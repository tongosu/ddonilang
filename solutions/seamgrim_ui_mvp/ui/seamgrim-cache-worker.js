// Transition existing visitors to normal HTTP caching. New pages never register this worker.
self.addEventListener('install', event => event.waitUntil(self.skipWaiting()));
self.addEventListener('activate', event => event.waitUntil((async () => {
  try {
    for (const name of await caches.keys()) {
      if (name.startsWith('seamgrim-static-')) await caches.delete(name);
    }
  } finally {
    await self.registration.unregister();
  }
})()));
