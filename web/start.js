const canvas = document.getElementById("house-3d");
const status = document.getElementById("status");
let hasStarted = false;

function showError(text) {
  status.className = "";
  status.textContent = text;
  status.hidden = false;
}

function showCrash(error) {
  if (!hasStarted) {
    showError("House 3D could not start. Reload the page to try again.");
  } else if (error instanceof WebAssembly.RuntimeError) {
    showError("House 3D stopped because of an error. Reload the page to start again.");
  }
}

// why: the app reports no start of its own, and asking for a texture to draw on means the first frame
function hideStatusAtFirstFrame() {
  const context = GPUCanvasContext.prototype;
  const getCurrentTexture = context.getCurrentTexture;
  context.getCurrentTexture = function () {
    context.getCurrentTexture = getCurrentTexture;
    hasStarted = true;
    status.hidden = true;
    canvas.focus();
    return getCurrentTexture.call(this);
  };
}

async function start() {
  const adapter = await navigator.gpu?.requestAdapter();
  if (!adapter) {
    showError(
      navigator.gpu
        ? "House 3D needs WebGPU, but this browser found no graphics card that it can use. Turn on hardware acceleration in its settings, or try another browser or computer."
        : "House 3D needs WebGPU, which this browser does not offer. Try the newest version of Chrome, Edge or Safari.",
    );
    return;
  }
  hideStatusAtFirstFrame();
  const { default: init } = await import("./build/house-3d.js");
  await init();
}

// why: the app would block shortcuts such as reload, and macOS never reports the release of their letter
function leaveShortcutsToBrowser(event) {
  if (event.metaKey || event.ctrlKey) {
    event.stopPropagation();
  }
}

addEventListener("keydown", leaveShortcutsToBrowser, { capture: true });
addEventListener("error", (event) => showCrash(event.error));
addEventListener("unhandledrejection", (event) => showCrash(event.reason));
status.className = "loading";
start().catch((error) => {
  console.error(error);
  showCrash(error);
});
