import { createWasmLoader } from '../wasm_runtime_loader.js';

// 낱말 카드를 읽고 확인하는 일꾼. 확인은 오래 걸릴 수 있어 화면과 따로 돌고, 멈추면 일꾼을 통째로 버린다.
const loader = createWasmLoader({ modulePath: './wasm/ddonirang_tool.js', artifactManifestRequired: true, requiredExports: [] });
self.onmessage = async ({ data }) => {
  const { id, source, path, word } = data;
  try {
    const engine = await loader.ensureModule();
    if (typeof engine.wasm_help_cards_json !== 'function' || typeof engine.wasm_help_check_json !== 'function') {
      self.postMessage({ id, unsupported: true });
      return;
    }
    const text = word === undefined ? engine.wasm_help_cards_json(source, path) : engine.wasm_help_check_json(source, path, word);
    self.postMessage({ id, value: JSON.parse(text) });
  } catch (error) {
    self.postMessage({ id, error: String(error?.message ?? error) });
  }
};
