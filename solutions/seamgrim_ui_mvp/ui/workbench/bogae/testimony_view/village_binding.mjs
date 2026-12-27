// Candidate binding for the 여울마을 story work. The work names each row kind in its
// own 「줄」 column and writes how someone came to know a deed; nothing here is a language rule.
export const VILLAGE_BINDING = {
  title: '들은 말과 본 일',
  kindColumn: '줄',
  day: '날',
  deed: {kind: '일', number: '번째', act: '일', who: '누가', whom: '누구에게', what: '무엇', why: '까닭'},
  known: {kind: '앎', who: '누가', number: '번째', way: '길', from: '누구에게서'},
  telling: {kind: '말', speaker: '말한이', listener: '들은이', number: '번째', first: '처음듣나', why: '까닭'},
  truth: {kind: '실제', values: ['물건', '주인', '지닌이']},
  ways: {direct: ['겪음', '봄'], heard: ['들음']},
  // A deed of this kind is a claim: that it was said happened, what it says may not have.
  claims: ['말하기'],
};
