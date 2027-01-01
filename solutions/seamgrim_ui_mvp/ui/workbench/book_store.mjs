import {beginnerCourse,beginnerName} from './beginner_books.mjs';
const name='semglim-books-v1';
const bytes=value=>new TextEncoder().encode(JSON.stringify(value)).length;
const imagePattern=/^data:image\/(png|jpeg);base64,([A-Za-z0-9+/]+={0,2})$/u;
export async function validateImage(value){
 const match=typeof value==='string'&&imagePattern.exec(value);
 if(!match||value.length>1024*1024)throw Error('image');
 const raw=Uint8Array.from(atob(match[2]),c=>c.charCodeAt(0));
 const png=match[1]==='png';
 if(png?raw.slice(0,8).join(',')!=='137,80,78,71,13,10,26,10':raw[0]!==255||raw[1]!==216||raw[2]!==255)throw Error('image');
 const bitmap=await createImageBitmap(new Blob([raw],{type:'image/'+match[1]}));
 try{if(bitmap.width>1000||bitmap.height>1000)throw Error('size')}
 finally{bitmap.close()}
 return value;
}
export function validate(book){
 if(!book||(Object.hasOwn(book,'판')&&book.판!==1)||book.꼴!=='셈그림 공책'||typeof book.이름!=='string'||!book.이름.trim()||
    !Array.isArray(book.쪽들)||book.쪽들.length>500)throw Error('book');
 if(bytes(book)>1024*1024)throw Error('size');
 for(const [i,page] of book.쪽들.entries()){
   if(!page||typeof page!=='object'||Array.isArray(page))throw Error(String(i+1));
   if(Object.hasOwn(page,'구분')){
     if(typeof page.구분!=='string'||Object.keys(page).length!==1)throw Error(String(i+1));
     continue;
   }
   if(typeof page.글!=='string'||typeof page.이름!=='string'||
     typeof page.글쪽!=='boolean'||
     (page.설명!==undefined&&typeof page.설명!=='string')||
     (page.그림들&&(!page.글쪽||typeof page.그림들!=='object'||Array.isArray(page.그림들)||
       Object.keys(page.그림들).length>30||Object.entries(page.그림들).some(([id,url])=>!/^그림\d+$/u.test(id)||!imagePattern.test(url)))))throw Error(String(i+1));
 }
 return structuredClone(book);
}
function connect(){
 return new Promise((resolve,reject)=>{
   const req=indexedDB.open(name,1);
   req.onupgradeneeded=()=>req.result.createObjectStore('books',{keyPath:'id'});
   req.onsuccess=()=>resolve(req.result);
   req.onerror=()=>reject(req.error);
 });
}
async function operation(mode,fn){
 const conn=await connect();
 return new Promise((resolve,reject)=>{
   const tx=conn.transaction('books',mode);
   const result=fn(tx.objectStore('books'));
   tx.oncomplete=()=>resolve(result.result);
   tx.onabort=()=>reject(tx.error);
   conn.close();
 });
}
export const books=()=>operation('readonly',store=>store.getAll());
export async function readBook(id){
 const item=await operation('readonly',store=>store.get(id));
 return item?.removed?undefined:item;
}
export function bookMode(){
 const choice=new URLSearchParams(location.search).get('manage');
 const key='semglim-book-management-trial';
 try{
   if(['ga','off'].includes(choice))sessionStorage.setItem(key,choice);
   const mode=sessionStorage.getItem(key);
   return mode==='ga'?mode:null;
 }catch{return choice==='ga'?choice:null}
}
export async function newBook(title){
 const book=validate({꼴:'셈그림 공책',이름:title,쪽들:[]});
 const conn=await connect();
 return new Promise((resolve,reject)=>{
   const tx=conn.transaction('books','readwrite'),store=tx.objectStore('books');
   const req=store.getAll();
   let item;
   req.onsuccess=()=>{
     item=req.result.find(x=>!x.removed&&x.draft&&x.book.쪽들.length===0);
     if(!item){
       item={id:crypto.randomUUID(),draft:true,book};
       store.add(item);
     }
   };
   tx.oncomplete=()=>resolve(item);
   tx.onabort=()=>reject(tx.error??Error('book'));
   conn.close();
 });
}
export function manageBook(item,action,name){
 return changeBook(item.id,item.revision??0,(_,current)=>{
   if(action==='restore'&&current.removed)current.removed=false;
   else if(action==='remove'&&!current.removed)current.removed=true;
   else if(action==='rename'&&!current.removed&&name?.trim()){
     current.book.이름=name.trim();
     current.draft=false;
   }else throw Error('action');
 },true);
}
export async function addBook(input){
 const item={id:crypto.randomUUID(),book:validate(input)};
 for(const page of item.book.쪽들)for(const image of Object.values(page.그림들??{}))await validateImage(image);
 await operation('readwrite',store=>store.add(item));
 return item;
}
export const japaneseCourses=['跳ねるボール','ボールを描こう','迷路_押した順番'];
export const courseId=name=>japaneseCourses.includes(name)?'course:'+name:'course:v18:'+name;
export async function openFirstBook(lang){
 if(beginnerName(lang)!=="초급01장")return openCourse(beginnerName(lang));
 const id=courseId('초급01장');
 const existing=await readBook(id);
 if(existing)return existing;
 const response=await fetch('../../공책/초급01장.공책');
 if(!response.ok)throw Error('book');
 const file=await response.blob();
 const book=await readFileBook(file);
 return storeCourse(id,book);
}
async function storeCourse(id,book){
 for(const page of book.쪽들)for(const image of Object.values(page.그림들??{}))await validateImage(image);
 const item={id,book,받은책:structuredClone(book)};
 try{await operation('readwrite',store=>store.add(item));return item}
 catch(error){
   const saved=await readBook(id);
   if(!saved)throw error;
   return saved;
 }
}
export async function openSubject(key){
 const legacy=/^[0-3]$/u.test(key);
 if(!legacy&&!/^[0-9]{3}$/u.test(key))throw Error('subject');
 const id=legacy?'subject:'+key:'subject:school:'+key;
 const stored=await readBook(id);
 if(stored)return stored;
 const response=await fetch('./subject_books.json');
 if(!response.ok)throw Error('subject');
 const entries=await response.json();
 if(!Array.isArray(entries))throw Error('subject');
 const matches=entries.filter(entry=>entry.key===key);
 if(matches.length!==1)throw Error('subject');
 return storeCourse(id,validate(matches[0].book));
}
export async function openCourse(name){
 if(!beginnerCourse(name)&&!japaneseCourses.includes(name)&&!/^물길지기(?:0[1-9]|10)장$/u.test(name)&&!/^(?:초급(?:0[1-9]|1[0-4])|중급1부_(?:0[1-9]|1[0-6])|중급2부_(?:0[1-9]|10)|고급(?:게임|수학)0[1-4]|고급(?:경제|물리)0[1-3]|명령줄0[1-5])장$|^(?:강낭콩|물방울|벽돌깨기|용돈기록장)$/u.test(name))throw Error('course');
 if(name==='초급01장')return openFirstBook();
 const id=courseId(name);
 const stored=await readBook(id);
 if(stored)return stored;
 const response=await fetch('../../공책/'+encodeURIComponent(name)+'.공책');
 if(!response.ok)throw Error('book');
 const book=await readFileBook(await response.blob());
 return storeCourse(id,book);
}
async function readFileBook(file){
 if(file.size>1024*1024)throw Error('size');
 const text=new TextDecoder('utf-8',{fatal:true}).decode(await file.arrayBuffer());
 return validate(JSON.parse(text));
}
export async function importBook(file){
 return addBook(await readFileBook(file));
}

export async function changeBook(id,revision,change,manage=false){
 const conn=await connect();
 return new Promise((resolve,reject)=>{
   const tx=conn.transaction('books','readwrite'),store=tx.objectStore('books');
   let failure;
   const request=store.get(id);
   request.onsuccess=()=>{
     try{
       const item=request.result;
       if(!item||(!manage&&item.removed)||(item.revision??0)!==revision)throw Error('changed');
       change(item.book.쪽들,item);
       if(item.book.쪽들.length)item.draft=false;
       validate(item.book);
       item.revision=revision+1;
       store.put(item);
     }catch(error){failure=error;tx.abort()}
   };
   tx.oncomplete=()=>resolve(revision+1);
   tx.onabort=()=>reject(failure??tx.error??Error('book'));
   conn.close();
 });
}
export function savePage(id,revision,index,page){
 return changeBook(id,revision,pages=>{
   if(!Number.isInteger(index)||index<0||index>pages.length)throw Error('page');
   if(index===pages.length)pages.push(page);
   else{
     const before=pages[index];
     if(Object.hasOwn(before,'구분')||Boolean(before.글쪽)!==Boolean(page.글쪽))throw Error('type');
     pages[index]={...before,글:page.글};
   }
 });
}
export function movePage(id,revision,index,to){
 return changeBook(id,revision,pages=>{
   if(!Number.isInteger(index)||!Number.isInteger(to)||index<0||to<0||index>=pages.length||to>=pages.length)throw Error('order');
   pages.splice(to,0,pages.splice(index,1)[0]);
 });
}
