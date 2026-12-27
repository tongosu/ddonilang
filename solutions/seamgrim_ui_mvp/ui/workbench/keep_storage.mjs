// 자리가 모자랄 때 브라우저가 이 작업대의 글을 스스로 지우지 않게 청한다. 거절해도 저장은 그대로 된다.
// 글을 정말 남긴 뒤에만 부른다. 묻는 창을 띄우는 브라우저에서 첫 화면부터 묻지 않기 위해서다.
let asked = null;
export function askToKeepStorage(storage = globalThis.navigator?.storage) {
  asked ??= (async () => {
    try {
      if (!storage?.persist) return false;
      return await storage.persisted?.() || await storage.persist();
    } catch { return false; }
  })();
  return asked;
}
