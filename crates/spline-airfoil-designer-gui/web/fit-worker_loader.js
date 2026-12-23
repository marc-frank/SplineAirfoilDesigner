// Starts the fitting worker (crates/spline-airfoil-designer-worker) from the
// files Trunk builds. A failure to fetch or run its WebAssembly rejects a
// promise, which the page is not told of: thrown again outside the promise,
// it is an error of the worker, as one of importScripts is, and reaches the
// page's onerror (src/job.rs).
importScripts("./fit-worker.js");
wasm_bindgen({ module_or_path: "./fit-worker_bg.wasm" }).catch((error) =>
  setTimeout(() => {
    throw error;
  }),
);
