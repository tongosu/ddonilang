// Candidate binding for the 별나루 정박 work, in the shape chosen for motion views:
// the call names which column is the object, the time, the position and the velocity.
// The engine does not accept that call yet, so the names stand here. Not a language rule.
export const HARBOR_BINDING = {
  title: '움직임 보기',
  kindColumn: '줄',
  motionKind: '배',
  eventKind: '사건',
  object: '대상',
  time: '시각',
  position: {x: '동', y: '북'},
  velocity: {x: '동속', y: '북속'},
  extra: ['연료', '정박'],
  still: ['나루'],
  event: {who: '누구', what: '무엇', why: '까닭'},
};
