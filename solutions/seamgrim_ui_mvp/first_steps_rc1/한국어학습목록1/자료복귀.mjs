// Course document return only: never run, save, reload, or replace editor state.
const button=document.createElement('button');button.type='button';button.textContent='작업대로 돌아가기';button.dataset.courseReturn='';
const note=document.createElement('p');note.setAttribute('role','status');
button.onclick=()=>{
  if(window.opener){try{if(window.opener.location.origin===location.origin){window.opener.focus();window.close();return;}}catch{}}
  if(history.length<=1){window.close();}
  note.textContent='기존 작업대 탭으로 돌아가세요. 이 안내는 편집 원문을 바꾸거나 실행·저장하지 않습니다.';
};
const nav=document.createElement('nav');nav.setAttribute('aria-label','학습 자료에서 작업대로 복귀');nav.append(button,note);document.body.prepend(nav);
