//! Ordinary SourceProgram admission. Never a saved Project/Start/PESI/Grant.
use super::*;
use crate::source_snapshot_admission::{SourceCapture,EpochSupply};
use ddonirang_lang::{CanonProgram,NodeId,Span,SeedKind,TopLevelItem};
use std::sync::Arc;

pub(super) struct TemporarySourceActivation {
    scope: String,
    modules: BTreeMap<String, [u8; 32]>,
    captures: Vec<(String, SourceCapture)>,
    occurrences: Vec<(String, ddonirang_lang::ast::AtomValueOccurrence)>,
    declarations: Vec<(String, ddonirang_lang::SeedDef)>,
    checked_program: Arc<CanonProgram>,
    provenance: TemporaryProvenance,
}

enum TemporaryProvenance {
    Direct { removed_header_bytes: usize, j1_profile: Option<ddonirang_lang::ddl::CheckedJ1Profile> },
    Linked(Arc<crate::local_project::LinkedEntrySource>),
}

struct TemporaryIdentities {
    source: [u8; 32],
    next: u64,
}

impl TemporaryIdentities {
    fn for_sources<'a>(
        profile: [&str; 2],
        entry: &str,
        sources: &[(String, SourceCapture)],
        module_name: impl Fn(&str) -> Option<&'a str>,
    ) -> Self {
        let mut hash = Sha256::new();
        hash.update(b"DDN-RD698-TEMPORARY-SOURCE-V1\0");
        fn field(hash: &mut Sha256, value: &[u8]) {
            hash.update((value.len() as u64).to_be_bytes());
            hash.update(value);
        }
        for name in profile {
            field(&mut hash, name.as_bytes());
        }
        field(&mut hash, entry.as_bytes());
        hash.update((sources.len() as u64).to_be_bytes());
        for (path, capture) in sources {
            field(&mut hash, path.as_bytes());
            field(&mut hash, module_name(path).unwrap_or_default().as_bytes());
            hash.update(capture.content_digest());
        }
        Self { source: hash.finalize().into(), next: 0 }
    }

    fn issue(&mut self, id: &mut [u8; 32]) -> Result<(), String> {
        let ordinal = self.next;
        self.next = ordinal.checked_add(1).ok_or_else(|| fail("임시 정체 발급 차례 한도입니다"))?;
        let mut hash = Sha256::new();
        hash.update(b"DDN-RD698-TEMPORARY-IDENTITY-V1\0");
        hash.update(self.source);
        hash.update(ordinal.to_be_bytes());
        *id = hash.finalize().into();
        Ok(())
    }
}

impl TemporarySourceActivation {
    pub(super) fn checked_program(&self) -> &CanonProgram { &self.checked_program }

    pub(super) fn has_linked_sources(&self) -> bool {
        matches!(self.provenance, TemporaryProvenance::Linked(_))
    }

    pub(super) fn j1_profile(&self) -> Option<ddonirang_lang::ddl::CheckedJ1Profile> {
        match &self.provenance {
            TemporaryProvenance::Direct { j1_profile, .. } => *j1_profile,
            TemporaryProvenance::Linked(link) => link.j1_profile(),
        }
    }

    pub(super) fn module_ids(&self) -> Vec<[u8; 32]> {
        self.modules.values().copied().collect::<BTreeSet<_>>().into_iter().collect()
    }

    pub(super) fn verify_checked_program(&self) -> Result<(), String> {
        if self.captures.is_empty() || self.checked_program.source_epoch != ddonirang_lang::SourceEpoch::V25 {
            return Err(fail("임시 실행의 원문·정적 검사 경계가 다릅니다"));
        }
        match &self.provenance {
            TemporaryProvenance::Direct { .. } => {
                if self.captures.len() != 1 ||
                    self.checked_program.origin.source != crate::file_meta::split_file_meta(self.captures[0].1.text()).stripped {
                    return Err(fail("임시 실행의 실제 원문·정적 검사 경계가 다릅니다"));
                }
            }
            TemporaryProvenance::Linked(link) => {
                if !self.captures.iter().zip(link.captures()?).all(|((path, sealed), (owner, original))|
                    path == owner && sealed.identity() == original.identity() && sealed.bytes() == original.bytes()) ||
                    self.captures.len() != link.captures()?.len() {
                    return Err(fail("임시 실행의 연결 원문 봉인이 다릅니다"));
                }
            }
        }
        Ok(())
    }

    fn from_linked(
        canonical: &CanonProgram,
        link: Arc<crate::local_project::LinkedEntrySource>,
        profile: [&str; 2],
    ) -> Result<(Self, TemporaryIdentities), String> {
        let captures = link.captures()?.to_vec();
        let mut identities = TemporaryIdentities::for_sources(profile, link.entry_path(), &captures, |path| link.module(path));
        let mut module_ids = BTreeMap::new();
        let mut used = BTreeSet::from([[0; 32]]);
        let mut modules = BTreeMap::new();
        for (path, _) in &captures {
            let name = link.module(path).ok_or_else(|| fail("연결 원문의 모듈이 없습니다"))?;
            let module = match module_ids.get(name) {
                Some(id) => *id,
                None => {
                    let id = fresh(&mut used, &mut |id| identities.issue(id))?;
                    module_ids.insert(name, id);
                    id
                }
            };
            modules.insert(path.clone(), module);
        }
        let scope = format!("temporary:{}", hex::encode(module_ids.values().next()
            .ok_or_else(|| fail("임시 등록 원문이 없습니다"))?));
        let mut occurrences = Vec::new();
        for occurrence in canonical.origin.atom_value_occurrences.values()
            .filter(|row| matches!(row.role, ddonirang_lang::ast::AtomValueRole::LocalValue))
        {
            let (path, span) = link.original_span(occurrence.span).map_err(|e| fail(&e))?;
            let file = captures.iter().find(|(owner, _)| owner == &path)
                .ok_or_else(|| fail("임시 원자의 봉인 원문이 없습니다"))?;
            if file.1.text().get(span.start..span.end).and_then(|raw| raw.strip_prefix('#'))
                != Some(occurrence.label.as_str()) {
                return Err(fail("임시 원자와 봉인 원문의 위치가 다릅니다"));
            }
            let mut original = occurrence.clone();
            original.span = span;
            occurrences.push((path, original));
        }
        occurrences.sort_by(|(a, op), (b, oq)| (a, op.span.start, op.span.end).cmp(&(b, oq.span.start, oq.span.end)));
        let declarations = link.declarations().to_vec();
        Ok((Self { scope, modules, captures, occurrences, declarations,
            checked_program: Arc::new(canonical.clone()), provenance: TemporaryProvenance::Linked(link) }, identities))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(source:&str,ticks:u32)->Result<serde_json::Value,String>{
        crate::runtime_surface::run_summary_from_supported_source_profile(source,"temporary-test.ddn",Some(ticks),Some("v1-core-v25"))
    }
    #[test]
    fn r3_1_temporary_sum_keeps_private_scope_and_never_creates_saved_artifacts() {
        let source="선택:고름씨 := { $쌍(가로:바른수,세로:바른수). }. 선택.$쌍(세로=4,가로=3)에 따라 { 선택.$쌍(가로,세로)이면 { (가로+세로) 보여주기. }. }.";
        let profile=crate::ddn_runtime::resolve_supported_source_profile(Some("v1-core-v25")).unwrap();
        let mut program=crate::ddn_runtime::DdnProgram::from_supported_source_profile_with_mode(source,"sum-source.ddn",ddonirang_lang::ParseMode::Strict,profile).unwrap();
        let capture=*program.sealed_source_capture().unwrap().identity();
        let first=TemporaryRegisteredSource::prepare(&program).unwrap().unwrap();
        let second=TemporaryRegisteredSource::prepare(&program).unwrap().unwrap();
        assert_eq!(first.digest(),second.digest());
        let catalog=first.registration.resolved.as_ref().unwrap();
        let transport:serde_json::Value=serde_json::from_slice(catalog.bytes()).unwrap();
        assert_eq!(transport["mode"],"temporary");assert!(transport["scope"].as_str().unwrap().starts_with("temporary:"));
        assert!(first.registration.artifacts.iter().all(|blob|blob.role()!=Some(super::super::resolved_supply::RESOLVED_ROLE)),"temporary catalog is memory-only, not a saved resource");
        program.prepare_temporary_source_execution().unwrap();program.prepare_temporary_source_execution().unwrap();
        assert_eq!(*program.sealed_source_capture().unwrap().identity(),capture);assert!(program.sealed_project_sources().is_none());
        assert!(program.has_temporary_registration());
        assert_eq!(run(source,1).unwrap()["output_log_texts"],serde_json::json!(["7"]));
    }
    #[test]
    fn vc04_temporary_ordinary_nominal_and_atom_register_before_execution(){
        for (source,expected) in [
            ("명찰:이름씨 := { 이름:글. }. 표 := (이름=\"철수\")인 명찰. 표.이름 보여주기.",serde_json::json!(["철수"])),
            ("이름표 := #철수. (이름표 == #철수) 보여주기.",serde_json::json!(["참"])),
            ("# 제목: 임시 원문\n명찰:이름씨 := { 이름:글. }. 표 := (이름=\"철수\")인 명찰. 표.이름 보여주기.",serde_json::json!(["철수"])),
        ] {
            let result=run(source,1).unwrap();assert_eq!(result["output_log_texts"],expected);
        }
    }
    #[test]
    fn vc04_temporary_registration_preserves_capture_and_separates_invocations(){
        let profile=crate::ddn_runtime::resolve_supported_source_profile(Some("v1-core-v25")).unwrap();
        let source="명찰:이름씨 := { 이름:글. }. 표찰:이름씨 := { 이름:글. }. 이름표 := #철수.";
        let mut program=crate::ddn_runtime::DdnProgram::from_supported_source_profile_with_mode(source,"a.ddn",ddonirang_lang::ParseMode::Strict,profile).unwrap();
        let capture=*program.sealed_source_capture().unwrap().identity();
        let first=TemporaryRegisteredSource::prepare(&program).unwrap().unwrap();
        let second=TemporaryRegisteredSource::prepare(&program).unwrap().unwrap();
        assert_eq!(first.digest(),second.digest());
        let schemas=first.bind_constructors(program.canonical_program()).unwrap();
        let ids=schemas.values().map(|schema|schema.name_type).collect::<BTreeSet<_>>();assert_eq!(ids.len(),2);
        program.prepare_temporary_source_execution().unwrap();program.prepare_temporary_source_execution().unwrap();
        assert_eq!(*program.sealed_source_capture().unwrap().identity(),capture);
        assert!(program.sealed_project_sources().is_none());assert!(program.has_temporary_registration());
    }
    #[test]
    fn vc04_temporary_subject_keeps_lifecycle_without_saved_pesi(){
        let source="병사:임자 := { 이름:글. }. 표적 := (이름=\"철수\")인 병사. 첫 := 표적 가리키기. (첫 == (표적 가리키기)) 보여주기. (대상=첫) 폐기하기. 다음 := (이름=\"영희\")인 병사. (표적 == 다음) 보여주기.";
        let result=run(source,1).unwrap();assert_eq!(result["output_log_texts"],serde_json::json!(["참","거짓"]));
    }
    #[test]
    fn vc04_temporary_pure_creation_remains_rejected(){
        for source in [
            "병사:임자 := { 이름:글. }. 검사:병사:셈씨 := { 검사 <- (이름=\"철수\")인 병사. }.",
            "병사:임자 := { 이름:글. }. 생성:움직씨 := { 새값 <- (이름=\"철수\")인 병사. }. 검사:바른수:셈씨 := { 생성. 검사 <- 1. }.",
        ]{assert!(run(source,1).unwrap_err().contains("E_VC04_PURE_WORLD_WRITE"));}
    }
}
// Direct and linked temporary executions each retain their original captures.
impl RegistrationSourceView for TemporarySourceActivation {
    fn scope(&self)->&str {&self.scope}
    fn captures(&self)->&[(String,SourceCapture)] {&self.captures}
    fn module(&self,path:&str)->Result<Option<[u8;32]>,String>{
        Ok(self.modules.get(path).copied())
    }
    fn occurrences(&self)->Vec<(&str,&ddonirang_lang::ast::AtomValueOccurrence)>{
        self.occurrences.iter().map(|(path, row)| (path.as_str(), row)).collect()
    }
    fn declarations(&self,path:&str,capture:&SourceCapture)->Result<Vec<ddonirang_lang::SeedDef>,String>{
        if !self.captures.iter().any(|(owner, original)| owner == path && original.identity() == capture.identity()) {
            return Err(fail("임시 선언의 원문 봉인이 다릅니다"));
        }
        Ok(self.declarations.iter().filter(|(owner, _)| owner == path).map(|(_, seed)| seed.clone()).collect())
    }
    fn original_span(&self,span:Span)->Result<(String,Span),String>{
        let removed = match &self.provenance {
            TemporaryProvenance::Linked(link) => return link.original_span(span).map_err(|e| fail(&e)),
            TemporaryProvenance::Direct { removed_header_bytes, .. } => *removed_header_bytes,
        };
        let start=span.start.checked_add(removed).ok_or_else(||fail("원문 범위 초과"))?;
        let end=span.end.checked_add(removed).ok_or_else(||fail("원문 범위 초과"))?;
        let text=self.captures[0].1.text();
        if start>end||!text.is_char_boundary(start)||!text.is_char_boundary(end){return Err(fail("임시 원문 범위가 다릅니다"))}
        Ok((self.captures[0].0.clone(),Span{start,end}))
    }
    fn verify(&self,draft:&RegistrationDraft)->Result<(),String>{
        if draft.project!=self.scope{return Err(fail("다른 임시 실행의 등록 자료입니다"))}
        let epoch=EpochSupply::for_declared_epoch(ddonirang_lang::SourceEpoch::V25);
        for (_,capture) in &self.captures {crate::source_snapshot_admission::replay(&epoch,capture).map_err(|_|fail("임시 원문 봉인이 다릅니다"))?;}
        // F5-GA[REG_TEMP_BINDING]: Parse checks registry/entry ordinals before this immutable label comparison; it is not replaced by the later custody checks.
        let candidate=wire::Candidate::parse(&draft.descriptor).map_err(contract_error)?;
        candidate.verify_sources(&self.captures).map_err(contract_error)?;
        candidate.verify_contracts(&draft.contracts).map_err(contract_error)?;
        if candidate.bindings.len()!=self.occurrences.len(){return Err(fail("임시 원자 대응 개수가 다릅니다"))}
        for (binding,(path,occurrence)) in candidate.bindings.iter().zip(&self.occurrences){
            if self.captures.get(binding.source).is_none_or(|(owner, _)| owner != path)
                ||binding.start!=occurrence.span.start as u64||binding.end!=occurrence.span.end as u64
                ||candidate.registries[binding.registry].entries[binding.entry].label!=occurrence.label {
                return Err(fail("임시 원자 원문 대응이 다릅니다"))
            }
        }
        if draft.schemas.iter().any(|schema| !self.modules.values().any(|id| id == &schema.module)) {
            return Err(fail("다른 임시 모듈의 선언입니다"));
        }
        for blob in &draft.artifacts {if blob.sha!=<[u8;32]>::from(Sha256::digest(&blob.bytes)){return Err(fail("임시 등록 바이트가 다릅니다"))}}
        Ok(())
    }
}

/// Constructor is the actual raw-source owner, not serde or caller IDs.
pub(crate) struct TemporaryRegisteredSource {
    activation:Arc<TemporarySourceActivation>,registration:RegistrationDraft,digest:[u8;32],
}
impl TemporaryRegisteredSource {
    pub(crate) fn prepare(program:&crate::ddn_runtime::DdnProgram)->Result<Option<Self>,String>{
        let canonical=program.canonical_program();
        let atoms=canonical.origin.atom_value_occurrences.values().any(|o|matches!(o.role,ddonirang_lang::ast::AtomValueRole::LocalValue));
        let saved=program.sealed_project_sources();
        // 등록하지 않은 작품은 정체가 있어야 도는 때에만 임시 정체를 받는다. 임시 정체로 돈 상태는
        // 저장할 수 없으므로, 선언만 하거나 고름씨만 쓰는 작품에 주면 되던 저장이 막힌다.
        let needed=atoms||match saved {
            Some(_)=>super::resolved_supply::constructs_registered_value(canonical),
            None=>canonical.items.iter().any(|TopLevelItem::SeedDef(seed)|matches!(seed.seed_kind,SeedKind::Schema(_)))
                ||super::resolved_supply::requires_resolved_program(canonical),
        };
        if !needed{return Ok(None)}
        let (path, profile) = program.temporary_source_context();
        let (activation, mut identities) = match program.linked_entry_source()
            .or_else(|| saved.and_then(|sources| sources.preparation().linked_entry_source.as_ref())) {
            Some(link) => TemporarySourceActivation::from_linked(canonical, link.clone(), profile)?,
            None => Self::direct(program, canonical, path, profile)?,
        };
        let activation = Arc::new(activation);
        let mut registration=prepare_from_source_view(activation.as_ref(),None,&mut |id| identities.issue(id))?;
        let view=super::resolved_supply::Source::temporary(activation.clone())?;
        if super::resolved_supply::ResolvedCatalog::needed(&view)? {
            registration.resolved=Some(Arc::new(super::resolved_supply::ResolvedCatalog::issue(&view,&registration,&mut |id| identities.issue(id))?));
        }
        let result=Self{activation,registration,digest:identities.source};
        result.bind_constructors(canonical)?;result.bind_atoms(canonical)?;
        Ok(Some(result))
    }

    fn direct(program: &crate::ddn_runtime::DdnProgram, canonical: &CanonProgram, path: &str, profile: [&str; 2])
        -> Result<(TemporarySourceActivation, TemporaryIdentities), String>
    {
        let capture=program.sealed_source_capture().ok_or_else(||fail("임시 등록에는 실제 원문 봉인이 필요합니다"))?.clone();
        let stripped=crate::file_meta::split_file_meta(capture.text()).stripped;
        if canonical.origin.source!=stripped{return Err(fail("임시 원문의 실제 해석 경계를 확인할 수 없습니다"))}
        let removed_header_bytes=capture.bytes().len().checked_sub(stripped.len()).ok_or_else(||fail("원문 머리 범위 오류"))?;
        let captures = vec![(path.to_owned(), capture)];
        let mut identities = TemporaryIdentities::for_sources(profile, path, &captures, |_| None);
        let module = fresh(&mut BTreeSet::new(), &mut |id| identities.issue(id))?;
        let mut occurrences=Vec::new();
        for original in canonical.origin.atom_value_occurrences.values().filter(|o|matches!(o.role,ddonirang_lang::ast::AtomValueRole::LocalValue)){
            let mut occurrence=original.clone();
            occurrence.span=Span{start:occurrence.span.start.checked_add(removed_header_bytes).ok_or_else(||fail("원문 범위 초과"))?,
                end:occurrence.span.end.checked_add(removed_header_bytes).ok_or_else(||fail("원문 범위 초과"))?};
            occurrences.push(occurrence);
        }
        occurrences.sort_by_key(|o|(o.span.start,o.span.end));
        // Reuse actual compiled declarations and map metadata spans back to
        // the retained raw capture. This is not source rewriting/reparsing.
        let declarations=canonical.items.iter().map(|TopLevelItem::SeedDef(seed)|{
            let mut seed=seed.clone();seed.span=Span{start:seed.span.start.checked_add(removed_header_bytes).ok_or_else(||fail("선언 범위 초과"))?,end:seed.span.end.checked_add(removed_header_bytes).ok_or_else(||fail("선언 범위 초과"))?};Ok(seed)
        }).collect::<Result<Vec<_>,String>>()?;
        let path = path.to_owned();
        Ok((TemporarySourceActivation {
            scope: format!("temporary:{}", hex::encode(module)),
            modules: BTreeMap::from([(path.clone(), module)]),
            captures,
            occurrences: occurrences.into_iter().map(|row| (path.clone(), row)).collect(),
            declarations: declarations.into_iter().map(|seed| (path.clone(), seed)).collect(),
            checked_program: Arc::new(canonical.clone()),
            provenance: TemporaryProvenance::Direct { removed_header_bytes, j1_profile: program.source_j1_profile() },
        }, identities))
    }
    pub(crate) fn bind_constructors(&self,program:&CanonProgram)->Result<BTreeMap<NodeId,ResolvedConstructorV1>,String>{
        self.registration.bind_constructors_from(self.activation.as_ref(),program)
    }
    pub(crate) fn bind_atoms(&self,program:&CanonProgram)->Result<super::BoundAtomValuesV1,String>{
        self.registration.bind_atom_values_from(self.activation.as_ref(),program)
    }
    pub(crate) fn catalog(&self,program:&CanonProgram)->Result<SavedNominalCatalogV1,String>{
        let mut schemas=BTreeMap::new();
        for schema in self.bind_constructors(program)?.into_values(){if schemas.insert(schema.name_type,schema).is_some(){return Err(fail("임시 명목 정체 중복"))}}
        Ok(SavedNominalCatalogV1{schemas})
    }
    pub(crate) fn contracts(&self)->&[RecordedAtomContract]{&self.registration.contracts}
    pub(crate) fn bind_resolved_program(&self,program:&mut CanonProgram)->Result<(),String> {
        if let Some(catalog)=self.registration.resolved.as_deref() {
            let source=super::resolved_supply::Source::temporary(self.activation.clone())?;
            let checked=super::resolved_supply::ResolvedCatalog::restore(&source,&self.registration,catalog.bytes())?;
            checked.bind_program(&source,program)?;
        }
        Ok(())
    }
    pub(crate) fn digest(&self)->[u8;32]{self.digest}
}
