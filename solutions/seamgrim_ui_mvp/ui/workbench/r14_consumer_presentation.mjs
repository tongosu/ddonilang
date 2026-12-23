// Native07 presentation-only bridge. No standalone/M1 imports, storage writes or source rewriting.
export const NATIVE07_TITLE_PAIRS = {
  "first_steps_FIX07D": {
    "before": "첫걸음 FIX07D · 핀중복고치기",
    "after": "첫걸음 · 핀 중복 고치기"
  },
  "first_steps_FIX08A": {
    "before": "첫걸음 FIX08A · 씨맞추기",
    "after": "첫걸음 · 씨 맞추기"
  },
  "first_steps_FIX08B": {
    "before": "첫걸음 FIX08B · 높이채우기",
    "after": "첫걸음 · 높이 채우기"
  },
  "first_steps_FIX08C": {
    "before": "첫걸음 FIX08C · 결과자리배정",
    "after": "첫걸음 · 결과자리 배정"
  },
  "first_steps_FIX08D": {
    "before": "첫걸음 FIX08D · 이름핀으로명시",
    "after": "첫걸음 · 이름핀으로 명시"
  },
  "first_steps_MOD01": {
    "before": "첫걸음 MOD01 · 개수수정",
    "after": "첫걸음 · 개수 수정"
  },
  "first_steps_MOD02": {
    "before": "첫걸음 MOD02 · 높이수정",
    "after": "첫걸음 · 높이 수정"
  },
  "first_steps_MOD03": {
    "before": "첫걸음 MOD03 · 출력호출제거",
    "after": "첫걸음 · 출력 호출 제거"
  },
  "first_steps_MOD04": {
    "before": "첫걸음 MOD04 · 인자뒤바꾸기",
    "after": "첫걸음 · 인자 뒤바꾸기"
  },
  "first_steps_MOD05": {
    "before": "첫걸음 MOD05 · 끝수수정",
    "after": "첫걸음 · 끝수 수정"
  },
  "first_steps_MOD06": {
    "before": "첫걸음 MOD06 · 차림수정",
    "after": "첫걸음 · 차림 수정"
  },
  "first_steps_MOD07": {
    "before": "첫걸음 MOD07 · 사용량수정",
    "after": "첫걸음 · 사용량 수정"
  },
  "first_steps_MOD08": {
    "before": "첫걸음 MOD08 · 교정후값수정",
    "after": "첫걸음 · 교정 후 값 수정"
  },
  "first_steps_MOD09": {
    "before": "첫걸음 MOD09 · 방어력수정",
    "after": "첫걸음 · 방어력 수정"
  },
  "first_steps_MOD10": {
    "before": "첫걸음 MOD10 · 상점잔액수정",
    "after": "첫걸음 · 상점 잔액 수정"
  },
  "first_steps_alpha2_MOD11": {
    "before": "첫걸음 MOD11 · 세칸씩전진",
    "after": "첫걸음 · 세 칸씩 전진"
  },
  "first_steps_alpha2_MOD12": {
    "before": "첫걸음 MOD12 · 배율네배",
    "after": "첫걸음 · 배율 네 배"
  },
  "first_steps_alpha2_MOD13": {
    "before": "첫걸음 MOD13 · 겹의자리",
    "after": "첫걸음 · 겹의 자리"
  },
  "first_steps_alpha2_MOD14": {
    "before": "첫걸음 MOD14 · 대상의자리",
    "after": "첫걸음 · 대상의 자리"
  },
  "first_steps_alpha2_MOD15": {
    "before": "첫걸음 MOD15 · 보상바꾸기",
    "after": "첫걸음 · 보상 바꾸기"
  },
  "first_steps_alpha2_MOD16": {
    "before": "첫걸음 MOD16 · 같은기록두칸",
    "after": "첫걸음 · 같은 기록 두 칸"
  },
  "first_steps_alpha3_MOD17": {
    "before": "첫걸음 MOD17 · 음수와 단위 실험",
    "after": "첫걸음 · 음수와 단위 실험"
  }
};

export function native07DisplayTitle(id,currentTitle) {
 const pair=NATIVE07_TITLE_PAIRS[id];
 return pair&&currentTitle===pair.before?pair.after:currentTitle;
}

export function native07NoticeHeading(diagnostic,persistenceDiagnostic,errorCount,diagnosticCount) {
 if(diagnostic&&diagnostic===persistenceDiagnostic)return '보관하지 못했습니다.';
 return errorCount?'원문 오류 '+errorCount+'개':'원문 안내 '+diagnosticCount+'개';
}
