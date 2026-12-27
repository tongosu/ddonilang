// Candidate binding for the 여울장터 work. The work names each row kind in its
// own 「줄」 column; nothing here is a language rule.
export const MARKET_BINDING = {
  title: '장부와 앞뒤 견줌',
  kindColumn: '줄',
  mainEvent: '거래',
  events: {
    아침: {title: f => `${f('날')}일 아침`, line: () => '문을 엶'},
    거래: {title: f => `${f('번호')}번`, line: f => [f('손님'), f('일'), f('물건'), f('일') === '무르기' ? `${f('수량')}번 주문` : `${f('수량')}개`].filter(Boolean).join(' '),
      accepted: f => f('됨') === '참' ? true : f('됨') === '거짓' ? false : null, reason: f => f('까닭'), amount: '금액'},
    마감: {title: f => `${f('날')}일 마감`, line: f => `됨 ${f('됨수')}, 거절 ${f('거절수')}`,
      note: f => f('맞음') === '참' ? '장부 맞음' : f('맞음') === '거짓' ? '장부 어긋남' : ''},
    탈: {alone: true, title: () => '장을 열지 않음', line: f => f('까닭')},
  },
  states: {
    진열: {key: ['물건'], values: ['재고', '값', '찾은수']},
    지갑: {key: ['손님'], values: ['지갑']},
    가진것: {key: ['손님', '물건'], values: ['가진수']},
  },
  eventStates: ['금고'],
  ignored: ['값바꿈'],
};
