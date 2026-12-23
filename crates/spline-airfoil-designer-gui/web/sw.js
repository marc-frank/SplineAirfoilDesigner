// Offline use of the browser version (registered by fs.js, workOffline, with
// the app's version in the address).
//
// Network first: online, every file is fetched fresh (revalidated), so a new
// release shows at the next load. Each release keeps its files in a cache of
// its own, at install, whole or not at all: offline the app is of one
// release, and an install that is broken off leaves the release before. A
// page left open over a release starts its next fitting worker from the new
// one; the worker names its version, and the page gives it no fit (src/job.rs).
const CACHES = "SplineAirfoilDesigner";
const CACHE = CACHES + self.location.search;
const FILES = [
  "./",
  "index.html",
  "SplineAirfoilDesigner.js",
  "SplineAirfoilDesigner_bg.wasm",
  "fit-worker.js",
  "fit-worker_bg.wasm",
  "fit-worker_loader.js",
  "fs.js",
  "manifest.webmanifest",
  "app_icon.png",
];

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll(FILES.map((f) => new Request(f, { cache: "no-cache" }))))
      .then(() => self.skipWaiting()),
  );
});

// This release's files are whole: those of the others go.
self.addEventListener("activate", (event) =>
  event.waitUntil(
    caches
      .keys()
      .then((names) => Promise.all(names.filter((n) => n.startsWith(CACHES) && n !== CACHE).map((n) => caches.delete(n))))
      .then(() => self.clients.claim()),
  ),
);

self.addEventListener("fetch", (event) => {
  const request = event.request;
  if (request.method !== "GET" || new URL(request.url).origin !== self.location.origin) return;
  event.respondWith(
    fetch(request, { cache: "no-cache" }).catch(() =>
      caches
        .open(CACHE)
        .then((cache) => cache.match(request, { ignoreSearch: true }))
        .then((hit) => hit || Response.error()),
    ),
  );
});
