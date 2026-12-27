//! Full immutable source-only ancestry; never a first-use permission.
use super::{SqliteAdapterV1,NativeSchemaProfile,Failure,database_error};
use crate::unit_wire::project_runtime_attachment::source_only::PreparedSourceOnlyRevision as Source;
use rusqlite::{params,types::ValueRef};
#[derive(Clone)]
pub(super) struct SourceChain {pub(super) initial:Source,pub(super) latest:Source}

// Cache only already-verified immutable source data in this one synchronous
// Native request. Every caller still reads/checks the actual SQL row, head,
// grant, epoch, Witness and durable state. Never retain any Native permission.
thread_local! {
    static VERIFIED_CHAIN: std::cell::RefCell<Option<([u8;32],SourceChain)>> = const { std::cell::RefCell::new(None) };
    static SOURCE_READBACK: std::cell::RefCell<Option<Vec<Source>>> = const { std::cell::RefCell::new(None) };
    #[cfg(test)] static SOURCE_DECODES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
pub(crate) struct SourceReadbackScope(bool);

pub(super) fn in_request() -> bool {
    SOURCE_READBACK.with(|v|v.try_borrow().is_ok_and(|cache|cache.is_some()))
}

// The head alone cannot detect an altered middle revision. Compare every
// stored field in the current transaction before reusing a completed walk.
// The head is checked separately; this local fingerprint grants no authority.
pub(super) fn history_bytes(db:&rusqlite::Connection)->Result<[u8;32],Failure>{
    history_rows(db,None)
}

// After a source append, compare the old rows separately. The single new
// source and changed head are checked against their expected values below.
pub(super) fn history_rows(db:&rusqlite::Connection, appended:Option<&[u8;32]>)->Result<[u8;32],Failure>{
    use sha2::{Digest,Sha256};
    let mut hash=Sha256::new();
    for sql in [
        "SELECT * FROM vc04_project_revisions ORDER BY project_identity,history_revision_identity",
        "SELECT * FROM vc04_prepared_payloads ORDER BY payload_kind,payload_key",
        "SELECT * FROM vc04_recovery_custody_v1 ORDER BY transaction_digest,journal_ordinal",
    ] {
        hash.update(sql.as_bytes());
        let mut stmt=db.prepare(sql).map_err(database_error)?;
        let columns=stmt.column_count();
        let mut rows=stmt.query([]).map_err(database_error)?;
        while let Some(row)=rows.next().map_err(database_error)? {
            if let Some(key)=appended {
                let fields=if sql.contains("vc04_project_revisions"){Some((3,4))}
                    else if sql.contains("vc04_prepared_payloads"){Some((0,1))}else{None};
                if let Some((kind,payload))=fields {
                    if row.get::<_,i64>(kind).map_err(database_error)?==0
                        && row.get_ref(payload).map_err(database_error)?==ValueRef::Blob(key){continue;}
                }
            }
            hash.update([255]);
            for i in 0..columns {
                match row.get_ref(i).map_err(database_error)? {
                    ValueRef::Null=>hash.update([0]),
                    ValueRef::Integer(n)=>{hash.update([1]);hash.update(n.to_le_bytes());}
                    ValueRef::Blob(bytes)=>{
                        hash.update([2]);
                        hash.update((bytes.len() as u64).to_le_bytes());
                        hash.update(bytes);
                    }
                    _=>return Err(Failure::CustodyConflict),
                }
            }
        }
    }
    Ok(hash.finalize().into())
}

impl Drop for SourceReadbackScope {
    fn drop(&mut self){if self.0{super::source_world::clear_checked_history();VERIFIED_CHAIN.with(|v|*v.borrow_mut()=None);SOURCE_READBACK.with(|v|{if let Ok(mut v)=v.try_borrow_mut(){*v=None;}});}}
}
impl SqliteAdapterV1 {
    pub(crate) fn source_readback_scope()->SourceReadbackScope{
        SourceReadbackScope(SOURCE_READBACK.with(|v|{
            let Ok(mut v)=v.try_borrow_mut() else{return false};
            if v.is_some(){return false}*v=Some(Vec::new());true
        }))
    }
}
fn restore_recorded_source(project:&[u8],parent:&[u8],revision:&[u8],integrity:&[u8;32],
    profile:&[u8],pesi:&[u8;32],payload:&[u8],envelope:&[u8])->Result<Source,String>{
    let cached=SOURCE_READBACK.with(|v|v.try_borrow().ok().and_then(|v|v.as_ref().and_then(|items|items.iter().find(|s|
        s.project()==project&&s.parent()==parent&&s.revision()==revision&&s.integrity()==integrity
        &&s.profile()==profile&&s.pesi()==pesi&&s.payload()==payload&&s.envelope()==envelope).cloned())));
    if let Some(source)=cached{let _timing=crate::storage_observation::Span::start("source.chain_decode_cache_hit");return Ok(source)}
    #[cfg(test)] SOURCE_DECODES.with(|v|v.set(v.get()+1));
    let source={let _timing=crate::storage_observation::Span::start("source.chain_decode_cache_miss");
        // Selection is not authority: the private codec verifies full fixed
        // material, profile, source ownership, envelope and registration.
        let logic=crate::authored_project::recorded_logic_payload_is_selected(payload)?;
        if logic{Source::restore_logic_private(project,parent,revision,integrity,profile,pesi,payload,envelope)?}
        else{Source::restore(project,parent,revision,integrity,profile,pesi,payload,envelope)?}};
    SOURCE_READBACK.with(|v|{
        let Ok(mut v)=v.try_borrow_mut() else{return};let Some(items)=v.as_mut() else{return};
        // A resource bound on the optional optimization, never an admission
        // limit. Uncached valid data follows the original verification path.
        let bytes=items.iter().map(|s|s.payload().len()+s.envelope().len()).sum::<usize>();
        if items.len()<4&&bytes.saturating_add(payload.len()).saturating_add(envelope.len())<=4_000_000{items.push(source.clone());}
    });
    Ok(source)
}

/// Immutable source ancestry retained behind a world head. This is not the
/// Unused/source-head reader and does not issue a fresh first-use permit.
pub(super) fn read_retained_source_ancestry(db:&rusqlite::Connection,project:&[u8],revision:&[u8])->Result<SourceChain,Failure>{
    let count:i64=db.query_row("SELECT count(*) FROM (SELECT 1 FROM vc04_project_revisions WHERE payload_kind=0 LIMIT 65537)",[],|r|r.get(0)).map_err(database_error)?;
    let payloads:i64=db.query_row("SELECT count(*) FROM (SELECT 1 FROM vc04_prepared_payloads WHERE payload_kind=0 LIMIT 65537)",[],|r|r.get(0)).map_err(database_error)?;
    if !(1..=65536).contains(&count)||count!=payloads{return Err(Failure::CustodyConflict);}
    let latest=read(db,project,revision)?;let mut next=latest.parent().to_vec();let mut seen=1;
    let mut initial=None;
    while !next.is_empty(){
        if seen>=count{return Err(Failure::CustodyConflict);}
        let source=read(db,project,&next)?;seen+=1;
        if source.profile()!=latest.profile(){return Err(Failure::CustodyConflict);}
        next=source.parent().to_vec();if next.is_empty(){initial=Some(source);}
    }
    if seen!=count{return Err(Failure::CustodyConflict);}
    Ok(SourceChain{initial:match initial{Some(s)=>s,None=>read(db,project,revision)?},latest})
}
pub(super) fn read(db:&rusqlite::Connection,project:&[u8],revision:&[u8])->Result<Source,Failure>{
    read_selected(db,project,revision,None)
}

pub(super) fn read_public_edition(db:&rusqlite::Connection,previous:&Source,revision:&[u8])->Result<Source,Failure>{
    read_selected(db,previous.project(),revision,Some(previous))
}

fn read_selected(db:&rusqlite::Connection,project:&[u8],revision:&[u8],previous:Option<&Source>)->Result<Source,Failure>{
    db.query_row("SELECT r.revision_integrity_sha256,r.payload_kind,r.payload_key,
        p.project_identity,p.expected_parent_history_revision_identity,p.new_history_revision_identity,
        p.execution_profile_identity,p.project_execution_snapshot_identity,p.revision_integrity_sha256,
        p.revision_envelope_bytes,p.project_payload_bytes,p.payload_kind,p.payload_key,
        p.transaction_digest,p.canonical_snapshot_v2_bytes,p.snapshot_v2_byte_length_u64,p.snapshot_v2_sha256
        FROM vc04_project_revisions r JOIN vc04_prepared_payloads p
        ON r.payload_kind=p.payload_kind AND r.payload_key=p.payload_key
        WHERE r.project_identity=?1 AND r.history_revision_identity=?2",
        params![project,revision],|row|{
            let blob=|index,max|->rusqlite::Result<&[u8]>{match row.get_ref(index)?{
                ValueRef::Blob(bytes) if !bytes.is_empty()&&bytes.len()<=max=>Ok(bytes),
                _=>Err(rusqlite::Error::InvalidQuery),
            }};
            let integrity:[u8;32]=blob(0,32)?.try_into().map_err(|_|rusqlite::Error::InvalidQuery)?;
            if blob(2,32)?!=integrity||blob(3,32)?!=project||blob(5,4096)?!=revision
                ||blob(8,32)?!=integrity||blob(12,32)?!=integrity
                ||[1,11].iter().any(|i|row.get::<_,i64>(*i).ok()!=Some(0))
                ||[13,14,15,16].iter().any(|i|!matches!(row.get_ref(*i),Ok(ValueRef::Null))){
                return Err(rusqlite::Error::InvalidQuery);
            }
            let parent=match row.get_ref(4)?{ValueRef::Null=>&[][..],ValueRef::Blob(v) if !v.is_empty()&&v.len()<=4096=>v,
                _=>return Err(rusqlite::Error::InvalidQuery)};
            let pesi:[u8;32]=blob(7,32)?.try_into().map_err(|_|rusqlite::Error::InvalidQuery)?;
            {let _timing=crate::storage_observation::Span::start("source.chain_decode_verify");
            let profile=blob(6,4096)?;
            let payload=blob(10,2_000_000)?;
            let envelope=blob(9,1_000_000)?;
            match previous {
                Some(previous) if parent==previous.revision()=>
                    Source::restore_public_edition(previous,revision,&integrity,profile,&pesi,payload,envelope),
                Some(_)=>Err("E_DDL_EDITION_PARENT_MISMATCH".into()),
                None=>restore_recorded_source(project,parent,revision,&integrity,profile,&pesi,payload,envelope),
            }}
                .map_err(|_|rusqlite::Error::InvalidQuery)
        }).map_err(database_error)
}
pub(super) fn verify_locked_chain(db:&rusqlite::Connection,source:&Source,integrity:&[u8;32])->Result<(),Failure>{
    if !in_request(){return Ok(());}
    let seal=history_bytes(db)?;
    if !VERIFIED_CHAIN.with(|cache|cache.borrow().as_ref().is_some_and(|(old,chain)|
        *old==seal && chain.latest.project()==source.project()
        && chain.latest.revision()==source.parent() && chain.latest.integrity()==integrity)){
        return Err(Failure::CustodyConflict);
    }
    Ok(())
}

impl SqliteAdapterV1 {
    pub(super) fn read_source_chain(&self,project:&[u8])->Result<SourceChain,Failure>{
        let _timing=crate::storage_observation::Span::start("source.chain_requery_verify_total");
        if self.schema_profile!=NativeSchemaProfile::SourceRevision||project.len()!=32{return Err(Failure::UnsupportedDurability);}
        self.confirm_container_durable()?;
        let db=self.connect()?;db.execute_batch("BEGIN").map_err(database_error)?;
        let count=|table:&str|->Result<i64,Failure>{db.query_row(
            &format!("SELECT count(*) FROM (SELECT 1 FROM {table} LIMIT 65537)"),[],|r|r.get(0)).map_err(database_error)};
        let revisions=count("vc04_project_revisions")?;
        if !(1..=65536).contains(&revisions)||count("vc04_prepared_payloads")?!=revisions
            ||count("vc04_project_heads")?!=1||count("vc04_recovery_custody_v1")?!=0{return Err(Failure::CustodyConflict);}
        let (head,integrity,key,kind):(Vec<u8>,Vec<u8>,Vec<u8>,i64)=db.query_row(
            "SELECT history_revision_identity,revision_integrity_sha256,payload_key,payload_kind FROM vc04_project_heads WHERE project_identity=?1",
            [project],|r|{
                let blob=|index,max|->rusqlite::Result<Vec<u8>>{match r.get_ref(index)?{
                    ValueRef::Blob(v) if !v.is_empty()&&v.len()<=max=>Ok(v.to_vec()),
                    _=>Err(rusqlite::Error::InvalidQuery)}};
                Ok((blob(0,4096)?,blob(1,32)?,blob(2,32)?,r.get(3)?))
            }).map_err(database_error)?;
        if head.is_empty()||head.len()>4096||integrity.len()!=32||key!=integrity||kind!=0{return Err(Failure::CustodyConflict);}
        let seal=in_request().then(||history_bytes(&db)).transpose()?;
        if let Some(seal)=seal {
            let reused=VERIFIED_CHAIN.with(|cache|cache.borrow().as_ref()
                .filter(|(key,chain)|*key==seal && chain.latest.project()==project)
                .map(|(_,chain)|chain.clone()));
            if let Some(chain)=reused.filter(|c|c.latest.revision()==head && c.latest.integrity().as_slice()==integrity) {
                db.execute_batch("COMMIT").map_err(database_error)?;
                return Ok(chain);
            }
        }
        let latest=read(&db,project,&head)?;
        if latest.integrity().as_slice()!=integrity{return Err(Failure::CustodyConflict);}
        if let Some(seal)=seal {
            let previous=VERIFIED_CHAIN.with(|cache|cache.borrow().clone());
            if let Some((old,chain))=previous {
                if chain.latest.project()==project && latest.revision()!=chain.latest.revision() && latest.parent()==chain.latest.revision()
                    && latest.profile()==chain.latest.profile()
                    && history_rows(&db,Some(latest.integrity()))?==old {
                    let chain=SourceChain{initial:chain.initial,latest};
                    db.execute_batch("COMMIT").map_err(database_error)?;
                    VERIFIED_CHAIN.with(|cache|*cache.borrow_mut()=Some((seal,chain.clone())));
                    return Ok(chain);
                }
            }
        }
        let mut next=latest.parent().to_vec();let mut seen=1i64;let mut initial=None;
        // With one immutable parent per revision a cycle cannot reach S0.
        // The exact row count bounds traversal without retaining all payloads.
        while !next.is_empty(){
            if seen>=revisions{return Err(Failure::CustodyConflict);}
            let current=read(&db,project,&next)?;
            if current.profile()!=latest.profile(){return Err(Failure::CustodyConflict);}
            seen+=1;next=current.parent().to_vec();
            if next.is_empty(){initial=Some(current);}
        }
        if seen!=revisions{return Err(Failure::CustodyConflict);}
        let initial=match initial{Some(source)=>source,None=>read(&db,project,&head)?};
        db.execute_batch("COMMIT").map_err(database_error)?;
        let chain=SourceChain{initial,latest};
        if let Some(seal)=seal {
            VERIFIED_CHAIN.with(|cache|*cache.borrow_mut()=Some((seal,chain.clone())));
        }
        Ok(chain)
    }
}

#[cfg(test)]
mod source_readback_cache_tests {
    use super::*;
    #[test]
    fn history_reuse_detects_middle_payload_changes_and_only_one_append(){
        let db=rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE vc04_project_revisions(project_identity BLOB, history_revision_identity BLOB, integrity BLOB, payload_kind INTEGER, payload_key BLOB);
            CREATE TABLE vc04_prepared_payloads(payload_kind INTEGER, payload_key BLOB, body BLOB);
            CREATE TABLE vc04_recovery_custody_v1(transaction_digest BLOB,journal_ordinal INTEGER,body BLOB);
            INSERT INTO vc04_project_revisions VALUES(x'01',x'01',x'11',0,x'11'),(x'01',x'02',x'22',0,x'22'),(x'01',x'03',x'33',0,x'33');
            INSERT INTO vc04_prepared_payloads VALUES(0,x'11',x'0011'),(0,x'22',x'0022'),(0,x'33',x'0033');").unwrap();
        let old=history_bytes(&db).unwrap();
        let key=[4u8;32];
        db.execute("INSERT INTO vc04_project_revisions VALUES(x'01',x'04',?1,0,?1)",[&key[..]]).unwrap();
        db.execute("INSERT INTO vc04_prepared_payloads VALUES(0,?1,x'0044')",[&key[..]]).unwrap();
        assert_eq!(old,history_rows(&db,Some(&key)).unwrap());
        db.execute("UPDATE vc04_prepared_payloads SET body=x'0023' WHERE payload_key=x'22'",[]).unwrap();
        assert_ne!(old,history_rows(&db,Some(&key)).unwrap());
    }

    fn fixture()->Source{
        let owned=crate::project_revision_envelope_supply::admit_fresh_authored_project(
            include_bytes!("../../../tests/fixtures/v2_helper_source.json")).unwrap();
        Source::prepare(&owned,&[],b"readback-cache-test").unwrap()
    }
    fn restore(s:&Source)->Result<Source,String>{restore_recorded_source(s.project(),s.parent(),s.revision(),s.integrity(),s.profile(),s.pesi(),s.payload(),s.envelope())}
    #[test]
    fn wo29_source_readback_cache_same_exact_record_is_decoded_once(){
        let s=fixture();let _scope=SqliteAdapterV1::source_readback_scope();let before=SOURCE_DECODES.with(|v|v.get());
        let a=restore(&s).unwrap();let b=restore(&s).unwrap();
        assert_eq!(a.artifact().unwrap(),s.artifact().unwrap());assert_eq!(b.artifact().unwrap(),s.artifact().unwrap());
        assert_eq!(SOURCE_DECODES.with(|v|v.get()),before+1);
    }
    #[test]
    fn wo29_source_readback_cache_changed_bytes_and_profile_do_not_reuse(){
        let s=fixture();let _scope=SqliteAdapterV1::source_readback_scope();restore(&s).unwrap();
        let mut payload=s.payload().to_vec();payload[0]^=1;
        assert!(restore_recorded_source(s.project(),s.parent(),s.revision(),s.integrity(),s.profile(),s.pesi(),&payload,s.envelope()).is_err());
        let mut envelope=s.envelope().to_vec();envelope[0]^=1;
        assert!(restore_recorded_source(s.project(),s.parent(),s.revision(),s.integrity(),s.profile(),s.pesi(),s.payload(),&envelope).is_err());
        assert!(restore_recorded_source(s.project(),s.parent(),s.revision(),s.integrity(),b"other-profile",s.pesi(),s.payload(),s.envelope()).is_err());
        assert_eq!(restore(&s).unwrap().artifact().unwrap(),s.artifact().unwrap());
    }
    #[test]
    fn wo29_source_readback_cache_request_drop_clears_and_nested_scope_does_not(){
        let s=fixture();let outer=SqliteAdapterV1::source_readback_scope();restore(&s).unwrap();
        {let _nested=SqliteAdapterV1::source_readback_scope();restore(&s).unwrap();}
        assert_eq!(SOURCE_READBACK.with(|v|v.borrow().as_ref().unwrap().len()),1);
        drop(outer);assert!(SOURCE_READBACK.with(|v|v.borrow().is_none()));
        let before=SOURCE_DECODES.with(|v|v.get());restore(&s).unwrap();assert_eq!(SOURCE_DECODES.with(|v|v.get()),before+1);
        assert!(SOURCE_READBACK.with(|v|v.borrow().is_none()));
    }
}
