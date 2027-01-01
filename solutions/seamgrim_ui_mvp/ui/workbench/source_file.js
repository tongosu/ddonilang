// Raw-byte transport only. Edition is explicitly selected by the UI action;
// parser, type, canonicalization and execution admission remain common Rust.
export const workEdition='v1.13.0';
const footer=/\n\/\/ 셈그림 만든 판: (v(?:0|[1-9]\d{0,5})(?:\.(?:0|[1-9]\d{0,5})){2})\n(?![\s\S])/u;
export function sourceForDownload(source){
 const text=source+'\n// 셈그림 만든 판: '+workEdition+'\n';
 if(new TextEncoder().encode(text).length>2_000_000)throw Error('판 표시를 포함하면 원문 파일이 2,000,000바이트를 넘습니다.');
 return text;
}
export function versionHint(madeWith,lang){
 if(!madeWith||madeWith===workEdition)return '';
 return ({ko:'이 작품은 '+madeWith+'에서 만들었어요. 지금 쓰는 판은 '+workEdition+'이에요.',
 en:'Made with '+madeWith+'. You are using '+workEdition+'.',
 ja:madeWith+' で作った作品です。今の版は '+workEdition+' です。'})[lang]??'';
}
export async function readDdnSourceFile(file) {
  const name=String(file?.name??'');
  if(!name || /[\\/:]/u.test(name) || !/\.(ddn|또니)$/iu.test(name))
    throw new Error('E_SOURCE_FILE_NAME: 단일 .ddn 또는 .또니 원문 파일을 고르세요.');
  if(file.size>2_000_000)throw new Error('E_SOURCE_SNAPSHOT_LIMIT: 원문이 2,000,000바이트를 넘습니다.');
  const bytes=new Uint8Array(await file.arrayBuffer());
  if(bytes.length>2_000_000)throw new Error('E_SOURCE_SNAPSHOT_LIMIT: 원문이 2,000,000바이트를 넘습니다.');
  if(bytes[0]===0xef && bytes[1]===0xbb && bytes[2]===0xbf)
    throw new Error('E_SOURCE_UTF8_BOM_FORBIDDEN: 원문은 BOM 없는 UTF-8이어야 합니다.');
  let source;
  try{source=new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(bytes);}
  catch{throw new Error('E_SOURCE_UTF8_INVALID: 원문은 올바른 UTF-8이어야 합니다.');}
  const match=footer.exec(source);
  if(match&&match.index>0)return {name,source:source.slice(0,match.index),madeWith:match[1]};
  return {name,source};
}
