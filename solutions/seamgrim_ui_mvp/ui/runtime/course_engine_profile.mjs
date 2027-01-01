export const STARTER_PATH = "./wasm/starter/ddonirang_tool.js";
export const STARTER_TAG = "starter-course-maegim-e3576f3474fed1be";
// 작은 엔진으로 여는 수업 원문. 원문을 고치면 해시도 바꾼다. 웹을 묶는 도구가 어긋난 줄을 찾으면 멈춘다.
const COURSE_SOURCES = new Set([
  "254c62cc63b1dbe26e6b8737c29efec60d3000fccda919548cb881886e0e6047", // 초급01/첫계산/게임_두번의보상.또니
  "6d188e0467ece6873fa7334f4c33d227977d634730d9979722f1e44ba974b77d", // 초급01/첫계산/경제_두물건.또니
  "5bfe21a709f4cce706a36f8f0ff7ed9cd5ac8f03a692b4534b12dca203cc4a52", // 초급01/첫계산/물리_두구간.또니
  "98762558c8f58e2c966e842604e57b4361a5c968a516b0b671d96cff0d3b8e28", // 초급01/첫계산/수학_두수.또니
  "c6107730178f38f64fa9e15bacce4e2676536148f1c15de007ce34dda5021f7e", // 초급02/반올림/게임_남은시간표시.또니
  "2ca504043678fc1569a729ba7b269e8c0d8fb8924132b2cf604614ce1a754d8a", // 초급02/반올림/경제_가격표시.또니
  "97f91ac03b3e05d11d97363a3a742ceeb10716c9a83023b40467375551965312", // 초급02/반올림/물리_센서눈금.또니
  "340c00154e9f695db01f69913effdc23430930f2ccefdda668355cdd48137b95", // 초급02/반올림/수학_가운데수.또니
  "71efeb9aa547c82b901084248b57e65d1dd52a010368caad188a6f901776d5cc", // 초급04/조건갈라지기/게임_다음판.또니
  "32942865862e11fa098121062e79957d121734461261615d28d1539a4670bfab", // 초급04/조건갈라지기/경제_무료배송.또니
  "984dae2796a73531c58642b7e663eab717ee7335046b5a2e4a4542e33fd2f84e", // 초급04/조건갈라지기/물리_정지선.또니
  "739ae66122e5870b336a2295972f829abef7a13bf68dcb5b6f57876072c2b4c2", // 초급04/조건갈라지기/수학_영의경계.또니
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
