/* global self, caches */
/* Retire legacy responses and photos that may have been withdrawn. */
self.addEventListener("activate", (event) => {
  event.waitUntil(
    Promise.all([caches.delete("api-cache"), caches.delete("r2-images")]),
  );
});
