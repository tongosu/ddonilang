// The engine binds the current source before each new run.
const contract = {
  "source_profile": "v1-core-v25-logical-alpha2",
  "input_schema": "course.maze.controls@1",
  "channel_registry": "course.maze.channels@1",
  "source_revision": "sha256:d637ca7915845b46ae210ea6826e7129354ee3b8ddcfc149ee6dbfc4d545cd07",
  "initial_world": "blake3:352bd266dae53c6e6a29244011cfa029813d0ab8434b2a2b830a487d882832ba",
  "initial_rng": 7,
  "recording_policy": "course.maze.recording@1",
  "integrity_policy": "ddn.logical_input_tape.v1",
  "madi_hz": 60,
  "dt_raw": 4294967296,
  "channels": {
    "아래": "Control",
    "오른쪽": "Control",
    "왼쪽": "Control",
    "위": "Control"
  },
  "initial_held": {
    "아래": false,
    "오른쪽": false,
    "왼쪽": false,
    "위": false
  }
};
// These are preview settings, not a language rule or a saved identity.
const directions = { 왼쪽:'ArrowLeft', 위:'ArrowUp', 아래:'ArrowDown', 오른쪽:'ArrowRight' };
export function sourceControls(source) {
  const code = source.replace(/"(?:\\.|[^"\\])*"|\/\/[^\n]*|\/\*[\s\S]*?\*\//gu, t => t.startsWith('"') ? t : ' ');
  const tokens = code.replace(/"(?:\\.|[^"\\])*"/gu, ' ');
  if (!/(?:^|[^\p{L}\p{N}_])입력사상\s*\./u.test(tokens)) return null;
  const found = new Set();
  const comparisons = /"(왼쪽|위|아래|오른쪽)"\s*==\s*[\p{L}\p{N}_]+\s*\.\s*채널(?![\p{L}\p{N}_])|"(?:\\.|[^"\\])*"|\.\s*채널\s*==\s*"(왼쪽|위|아래|오른쪽)"/gu;
  let matched = 0;
  for (const match of code.matchAll(comparisons)) {
    const direction = match[1] ?? match[2];
    if (direction) {found.add(direction);matched++;}
  }
  const uses = tokens.match(/\.\s*채널(?![\p{L}\p{N}_])/gu)?.length ?? 0;
  const names = Object.keys(directions).filter(k => !found.size || matched !== uses || found.has(k));
  return {names, tokens};
}
// Only capture this run's arrows, never editor or dialog input.
export function prepareArrows(source,button){
  const controls=sourceControls(source);
  if(!controls&&!/눌렸나|キーが押されている/u.test(source))return null;
  const allowed=new Set(controls?controls.names.map(n=>directions[n]):['ArrowUp','ArrowDown','ArrowLeft','ArrowRight',' ']);
  const events=[];
  let closed=false;
  function capture(e){
    if(closed || !allowed.has(e.key) || e.isComposing || e.altKey || e.ctrlKey || e.metaKey ||
       (e.target!==button && e.target!==document.body) || document.querySelector('dialog[open]'))return;
    e.preventDefault();e.stopImmediatePropagation();
    events.push([{key:e.key,repeat:e.repeat,timeStamp:e.timeStamp},e.type==='keyup']);
  }
  const stop=()=>{
    if(closed)return;
    closed=true;
    document.removeEventListener('keydown',capture,true);
    document.removeEventListener('keyup',capture,true);
    window.removeEventListener('pagehide',stop);
  };
  document.addEventListener('keydown',capture,true);
  document.addEventListener('keyup',capture,true);
  window.addEventListener('pagehide',stop,{once:true});
  return {events,stop};
}
export async function dropInput(source) {
  const controls = sourceControls(source);
  if (!controls) return null;
  const {names,tokens} = controls;
  const drop = /그릇\s*:=/u.test(tokens) && /홈\s*:=/u.test(tokens) && /튐\s*:=/u.test(tokens)
    && /끝남\s*:=/u.test(tokens) && /점수\s*:=/u.test(tokens) && /높이\s*:=/u.test(tokens);
  const binding = {...contract, source_revision:'sha256:'+'0'.repeat(64),
    channels:Object.fromEntries(names.map(n=>[n,'Control'])),
    initial_held:Object.fromEntries(names.map(n=>[n,false]))};
  const actions = names.map(action_id => ({action_id,input_snapshot:{last_key:directions[action_id]}}));
  return { trial: drop ? 'drop':'source', bindingJson: JSON.stringify(binding), capacity:128,
    actionsJson: JSON.stringify({schema:'ddn.input_action_map.v1',actions}) };
}

export function dropExperiment(frame) {
  return frame?.input?.madi === 0 && frame.input.events.some(
    event => event.channel === '위' && event.event.kind === 'Press');
}

export function dropView(value) {
  const cells = value?.public_observation_table_projection?.tables?.[0]?.rows?.at(-1)?.cells;
  if (cells?.length !== 7) return null;
  const numbers = cells.map(cell => {
    const [n,d = '1'] = cell.value_canon.split('@')[0].split('/');
    return Number(n) / Number(d);
  });
  if (!numbers.every(Number.isFinite)) return null;
  const [time,height,lane,basket,score,hits,end] = numbers;
  return {time,height,lane,basket,score,hits,done:end === 1};
}

export function paintDrop(canvas, view) {
  const c = canvas.getContext('2d');
  if (!c || !canvas.width || !canvas.height) return;
  c.save();
  const scale = Math.min(canvas.width/840,canvas.height/392);
  c.setTransform(1,0,0,1,0,0);
  c.clearRect(0,0,canvas.width,canvas.height);
  c.setTransform(scale,0,0,scale,(canvas.width-840*scale)/2,(canvas.height-392*scale)/2);
  c.fillStyle = '#d8edeb'; c.fillRect(0,0,840,392);
  for (const x of [160,420,680]) {
    c.fillStyle = '#165555'; c.fillRect(x-96,24,192,8);
    c.fillStyle = '#b5d6d2'; c.fillRect(x-1,32,2,287);
  }
  c.fillStyle = '#b85b2f'; c.beginPath();
  c.ellipse(160+view.basket*260,322,64,32,0,0,Math.PI); c.fill();
  c.fillStyle = '#1374b0'; c.beginPath();
  c.arc(160+view.lane*260,320-view.height*48,15,0,2*Math.PI); c.fill();
  c.fillStyle = '#18464e'; c.font = 'bold 22px sans-serif';
  c.fillText(`${view.done?'놀이 끝 · ':''}${view.score}점 / ${view.hits}번 · ${view.time.toFixed(2)}초`,24,381);
  c.restore();
}
