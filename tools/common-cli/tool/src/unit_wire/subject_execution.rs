//! R5 execution-local staging. This defines no source callable or authority.
use std::{collections::BTreeMap,sync::Arc};
use ddonirang_core::{nominal::{NominalSlotTableV1,SubjectHandleV1},platform::{ResourceValue,SubjectWorldStateV1,IdentityReferenceValueV1}};
use crate::{authored_project::registration::SavedNominalCatalogV1,subject_reference_owner::{LiveSubjectOwnerV1,SubjectReferenceContextV1,TemporarySubjectOwnerV1},snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1 as Failure};

#[derive(Clone)]
enum ExecutionLifecycle {Saved(LiveSubjectOwnerV1),Temporary(TemporarySubjectOwnerV1)}
impl ExecutionLifecycle {
    fn world(&self)->&[u8;32]{match self{Self::Saved(owner)=>&owner.custody().world,Self::Temporary(owner)=>owner.world()}}
    fn temporary_scope(&self)->Option<&ddonirang_core::nominal::TemporarySubjectScope>{
        match self { Self::Saved(_) => None, Self::Temporary(owner) => Some(owner.scope()) }
    }
    fn rows(&self)->&[crate::subject_reference_owner::SavedSubjectRow]{match self{Self::Saved(owner)=>&owner.custody().rows,Self::Temporary(owner)=>owner.rows()}}
    fn references(&self)->Result<SubjectReferenceContextV1<'_>,Failure>{match self{Self::Saved(owner)=>SubjectReferenceContextV1::new(owner.custody()),Self::Temporary(owner)=>owner.references()}}
    fn allocate(&mut self,ty:&[u8])->Result<IdentityReferenceValueV1,Failure>{match self{Self::Saved(owner)=>{let pending=owner.prepare_allocation(ty)?;owner.commit_allocation(pending)},Self::Temporary(owner)=>owner.allocate(ty)}}
    fn retire(&mut self,value:&IdentityReferenceValueV1)->Result<(),Failure>{match self{Self::Saved(owner)=>owner.retire(value),Self::Temporary(owner)=>owner.retire(value)}}
}

#[derive(Clone)]
pub(crate) struct SubjectExecutionStage {
    owner:ExecutionLifecycle,
    values:BTreeMap<[u8;32],Arc<NominalSlotTableV1>>,
    catalog:Arc<SavedNominalCatalogV1>,
    atom_evidence:Arc<Vec<u8>>,
}
/// Private data for an authenticated continuation of the same execution.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct SealedSubjectStage {
    values: Vec<u8>,
    custody: Vec<u8>,
    temporary: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    display_intents: Option<Vec<u8>>,
}

pub(crate) enum SubjectReadOutcome {
    Snapshot(Arc<ddonirang_lang::runtime::FrozenSubjectViewV1>),
    Broken,
}
impl SubjectExecutionStage {
    pub(crate) fn seal_for_pause(&self) -> Result<SealedSubjectStage, Failure> {
        let snapshot = self.committed_snapshot().map_err(|_| Failure::SubjectCustodyInvalid)?;
        Ok(SealedSubjectStage {
            values: snapshot.subject_values,
            custody: snapshot.subject_custody,
            temporary: snapshot.temporary_scope.is_some(),
            display_intents: snapshot.subject_display_intents,
        })
    }

    // The evaluator calls this only on a verified slice or its rollback frame.
    // The new process supplies its invocation-local owner, never a serialized scope.
    pub(crate) fn reopen_for_pause(&self, sealed: SealedSubjectStage) -> Result<Self, Failure> {
        let scope = self.owner.temporary_scope().cloned();
        if sealed.temporary != scope.is_some() { return Err(Failure::CustodyConflict); }
        self.stage_committed(&SubjectWorldStateV1 {
            subject_values: sealed.values, subject_custody: sealed.custody, temporary_scope: scope,
            subject_display_intents: sealed.display_intents,
        }).map_err(|_| Failure::SubjectCustodyInvalid)
    }

    fn with_paused_context<T>(&self, restore: impl FnOnce(
        &SubjectReferenceContextV1<'_>, &[crate::registered_atom_contract::RecordedAtomContract],
    ) -> Result<T, Failure>) -> Result<T, Failure> {
        // A local can retain a handle or frozen snapshot after the object dies.
        // Validate that every identity was allocated by this owner, and let
        // ordinary read/acquire/retire operations enforce current liveness.
        let mut allocated = self.owner.rows().to_vec();
        for row in &mut allocated { row.live = true; }
        let references = SubjectReferenceContextV1::from_lifecycle_parts(
            self.owner.world(), &allocated, self.owner.temporary_scope(),
        )?;
        let contracts = super::complete_state_tables::decode_registered_atom_evidence(&self.atom_evidence)?;
        restore(&references, &contracts)
    }

    pub(crate) fn restore_paused_resource(&self, bytes: &[u8]) -> Result<ResourceValue, Failure> {
        use super::saved_resource_value::{decode_saved_resource_value_with_catalog, ValueDecodeBudget};
        self.with_paused_context(|references, contracts| decode_saved_resource_value_with_catalog(bytes,
            &mut ValueDecodeBudget::new(), contracts, Some(references), Some(&self.catalog), false))
    }

    pub(crate) fn restore_paused_view(&self, bytes: &[u8]) -> Result<ddonirang_lang::runtime::Value, Failure> {
        use super::saved_resource_value::{capture_subject_view, decode_saved_resource_value_with_catalog, ValueDecodeBudget};
        self.with_paused_context(|references, contracts| {
            let value = super::display_intent::reopen_paused_registered_value(bytes, |canonical|
                decode_saved_resource_value_with_catalog(canonical, &mut ValueDecodeBudget::new(),
                    contracts, Some(references), Some(&self.catalog), true))?;
            let ResourceValue::SubjectPayloadV1(table) = &value else { return Err(Failure::InvalidInput); };
            Ok(ddonirang_lang::runtime::Value::FrozenSubjectViewV1(Arc::new(
                capture_subject_view(Arc::clone(table), &self.catalog, references, contracts)?,
            )))
        })
    }

    pub(crate) fn reference_context(&self)->Result<SubjectReferenceContextV1<'_>,String>{self.owner.references().map_err(error)}
    pub(crate) fn for_new_temporary_runner(&self) -> Self {
        let ExecutionLifecycle::Temporary(owner) = &self.owner else {
            unreachable!("temporary runner requires a temporary bootstrap");
        };
        Self {
            owner: ExecutionLifecycle::Temporary(owner.for_new_invocation()),
            values: BTreeMap::new(),
            catalog: Arc::clone(&self.catalog),
            atom_evidence: Arc::clone(&self.atom_evidence),
        }
    }
    /// Only called after the actual Native once-session verifies permission.
    /// A cloned transaction stage issues neither a nonce nor an ordinal.
    pub(crate) fn fresh_for_permitted_source(owned:&crate::project_revision_envelope_supply::VerifiedSavedAuthoredProjectV1)->Result<Option<Self>,String>{
        let Some(registration)=owned.registration() else{return Ok(None)};
        let catalog=registration.saved_nominal_catalog(owned)?;
        if !catalog.schemas().any(|schema|schema.category==1){return Ok(None)}
        let issued=crate::project_snapshot_identity::current::issue_saved_project(owned)?;
        let owner=LiveSubjectOwnerV1::fresh(*issued.pesi().as_raw()).map_err(error)?;
        let atom_evidence=super::resumable_complete_state::recorded_source_atom_evidence(owned).map_err(error)?;
        Ok(Some(Self{owner:ExecutionLifecycle::Saved(owner),values:BTreeMap::new(),catalog:Arc::new(catalog),atom_evidence:Arc::new(atom_evidence)}))
    }
    pub(crate) fn fresh_for_temporary(context:&crate::authored_project::registration::temporary::TemporaryRegisteredSource,program:&ddonirang_lang::CanonProgram)->Result<Option<Self>,String>{
        let catalog=context.catalog(program)?;
        if !catalog.schemas().any(|s|s.category==1){return Ok(None)}
        let atom_evidence=super::complete_state_tables::encode_registered_atom_evidence(context.contracts()).map_err(error)?;
        Ok(Some(Self{owner:ExecutionLifecycle::Temporary(TemporarySubjectOwnerV1::fresh(context.digest()).map_err(error)?),
            values:BTreeMap::new(),catalog:Arc::new(catalog),atom_evidence:Arc::new(atom_evidence)}))
    }
    pub(crate) fn stage_committed(&self,snapshot:&SubjectWorldStateV1)->Result<Self,String>{
        if let ExecutionLifecycle::Temporary(previous)=&self.owner {
            let owner=previous.restage(&snapshot.subject_custody,snapshot.temporary_scope.as_ref()).map_err(error)?;
            let contracts=super::complete_state_tables::decode_registered_atom_evidence(&self.atom_evidence).map_err(error)?;
            let refs=owner.references().map_err(error)?;
            let mut rows=super::complete_state_tables::decode_temporary_subject_values(&snapshot.subject_values,owner.rows(),&contracts,&refs,&self.catalog).map_err(error)?;
            super::display_intent::restore_subject_record(&snapshot.subject_values,&snapshot.subject_custody,snapshot.subject_display_intents.as_deref(),&mut rows)?;
            let mut values=BTreeMap::new();
            for (id,row) in rows {let ResourceValue::SubjectPayloadV1(value)=&row.value else{return Err(error(Failure::SubjectCustodyInvalid))};values.insert(id,Arc::clone(value));}
            return Ok(Self{owner:ExecutionLifecycle::Temporary(owner),values,catalog:Arc::clone(&self.catalog),atom_evidence:Arc::clone(&self.atom_evidence)})
        }
        let ExecutionLifecycle::Saved(previous)=&self.owner else{unreachable!()};
        if snapshot.temporary_scope.is_some(){return Err(error(Failure::SubjectCustodyInvalid));}
        let empty=[0;8];
        let frame=super::complete_state_frame::CompleteStateFrameV1{pesi:&previous.custody().pesi,
            resources:&empty,parameters:&empty,next_tick:0,subjects:&snapshot.subject_values,
            atom_evidence:&self.atom_evidence,subject_custody:&snapshot.subject_custody};
        let mut tables=frame.decode_value_tables_with_catalog(Some(&self.catalog)).map_err(error)?;
        super::display_intent::restore_subject_record(&snapshot.subject_values,&snapshot.subject_custody,snapshot.subject_display_intents.as_deref(),&mut tables.subjects)?;
        let owner=LiveSubjectOwnerV1::from_recorded_candidate(tables.subject_custody.ok_or_else(||error(Failure::SubjectCustodyInvalid))?).map_err(error)?;
        if &owner.custody().world!=self.owner.world(){return Err(error(Failure::SubjectCustodyInvalid))}
        let mut values=BTreeMap::new();
        for (id,row) in tables.subjects {
            let ResourceValue::SubjectPayloadV1(value)=&row.value else{return Err(error(Failure::SubjectCustodyInvalid))};
            values.insert(id,Arc::clone(value));
        }
        Ok(Self{owner:ExecutionLifecycle::Saved(owner),values,catalog:Arc::clone(&self.catalog),atom_evidence:Arc::clone(&self.atom_evidence)})
    }
    /// Recorded initial data for private replay staging, not a Native permit.
    /// No fresh entropy or repair is allowed while rebuilding this candidate.
    pub(crate) fn from_recorded_initial(owned:&crate::project_revision_envelope_supply::VerifiedSavedAuthoredProjectV1,
        frame:&super::complete_state_frame::CompleteStateFrameV1<'_>)->Result<Option<Self>,String>{
        let catalog=owned.registration().map(|registration|registration.saved_nominal_catalog(owned)).transpose()?;
        let issued=crate::project_snapshot_identity::current::issue_saved_project(owned)?;
        if frame.pesi!=issued.pesi().as_raw(){return Err(error(Failure::CustodyConflict))}
        let atom_evidence=super::resumable_complete_state::recorded_source_atom_evidence(owned).map_err(error)?;
        if frame.atom_evidence!=atom_evidence{return Err(error(Failure::AtomEvidenceInvalid));}
        let values=frame.decode_value_tables_with_catalog(catalog.as_ref()).map_err(error)?;
        let Some(custody)=values.subject_custody else{return Ok(None)};
        if frame.next_tick!=0||!values.resources.is_empty()||!values.parameters.is_empty()||!values.subjects.is_empty(){return Err(error(Failure::InvalidInput))}
        if custody.next_subject_ordinal!=0||!custody.rows.is_empty(){return Err(error(Failure::SubjectCustodyInvalid))}
        let catalog=catalog.filter(|catalog|catalog.schemas().any(|schema|schema.category==1))
            .ok_or_else(||error(Failure::SubjectCustodyInvalid))?;
        Ok(Some(Self{owner:ExecutionLifecycle::Saved(LiveSubjectOwnerV1::from_recorded_candidate(custody).map_err(error)?),
            values:BTreeMap::new(),catalog:Arc::new(catalog),atom_evidence:Arc::new(atom_evidence)}))
    }
    pub(crate) fn create(&mut self,payload:Arc<NominalSlotTableV1>)->Result<SubjectHandleV1,String>{
        if self.catalog.schema(payload.name_type_identity()).is_none_or(|s|s.category!=1){return Err(error(Failure::SubjectCustodyInvalid))}
        if !payload.belongs_to_subject_scope(self.owner.temporary_scope()){return Err(error(Failure::SubjectCustodyInvalid))}
        let mut candidate=self.clone();
        let reference=candidate.owner.allocate(payload.name_type_identity()).map_err(error)?;
        let handle=SubjectHandleV1{name_type_identity:*payload.name_type_identity(),world_identity:*candidate.owner.world(),
            subject_identity:reference.target_identity.as_slice().try_into().map_err(|_|error(Failure::SubjectCustodyInvalid))?,
            temporary_scope:reference.temporary_scope};
        candidate.values.insert(handle.subject_identity,payload);
        candidate.committed_snapshot()?;*self=candidate;Ok(handle)
    }
    pub(crate) fn retire(&mut self,reference:&IdentityReferenceValueV1)->Result<(),String>{
        let mut candidate=self.clone();candidate.owner.retire(reference).map_err(error)?;
        let id:&[u8;32]=reference.target_identity.as_slice().try_into().map_err(|_|error(Failure::SubjectCustodyInvalid))?;
        if candidate.values.remove(id).is_none(){return Err(error(Failure::SubjectCustodyInvalid))}
        candidate.committed_snapshot()?;*self=candidate;Ok(())
    }
    pub(crate) fn acquire(&self,handle:&SubjectHandleV1)->Result<IdentityReferenceValueV1,String>{
        self.owner.references().and_then(|context|context.verify_handle(handle)).map_err(error)?;
        Ok(IdentityReferenceValueV1{profile_version:1,target_type_identity:handle.name_type_identity.to_vec(),
            owner_space_identity:self.owner.world().to_vec(),target_identity:handle.subject_identity.to_vec(),generation:0,
            temporary_scope:self.owner.temporary_scope().cloned()})
    }
    pub(crate) fn read(&self,reference:&IdentityReferenceValueV1,expected:&[u8;32])->Result<SubjectReadOutcome,String>{
        self.committed_snapshot()?;
        // Only the actually issued generation-zero profile is admitted. A
        // malformed/missing-row value is not a fabricated semantic tombstone.
        let references=self.owner.references().map_err(error)?;
        references.verify_scope(reference).map_err(error)?;
        if reference.target_type_identity.as_slice()!=expected {return Err(error(Failure::SubjectCustodyInvalid));}
        let id:&[u8;32]=reference.target_identity.as_slice().try_into().map_err(|_|error(Failure::SubjectCustodyInvalid))?;
        let row=self.owner.rows().iter().find(|row|&row.identity==id).ok_or_else(||error(Failure::SubjectCustodyInvalid))?;
        if row.target_type.as_slice()!=expected{return Err(error(Failure::SubjectCustodyInvalid));}
        if !row.live{return Ok(SubjectReadOutcome::Broken);}
        let table=self.values.get(id).cloned().ok_or_else(||error(Failure::SubjectCustodyInvalid))?;
        let contracts=super::complete_state_tables::decode_registered_atom_evidence(&self.atom_evidence).map_err(error)?;
        let view=super::saved_resource_value::capture_subject_view(table,&self.catalog,&references,&contracts).map_err(error)?;
        Ok(SubjectReadOutcome::Snapshot(Arc::new(view)))
    }
    pub(crate) fn filter_rows(
        &self,
        committed: Option<&SubjectWorldStateV1>,
        target: &[u8; 32],
        meter: &mut crate::work_cost::WorkCostMeter,
    ) -> Result<Vec<(IdentityReferenceValueV1, Arc<ddonirang_lang::runtime::FrozenSubjectViewV1>)>, String> {
        let Some(committed) = committed else { return Ok(Vec::new()); };
        // Always rebuild from the read-side world. The stage that authorizes
        // this query can already contain writes from the current frame.
        let frozen = self.stage_committed(committed)?;
        let context = frozen.owner.references().map_err(error)?;
        let ids = context.live_subjects(target);
        meter.charge_element_visits(ids.len()).map_err(|failure| failure.to_string())?;
        let contracts = super::complete_state_tables::decode_registered_atom_evidence(&frozen.atom_evidence).map_err(error)?;
        let mut rows = Vec::new();
        rows.try_reserve_exact(ids.len()).map_err(|_| error(Failure::LimitExceeded))?;
        for id in ids {
            let table = frozen.values.get(id).cloned().ok_or_else(|| error(Failure::SubjectCustodyInvalid))?;
            let view = super::saved_resource_value::capture_subject_view(table, &frozen.catalog, &context, &contracts)
                .map_err(error)?;
            let reference = IdentityReferenceValueV1 {
                profile_version: 1,
                target_type_identity: target.to_vec(),
                owner_space_identity: frozen.owner.world().to_vec(),
                target_identity: id.to_vec(),
                generation: 0,
                temporary_scope: frozen.owner.temporary_scope().cloned(),
            };
            context.verify(&reference).map_err(error)?;
            rows.push((reference, Arc::new(view)));
        }
        Ok(rows)
    }

    pub(crate) fn replace_payload(&mut self,handle:&SubjectHandleV1,payload:Arc<NominalSlotTableV1>)->Result<(),String>{
        self.owner.references().and_then(|context|context.verify_handle(handle)).map_err(error)?;
        if payload.name_type_identity()!=&handle.name_type_identity||!payload.belongs_to_subject_scope(self.owner.temporary_scope()){return Err(error(Failure::SubjectCustodyInvalid))}
        let mut candidate=self.clone();
        if candidate.values.insert(handle.subject_identity,payload).is_none(){return Err(error(Failure::SubjectCustodyInvalid))}
        candidate.committed_snapshot()?;*self=candidate;Ok(())
    }
    pub(crate) fn committed_snapshot(&self)->Result<SubjectWorldStateV1,String>{
        let mut length=8usize;
        for value in self.values.values(){length=length.checked_add(41).and_then(|n|n.checked_add(value.canonical_body().len()))
            .filter(|n|*n<=2_000_000).ok_or_else(||error(Failure::LimitExceeded))?;}
        let mut subjects=Vec::new();subjects.try_reserve_exact(length).map_err(|_|error(Failure::LimitExceeded))?;
        subjects.extend((self.values.len() as u64).to_be_bytes());
        for (id,value) in &self.values {
            subjects.extend(id);subjects.extend(((value.canonical_body().len()+1) as u64).to_be_bytes());
            subjects.push(0x13);subjects.extend(value.canonical_body());
        }
        let custody=match &self.owner {ExecutionLifecycle::Saved(owner)=>super::complete_state_tables::encode_saved_world_custody(owner.custody()),ExecutionLifecycle::Temporary(owner)=>owner.encode()}.map_err(error)?;
        let roots=self.values.iter().map(|(id,value)| (hex::encode(id),ResourceValue::SubjectPayloadV1(Arc::clone(value)))).collect();
        let subject_display_intents=super::display_intent::capture_subject_record(&subjects,&custody,&roots)?;
        let snapshot=SubjectWorldStateV1{subject_values:subjects,subject_custody:custody,subject_display_intents,
            temporary_scope:self.owner.temporary_scope().cloned()};
        if matches!(self.owner,ExecutionLifecycle::Temporary(_)){self.stage_committed(&snapshot)?;return Ok(snapshot)}
        let ExecutionLifecycle::Saved(owner)=&self.owner else{unreachable!()};
        let empty=[0;8];
        super::complete_state_frame::CompleteStateFrameV1{pesi:&owner.custody().pesi,
            resources:&empty,parameters:&empty,next_tick:0,subjects:&snapshot.subject_values,
            atom_evidence:&self.atom_evidence,subject_custody:&snapshot.subject_custody}
            .encode_canonical_with_catalog(Some(&self.catalog)).map_err(error)?;
        Ok(snapshot)
    }
}
fn error(cause:Failure)->String{format!("E_VC04_SUBJECT_STATE: 대상 상태·수명 결속이 올바르지 않습니다 ({cause:?})")}

#[cfg(test)]
mod rd698_tests {
    use super::*;

    #[test]
    fn rd698_replay_and_cross_invocation_reference_boundary() {
        use crate::authored_project::registration::temporary::TemporaryRegisteredSource;
        use crate::ddn_runtime::{DdnProgram, SupportedSourceProfile};

        let source = "병사:임자 := { 이름:글. }. 표적 <- (이름=\"철수\")인 병사.";
        let open = |path| {
            let program = DdnProgram::from_supported_source_profile_with_mode(
                source, path, ddonirang_lang::ParseMode::Strict, SupportedSourceProfile::V1CoreV25,
            ).unwrap();
            let registration = TemporaryRegisteredSource::prepare(&program).unwrap().unwrap();
            SubjectExecutionStage::fresh_for_temporary(&registration, program.canonical_program()).unwrap().unwrap()
        };
        let mut a = open("병사.ddn");
        let mut b = open("병사.ddn");
        let schema = a.catalog.schemas().find(|schema| schema.category == 1).unwrap();
        let slot = &schema.slots[0];
        let name_type = schema.name_type;
        let payload = Arc::new(NominalSlotTableV1::from_slots(name_type,
            &[(slot.identity, slot.kind.clone(), ResourceValue::String("철수".into()))], 4096, 100,
        ).unwrap());
        let handle_a = a.create(payload.clone()).unwrap();
        let handle_b = b.create(payload).unwrap();
        let reference_a = a.acquire(&handle_a).unwrap();
        let reference_b = b.acquire(&handle_b).unwrap();
        assert_eq!(reference_a.owner_space_identity, reference_b.owner_space_identity);
        assert_eq!(reference_a.target_identity, reference_b.target_identity);
        let a_frame = a.committed_snapshot().unwrap();
        let b_frame = b.committed_snapshot().unwrap();
        assert_eq!(a_frame.subject_values, b_frame.subject_values);
        assert_eq!(a_frame.subject_custody, b_frame.subject_custody);
        assert!(matches!(a.stage_committed(&a_frame).unwrap().read(&reference_a, &name_type),
            Ok(SubjectReadOutcome::Snapshot(_))));
        assert!(matches!(b.stage_committed(&b_frame).unwrap().read(&reference_b, &name_type),
            Ok(SubjectReadOutcome::Snapshot(_))));
        assert!(a.stage_committed(&b_frame).is_err());
        assert!(b.stage_committed(&a_frame).is_err());
        assert!(a.acquire(&handle_b).is_err());
        assert!(b.acquire(&handle_a).is_err());
        assert!(a.read(&reference_b, &name_type).is_err());
        assert!(b.read(&reference_a, &name_type).is_err());
        assert!(a.retire(&reference_b).is_err());
        assert!(b.retire(&reference_a).is_err());
    }
}
