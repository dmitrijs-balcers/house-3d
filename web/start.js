import { letSafariReadShaders } from "./safari_shaders.js";

const APP_SCRIPT = "./build/house-3d.js";
const APP_MODULE = "./build/house-3d_bg.wasm";
const STALL_MS = 15_000;

const DOWNLOADING = "Downloading the house…";
const STALLED = "The download is taking longer than usual. Check your connection or reload the page.";
const STARTING = "Building the house…";
const NOT_DOWNLOADED = "House 3D could not be downloaded. Check your connection and try again.";
const NOT_STARTED = "House 3D could not start. Reload the page to try again.";
const STOPPED = "House 3D stopped because of an error. Reload the page to start again. Your changes are lost.";
const INSECURE = "House 3D needs a secure connection. Open this page with https.";
const NO_WEBGPU =
  "House 3D needs WebGPU, which this browser does not offer. Use a current Chrome or Edge, or Safari on macOS 26, iOS 26 or newer.";
const NO_GRAPHICS_CARD =
  "House 3D needs WebGPU, but this browser found no graphics card that it can use. Turn on hardware acceleration in its settings, or try another browser or computer.";
const LOADING_ASSETS = "Loading textures and furniture…";
const MISSING_ASSETS = "Some textures or furniture did not load. Reload the page to try again.";

const canvas = document.getElementById("house-3d");
const status = document.getElementById("status");
const message = document.getElementById("message");
const progress = document.getElementById("progress");
const reload = document.getElementById("reload");
const note = document.getElementById("note");

let phase = "downloading";
let stallTimer;

function fail(text, { canReload = true } = {}) {
  // why: one crash causes others, and the first one names the reason
  if (phase === "failed") {
    return;
  }
  phase = "failed";
  clearTimeout(stallTimer);
  message.setAttribute("role", "alert");
  message.textContent = text;
  progress.hidden = true;
  reload.hidden = !canReload;
  note.hidden = true;
  status.hidden = false;
}

function failInPhase() {
  const texts = { downloading: NOT_DOWNLOADED, starting: NOT_STARTED, running: STOPPED };
  fail(texts[phase]);
}

// why: extensions and resize notices report errors here too, and a full stack is a RangeError
function isAppCrash(error) {
  return (
    error instanceof WebAssembly.RuntimeError ||
    error instanceof RangeError ||
    String(error?.stack).includes("/build/house-3d")
  );
}

function failOnCrash(error) {
  if (isAppCrash(error)) {
    failInPhase();
  }
}

// why: the app reports no start of its own, and asking for a texture to draw on means the first frame
function showHouseAtFirstFrame() {
  const context = GPUCanvasContext.prototype;
  const getCurrentTexture = context.getCurrentTexture;
  context.getCurrentTexture = function () {
    context.getCurrentTexture = getCurrentTexture;
    if (phase !== "failed") {
      phase = "running";
      status.hidden = true;
      canvas.focus();
    }
    return getCurrentTexture.call(this);
  };
}

function watchGraphicsErrors() {
  const adapter = GPUAdapter.prototype;
  const requestDevice = adapter.requestDevice;
  adapter.requestDevice = async function (descriptor) {
    const device = await requestDevice.call(this, descriptor);
    device.addEventListener("uncapturederror", () => {
      // why: Bevy sets this handler when it is ready, and quits after any error that reaches it
      if (device.onuncapturederror) {
        failInPhase();
      }
    });
    device.lost.then(({ reason }) => {
      if (reason !== "destroyed") {
        failInPhase();
      }
    });
    return device;
  };
}

// why: the app only logs a missing file, and then leaves out the wall or furniture that needs it
function watchAssets() {
  const fetchFile = window.fetch;
  let loading = 0;
  let hasMissing = false;

  function update(change) {
    loading += change;
    note.textContent = hasMissing ? MISSING_ASSETS : LOADING_ASSETS;
    note.hidden = phase === "failed" || (loading === 0 && !hasMissing);
  }

  window.fetch = async function (...request) {
    update(1);
    try {
      const response = await fetchFile.apply(window, request);
      hasMissing ||= !response.ok;
      const contents = await response.arrayBuffer();
      return new Response(contents, response);
    } catch (error) {
      hasMissing = true;
      throw error;
    } finally {
      update(-1);
    }
  };
}

function expectBytes() {
  clearTimeout(stallTimer);
  message.textContent = DOWNLOADING;
  reload.hidden = true;
  stallTimer = setTimeout(() => {
    message.textContent = STALLED;
    reload.hidden = false;
  }, STALL_MS);
}

async function download(url) {
  expectBytes();
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`${url} answered ${response.status}`);
  }
  // why: Content-Length counts compressed bytes, so the build writes the full size into the page
  const size = Number(progress.dataset.bytes);
  let received = 0;
  const counted = response.body.pipeThrough(
    new TransformStream({
      transform(chunk, controller) {
        expectBytes();
        received += chunk.length;
        if (size) {
          progress.value = Math.min(received / size, 1);
        }
        controller.enqueue(chunk);
      },
      flush() {
        clearTimeout(stallTimer);
        phase = "starting";
        progress.removeAttribute("value");
        message.textContent = STARTING;
      },
    }),
  );
  return new Response(counted, { headers: response.headers });
}

async function start() {
  if (!isSecureContext) {
    fail(INSECURE, { canReload: false });
    return;
  }
  if (!navigator.gpu) {
    fail(NO_WEBGPU, { canReload: false });
    return;
  }
  if (!(await navigator.gpu.requestAdapter())) {
    fail(NO_GRAPHICS_CARD, { canReload: false });
    return;
  }
  letSafariReadShaders();
  watchGraphicsErrors();
  showHouseAtFirstFrame();
  const { default: init } = await import(APP_SCRIPT);
  const app = await download(APP_MODULE);
  watchAssets();
  await init({ module_or_path: app });
}

// why: the app undoes with Z, and has to know that Command or Control is held
function isForUndo(event) {
  const isModifier = event.key === "Meta" || event.key === "Control";
  return isModifier || (event.code === "KeyZ" && !event.altKey && !event.shiftKey);
}

// why: the app would block browser shortcuts such as reload, and macOS never reports the release of a letter pressed with Command
function leaveShortcutsToBrowser(event) {
  const isShortcut =
    event.metaKey || event.ctrlKey || event.altKey || /^F\d+$/.test(event.key);
  if (isShortcut && !isForUndo(event)) {
    event.stopPropagation();
  }
}

addEventListener("keydown", leaveShortcutsToBrowser, { capture: true });
addEventListener("error", (event) => failOnCrash(event.error));
addEventListener("unhandledrejection", (event) => failOnCrash(event.reason));
reload.addEventListener("click", () => location.reload());
start().catch((error) => {
  console.error(error);
  failInPhase();
});
