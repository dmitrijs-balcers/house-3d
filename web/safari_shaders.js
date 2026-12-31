function endOfBlock(code, from) {
  let depth = 0;
  for (let at = from; at < code.length; at += 1) {
    if (code[at] === "{") {
      depth += 1;
    } else if (code[at] === "}") {
      depth -= 1;
      if (depth < 0) {
        return at;
      }
    }
  }
  return code.length;
}

function withoutTextureAliases(code) {
  const resources = new Set(
    [...code.matchAll(/\bvar\s+(\w+)\s*:\s*(?:texture_|sampler)/g)].map(([, name]) => name),
  );
  const aliases = [...code.matchAll(/\blet\s+(\w+)\s*=\s*(\w+)\s*;/g)].filter(([, , value]) =>
    resources.has(value),
  );
  let result = code;
  // why: from last to first, the positions of the aliases still to come stay right
  for (const { 0: declaration, 1: alias, 2: resource, index } of aliases.reverse()) {
    const start = index + declaration.length;
    const end = endOfBlock(result, start);
    const uses = new RegExp(`(?<![\\w.])${alias}\\b`, "g");
    result = result.slice(0, index) + result.slice(start, end).replace(uses, resource) + result.slice(end);
  }
  return result;
}

// why: Bevy 0.20 names textures with "let", which Safari 27 rejects, so delete this file once Bevy has pull request 26780
export function letSafariReadShaders() {
  if (navigator.gpu.wgslLanguageFeatures?.has("texture_and_sampler_let")) {
    return;
  }
  const device = GPUDevice.prototype;
  const createShaderModule = device.createShaderModule;
  device.createShaderModule = function (descriptor) {
    return createShaderModule.call(this, {
      ...descriptor,
      code: withoutTextureAliases(descriptor.code),
    });
  };
}
