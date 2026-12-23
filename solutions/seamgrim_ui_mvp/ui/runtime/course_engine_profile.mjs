export const STARTER_PATH = "./wasm/starter/ddonirang_tool.js";
export const STARTER_TAG = "starter-course-maegim-440e7ff2570987c8";
const COURSE_SOURCES = new Set([
  "00c53fe5bca8271f0a04991c278649d1dcc7e8a576b372e19104e8017963b341",
  "0f3258f02582e7dd8ea4fc6fb9a5eda964336dc67a01bfb6b8ec83cc48850e99",
  "2e39c0e1f19176da9d459265190ea395f06c2cf3851709b8ab796b53c6194ce7",
  "8065521d7610d8c9a0db828ac8a197cb7773897dcf6120826c84299e899531bb",
  "866edd0d621707965965b6bcde68f431b85b45a304f34f821f328cff56abfed2",
  "cab878cdb2434af9f7a5e5cd8e4c109023cc20d1207e0d0d48afc4b085b59ac4",
  "cae7a821d73a21f8977761a77407283b124580f9594ad7ac2ee2f049d229a3ed",
  "f805d4ce9b34f0ccc71157b70e9f1b8bfa06b1b8adfd736c44cf93cd691637f1",
  "38cd5a97133afc7fdc696b9b0144767c852637ad7cc4d96c745ee19d7a9b917d",
  "6431dc69a247d9dbb76b69132d50d94b8d2f4b13d369281bad9ba99c708cb32a",
  "7177c89ff4699b45e8fb908b7d1207a89134f8e766a84e8c47fb2437d62d2ba4",
  "7bd626c4326529acc06aff64564a1c03d705d532c5758fe113f8019ae1457027",
  "9341a31fb74d9583b279b0084711069ce90f5000a073cc17d0d880186f50d1fe",
  "96d7f5ddc27d57f5f303721f20aaa4005ad5eb47428dec4c34c51b37634048b7",
  "a4700844bc7c8f15b65459387ecc360a7bd38ee3b32083c78ebccd746881e315",
  "a486be9344728a8051d249a316f08195ce76da206115d802803bd7a4054ffc9c",
  "b90c88da98a12cb8268a6afde6b293c59c51e5882a5d6e6fdfedcd1cc1b7814b",
  "bf87bbf021acd3d6a754f9905a92d88a67edb690bfd1a7f2ee8d328cf309d46a",
  "c832dd29cb088cd414f81048f4a1f1882b2124f93fe633f8cc1056bd23df411f",
  "cbac360a23ee8abe3b4b5aa7a58842d2b5208dbd21fc34a7807c0290f2bcbec3",
  "ccf7b5df846cee555fba6cc5a25239ee285bbdd93ba607e0888bbab8d6b31aa7",
  "e1b1b9edbe25946aa97282bee159c2b6b6ceb79e0f23e668f292479f164b6434",
  "f147df5f1f6a55f5398970ec17e20c512e6c3ed6c39a0e5d7158bfa037c213c7",
  "f8ea641d4dbea7cd663200372e69e64ddd329382a7a3d1ba491011781e67caf4"
]);

export async function canUseCourseEngine(source, profile) {
  if (profile !== "v1-core-v25" || typeof source !== "string" || !globalThis.crypto?.subtle) return false;
  const hash = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(source));
  const sha256 = Array.from(new Uint8Array(hash), b => b.toString(16).padStart(2, "0")).join("");
  return COURSE_SOURCES.has(sha256);
}


export function canUseCourseSession(options = {}) {
  return !options.requiresFullRuntime && !options.projectRuntimeArtifactText
    && !options.savedProjectArtifactText && !options.nominalSourceArtifactText
    && !options.authoredArtifactText && !options.bogaeEntryName && !options.wasmUrl
    && !options.projectEntryName && !options.projectAssets && !options.binaryInput
    && options.debugPlan == null;
}
