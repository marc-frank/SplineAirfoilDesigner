// The page's scripts, run by Node (tests/page.rs) in a page that has what
// they use of a browser: the files picked, IndexedDB, caches.
const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const script = (name) => fs.readFileSync(path.join(__dirname, "../../web", name), "utf8");
// Values of the page's realm, compared by what they hold.
const same = (a, b) => assert.deepStrictEqual(JSON.parse(JSON.stringify(a)), b);

// An IndexedDB of one store, whose content is the map `handles`.
function database(handles) {
  const later = (request) => (setImmediate(() => request.onsuccess && request.onsuccess()), request);
  const store = {
    getAllKeys: () => later({ result: [...handles.keys()].sort() }),
    getAll: () => later({ result: [...handles.keys()].sort().map((id) => handles.get(id)) }),
    get: (id) => later({ result: handles.get(id) }),
    put: (handle, id) => later({ result: handles.set(id, handle) && id }),
    delete: (id) => later({ result: handles.delete(id) && undefined }),
  };
  const transaction = () => {
    handles.asked = (handles.asked || 0) + 1;
    const tx = { objectStore: () => store };
    setTimeout(() => tx.oncomplete(), 5);
    return tx;
  };
  return { open: () => later({ result: { transaction } }) };
}

class Failure extends Error {
  constructor(name, message) {
    super(message);
    this.name = name;
  }
}

// A handle of the file `file` ({ name, text, modified, why }); each pick
// makes another.
const handleOf = (file) => ({
  kind: "file",
  name: file.name,
  file,
  isSameEntry: async (other) => other.file === file,
  queryPermission: async () => file.permission || "granted",
  requestPermission: async () => file.permission || "granted",
  createWritable: async () => {
    let text = "";
    return {
      write: async (bytes) => void (text += Buffer.from(bytes)),
      close: async () => void Object.assign(file, { text, modified: file.modified + 1 }),
      abort: async () => {},
    };
  },
  getFile: async () => {
    if (file.why) throw file.why;
    const bytes = Buffer.from(file.text);
    return { name: file.name, lastModified: file.modified, size: bytes.length, arrayBuffer: async () => bytes };
  },
});

const newFile = (name, text = "1 0") => ({ name, text, modified: 1 });

// The page once it is loaded: its files' functions, and what a test sets.
function page(handles = new Map(), extra = {}) {
  const listeners = {};
  const window = { addEventListener: (name, f) => (listeners[name] = f), ...extra };
  const sandbox = { window, indexedDB: database(handles), navigator: extra.navigator || {}, setTimeout, console, ...extra };
  vm.runInNewContext(script("fs.js"), sandbox);
  const pick = (...files) => (window.showOpenFilePicker = async () => files.map(handleOf));
  pick();
  return { files: window.splineAirfoilDesignerFiles, window, listeners, pick, handles };
}

const texts = (list) => Array.from(list, ({ name, bytes }) => [name, typeof bytes === "string" ? bytes : Buffer.from(bytes).toString()]);

test("a file keeps its id however often it is picked, also after a reload", async () => {
  const [wing, tail] = [newFile("wing.splineairfoil"), newFile("tail.splineairfoil")];
  const first = page();
  first.pick(wing);
  const [{ id }] = await first.files.open("", [], false);
  assert.strictEqual((await first.files.open("", [], false))[0].id, id);
  const again = page(first.handles);
  again.pick(wing);
  assert.strictEqual((await again.files.open("", [], false))[0].id, id);
  again.pick(tail);
  assert.notStrictEqual((await again.files.open("", [], false))[0].id, id);
  assert.strictEqual(first.handles.size, 2);
});

test("many files picked together do not ask for every stored file one by one", async () => {
  const handles = new Map(Array.from({ length: 100 }, (_, i) => ["old" + i, handleOf(newFile(`old${i}.dat`))]));
  const p = page(handles);
  p.pick(...Array.from({ length: 20 }, (_, i) => newFile(`new${i}.dat`)));
  assert.strictEqual((await p.files.open("", [], true)).length, 20);
  assert.ok(handles.asked <= 40, `${handles.asked} transactions for 20 files`);
  assert.strictEqual(handles.size, 120);
});

test("a file opens where the browser stores nothing", async () => {
  const p = page(new Map(), { indexedDB: undefined });
  p.pick(newFile("a.dat"));
  const [{ id }] = await p.files.open("", [], false);
  assert.strictEqual((await p.files.reopen(id)).name, "a.dat");
});

test("stored files not among the recent ones are forgotten, but work on in the page that has them", async () => {
  const handles = new Map(["old", "listed"].map((id) => [id, handleOf(newFile(id + ".dat"))]));
  const p = page(handles);
  p.pick(newFile("open.dat"));
  const [{ id }] = await p.files.open("", [], false);
  await p.files.forgetOthers(["listed"]);
  same([...handles.keys()].sort(), ["listed", id].sort());
  // Another page forgets it too: this one still has it.
  await page(handles).files.forgetOthers(["listed"]);
  same([...handles.keys()], ["listed"]);
  assert.strictEqual((await p.files.reopen(id)).id, id);
});

test("a recent file is gone, not allowed or not readable, and each is said", async () => {
  const files = {
    gone: { ...newFile("gone.dat"), why: new Failure("NotFoundError", "no such file") },
    refused: { ...newFile("refused.dat"), permission: "denied" },
    broken: { ...newFile("broken.dat"), why: new Failure("NotReadableError", "it is locked") },
  };
  const p = page(new Map(Object.entries(files).map(([id, f]) => [id, handleOf(f)])));
  assert.strictEqual(await p.files.reopen("gone"), null);
  assert.strictEqual(await p.files.reopen("never kept"), null);
  await assert.rejects(p.files.reopen("refused"), (e) => e === "the browser did not allow reading refused.dat");
  await assert.rejects(p.files.reopen("broken"), (e) => e === "it is locked");
});

test("one file that cannot be read leaves the others of a selection or a folder", async () => {
  const locked = { ...newFile("b.dat"), why: new Failure("NotReadableError", "it is locked") };
  const files = [newFile("a.dat"), locked, newFile("c.dat", "0 0")];
  const read = [["a.dat", "1 0"], ["b.dat", "it is locked"], ["c.dat", "0 0"]];
  const p = page();
  p.pick(...files);
  same(texts(await p.files.open("", [], true)), read);
  const entries = async function* () {
    for (const f of files) yield [f.name, handleOf(f)];
  };
  p.window.showDirectoryPicker = async () => ({ name: "uiuc", entries });
  const folder = await p.files.openFolder();
  same(texts(Array.from(folder.files, ([name, bytes]) => ({ name, bytes }))), read);
  // A folder dropped on the page.
  const entry = (f) => ({ isFile: true, name: f.name, file: (ok, no) => handleOf(f).getFile().then(ok, no) });
  const batches = [files.map(entry), []];
  const dropped = { isDirectory: true, name: "uiuc", createReader: () => ({ readEntries: (ok) => ok(batches.shift()) }) };
  p.listeners.drop({ dataTransfer: { items: [{ kind: "file", webkitGetAsEntry: () => dropped }] } });
  const [[name, promise]] = p.files.takeDroppedFolders();
  assert.strictEqual(name, "uiuc");
  same(texts(Array.from(await promise, ([name, bytes]) => ({ name, bytes }))), read);
});

test("a save sees a change since the project was opened, also where the file was picked again and not opened", async () => {
  const file = newFile("wing.splineairfoil", "mine");
  const p = page();
  p.pick(file);
  const [{ id }] = await p.files.open("", [], false);
  p.files.opened(id);
  const save = async (replace) => {
    const token = p.files.beginSave(id, file.name, "", [], replace);
    p.files.writeChunk(token, Buffer.from("saved"));
    return p.files.endSave(token);
  };
  same(await save(false), { id, name: file.name });
  Object.assign(file, { text: "another program's", modified: 9 });
  await p.files.open("", [], false);
  same(await save(false), { changed: true });
  assert.strictEqual(file.text, "another program's");
  // Opened, what was read is what the page has.
  p.files.opened(id);
  same(await save(false), { id, name: file.name });
});

test("a file saved to a place the picker asks for says when the browser left it empty", async () => {
  const p = page();
  const file = newFile("wing.step", "old");
  // Chrome and Edge empty the file as it is chosen.
  p.window.showSaveFilePicker = async () => handleOf(Object.assign(file, { text: "" }));
  const save = () => {
    const token = p.files.beginSave(null, "wing.step", "", [], true);
    p.files.writeChunk(token, Buffer.from("new"));
    return p.files.endSave(token);
  };
  assert.strictEqual((await save()).name, "wing.step");
  assert.strictEqual(file.text, "new");
  const full = { ...handleOf(file), createWritable: async () => ({ write: async () => { throw new Error("the disk is full"); }, abort: async () => {} }) };
  p.window.showSaveFilePicker = async () => full;
  await assert.rejects(save(), (e) => e.why === "the disk is full" && e.emptied === "wing.step");
  p.window.showSaveFilePicker = async () => {
    throw new Failure("AbortError", "closed");
  };
  assert.strictEqual(await save(), null);
});

test("a download that cannot be made fails its save", () => {
  const p = page(new Map(), {
    Blob: function () {
      throw new Error("no memory");
    },
    URL,
  });
  delete p.window.showOpenFilePicker;
  const token = p.files.beginSave(null, "wing.splineairfoil", "", [], false);
  assert.strictEqual(p.files.writeChunk(token, Buffer.from("x")), 0);
  assert.throws(() => p.files.endSave(token), /no memory/);
});

test("the clipboard's text, or a rejection where there is none to read", async () => {
  const readText = async () => "0 1";
  assert.strictEqual(await page(new Map(), { navigator: { clipboard: { readText } } }).files.readClipboard(), "0 1");
  await assert.rejects(page().files.readClipboard());
});

test("the page keeps the letters of the app's menus with Alt, and no other", () => {
  const p = page();
  const kept = (key, held = { altKey: true }) => {
    let prevented = false;
    p.listeners.keydown({ key, ...held, preventDefault: () => (prevented = true) });
    return prevented;
  };
  assert.ok(!kept("d"));
  p.window.splineAirfoilDesignerMenuLetters = ["d", "b"];
  assert.ok(kept("d") && kept("B"));
  assert.ok(!kept("f") && !kept("Tab") && !kept("d", {}));
  assert.ok(!kept("d", { altKey: true, ctrlKey: true }), "AltGr writes a character");
});

// A browser's caches, and the site's worker (web/sw.js) as a release
// registers it; `network(name)` answers a file, or throws.
function site(network) {
  const stores = new Map();
  const nameOf = (request) => new URL(typeof request === "string" ? request : request.url, "https://site/").pathname;
  const caches = {
    open: async (name) => {
      if (!stores.has(name)) stores.set(name, new Map());
      const files = stores.get(name);
      return {
        addAll: async (requests) => {
          const all = await Promise.all(requests.map(async (r) => [nameOf(r), await network(nameOf(r))]));
          all.forEach(([name, text]) => files.set(name, text));
        },
        put: async (request, text) => void files.set(nameOf(request), text),
        match: async (request) => files.get(nameOf(request)),
      };
    },
    keys: async () => [...stores.keys()],
    delete: async (name) => stores.delete(name),
    match: async (request) => [...stores.values()].map((files) => files.get(nameOf(request))).find(Boolean),
  };
  const worker = (version) => {
    const listeners = {};
    const self = {
      location: { search: "?" + version, origin: "https://site" },
      addEventListener: (name, f) => (listeners[name] = f),
      skipWaiting: async () => {},
      clients: { claim: async () => {} },
    };
    const Request = function (name) {
      this.url = new URL(name, "https://site/").href;
    };
    const fetch = async (request) => network(nameOf(request));
    vm.runInNewContext(script("sw.js"), { self, caches, fetch, URL, Request, Response: { error: () => "error" } });
    const waits = async (name) => {
      let promise;
      listeners[name]({ waitUntil: (p) => (promise = p) });
      await promise;
    };
    return {
      install: () => waits("install"),
      activate: () => waits("activate"),
      get: (name) => new Promise((answer) => listeners.fetch({ request: { method: "GET", url: "https://site/" + name }, respondWith: answer })),
    };
  };
  return { stores, caches, worker };
}

test("offline the page is of one release, also where the next one's install is broken off", async () => {
  let network = async () => "0.3.0";
  const s = site((name) => network(name));
  await s.caches.open("another page's");
  const old = s.worker("0.3.0");
  await old.install();
  await old.activate();

  network = async (name) => {
    if (name.endsWith(".wasm")) throw new Error("offline");
    return "0.3.1";
  };
  const next = s.worker("0.3.1");
  await assert.rejects(next.install());
  assert.strictEqual(await old.get("index.html"), "0.3.1", "online the page is the new one");
  const offline = async () => {
    throw new Error("offline");
  };
  network = offline;
  for (const name of ["index.html", "SplineAirfoilDesigner.js", "SplineAirfoilDesigner_bg.wasm"]) {
    assert.strictEqual(await old.get(name), "0.3.0", name);
  }

  network = async () => "0.3.1";
  await next.install();
  await next.activate();
  network = offline;
  assert.strictEqual(await next.get("index.html"), "0.3.1");
  assert.deepStrictEqual([...s.stores.keys()].sort(), ["SplineAirfoilDesigner?0.3.1", "another page's"]);
});
