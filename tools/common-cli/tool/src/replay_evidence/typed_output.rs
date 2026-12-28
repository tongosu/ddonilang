//! Capture original evaluator values and declaration-owned canonical types.
//! No output_log, display text, JSON type guess or world resource is consumed.
use std::collections::BTreeMap;
use ddonirang_core::platform::RecordFieldType;
use ddonirang_lang::runtime::Value;

pub(super) const MAX_STAGED_BYTES: usize = 134_217_728;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct StagedOutputV1 {
    pub(super) madi: u64,
    pub(super) type_bytes: Vec<u8>,
    pub(super) value_bytes: Vec<u8>,
}

/// Transaction-local candidates only. The actual commit owner must admit
/// every row and all result bounds before committing/publishing a result.
/// Unsupported rows do not change legacy run behavior or become strings.
#[derive(Clone, Debug, Default)]
pub(crate) struct StagedResultEmissionsV1 {
    rows: Vec<Result<StagedOutputV1, String>>,
}

impl StagedResultEmissionsV1 {
    pub(crate) fn stage(&mut self, madi:u64, declared:Option<&RecordFieldType>,
        nominals:&BTreeMap<String,(u8,[u8;32])>, value:&Value,
        source:Option<&crate::authored_project::registration::ResolvedRegisteredAtomResultTypeV1>,
        contracts:&[crate::registered_atom_contract::RecordedAtomContract]) {
        let candidate=(|| {
            let declared=declared.ok_or_else(||
                "E_UNSUPPORTED_RESULT_EVIDENCE: 출력의 정적 결과씨 공급이 없습니다".to_owned())?;
            let declared=crate::tuple_saved_type_plan::resolve_nominal_type(declared,nominals);
            let context=crate::registered_atom_contract::output_evidence::OutputValueContextV1{source,contracts};
            let saved=crate::ddn_runtime::resource_value_from_typed_value_with_output(value,&declared,Some(&context))
                .map_err(|error|format!("E_UNSUPPORTED_RESULT_EVIDENCE: {error}"))?;
            let mut type_bytes=Vec::new();declared.encode_canon(&mut type_bytes);
            // Output has its own strict type context; ordinary saved field
            // decoding must continue to reject the output-only 05 leaf.
            let decoded=crate::unit_wire::decode_result_output_field_type(&type_bytes)
                .map_err(|_|"E_UNSUPPORTED_RESULT_EVIDENCE: 출력 정본씨가 유효하지 않습니다".to_owned())?;
            if decoded!=declared {return Err("E_UNSUPPORTED_RESULT_EVIDENCE: 출력 정본씨가 일치하지 않습니다".into());}
            let mut value_bytes=Vec::new();saved.encode_canon(&mut value_bytes);
            if type_bytes.len().checked_add(value_bytes.len())
                .is_none_or(|length|length>MAX_STAGED_BYTES) {
                return Err("E_UNSUPPORTED_RESULT_EVIDENCE: 출력 증거 한도를 넘었습니다".into());
            }
            Ok(StagedOutputV1{madi,type_bytes,value_bytes})
        })();
        self.rows.push(candidate);
    }

    pub(crate) fn len(&self)->usize { self.rows.len() }

    pub(crate) fn encode_paused(&self) -> Option<Vec<u8>> {
        const MAX_BYTES: usize = 2_000_000;
        let raw_bytes = self.rows.iter().try_fold(0usize, |size, row| {
            let length = match row {
                Ok(row) => row.type_bytes.len().checked_add(row.value_bytes.len())?,
                Err(message) => message.len(),
            };
            size.checked_add(length)?.checked_add(64).filter(|total| *total <= MAX_BYTES)
        })?;
        let bytes = serde_json::to_vec(&self.rows).ok()?;
        (bytes.len() <= MAX_BYTES && raw_bytes <= MAX_BYTES).then_some(bytes)
    }

    pub(crate) fn decode_paused(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > 2_000_000 { return None; }
        serde_json::from_slice(bytes).ok().map(|rows| Self { rows })
    }

    /// Parallel branches merge in the evaluator's existing provider order,
    /// not callback order, display line numbers or map iteration at the host.
    pub(crate) fn extend_since(&mut self, other:&Self, start:usize) {
        // F5-GA[OUTPUT_PREFIX]: 제품 caller는 같은 provider base에서 보존한 prefix 길이 또는0만 전달한다. rows는 private이며 stage/merge는 append만 하고 성공한 snapshot/child 복원도 그 prefix를 보존한다.
        self.rows.extend_from_slice(&other.rows[start..]);
    }

    pub(super) fn into_checked_madi(self,madi:u64)->Result<Vec<StagedOutputV1>,String> {
        let mut checked=Vec::new();
        checked.try_reserve(self.rows.len()).map_err(|_|
            "E_UNSUPPORTED_RESULT_EVIDENCE: 출력 증거 메모리 한도를 확인할 수 없습니다".to_owned())?;
        for row in self.rows {
            let row=row?;
            if row.madi!=madi {
                return Err("E_RESULT_EMISSION_ORDER: 다른 마디의 출력 후보입니다".into());
            }
            checked.push(row);
        }
        Ok(checked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ddn_runtime::{DdnProgram,DdnRunner};
    use crate::runtime_surface::DEFAULT_UPDATE_NAME;
    use ddonirang_core::{Fixed64,InputSnapshot,InputSource,platform::NuriWorld};
    use std::collections::HashMap;

    fn run(source:&str)->crate::ddn_runtime::DdnRunOutput {
        let mut program=DdnProgram::from_v25_source(source,"typed-result.ddn").unwrap();
        program.prepare_temporary_source_execution().unwrap();
        let input=InputSnapshot{tick_id:0,dt:Fixed64::from_i64(1),keys_pressed:0,
            last_key_name:String::new(),pointer_x_i32:0,pointer_y_i32:0,
            ai_injections:vec![],net_events:vec![],frame_source:InputSource::Person,rng_seed:0};
        DdnRunner::new(program,DEFAULT_UPDATE_NAME)
            .run_update(&NuriWorld::new(),&input,&HashMap::new()).unwrap()
    }

    #[test]
    fn evaluator_preserves_different_numeric_types_with_same_value_shape() {
        let output=run("1 보여주기. 1.0 보여주기.");
        let rows=&output.result_emissions.rows;
        assert_eq!(rows.len(),2);
        let a=rows[0].as_ref().unwrap();let b=rows[1].as_ref().unwrap();
        assert_ne!(a.type_bytes,b.type_bytes);
        assert_ne!(a.value_bytes,b.value_bytes);
        assert_eq!(output.display_outputs[0].text,"1");
        assert_eq!(output.display_outputs[1].text,"1/1");
        let number = |text:&str| text.strip_suffix("/1").unwrap_or(text).to_owned();
        assert_eq!(number(&output.display_outputs[0].text),number(&output.display_outputs[1].text));
    }

    #[test]
    fn evaluator_preserves_exact_values_even_when_display_rounds_equal() {
        let output=run("1.0000001 보여주기. 1.0000002 보여주기.");
        let a=output.result_emissions.rows[0].as_ref().unwrap();
        let b=output.result_emissions.rows[1].as_ref().unwrap();
        assert_eq!(a.type_bytes,b.type_bytes);assert_ne!(a.value_bytes,b.value_bytes);
        let rounded = |text:&str| {
            let (n,d)=text.split_once('/').unwrap();
            let (n,d)=(n.parse::<u64>().unwrap(),d.parse::<u64>().unwrap());
            (n*1_000_000+d/2)/d
        };
        assert_eq!(rounded(&output.display_outputs[0].text),1_000_000);
        assert_eq!(rounded(&output.display_outputs[0].text),rounded(&output.display_outputs[1].text));
    }

    #[test]
    fn course_optional_outputs_preserve_declared_type_and_evaluated_value() {
        use ddonirang_core::platform::ResourceValue;

        // The same source and arguments as the four official single-output cases.
        for (source, inner, expected_value) in [
            ("((차림=차림[19,27]) 마지막 찾기) 보여주기.\n", "바른수",
                ResourceValue::Fixed64(Fixed64::from_i64(27))),
            ("((글=\"42\") 숫자로 바꾸기) 보여주기.\n", "셈수",
                ResourceValue::Fixed64(Fixed64::from_i64(42))),
            ("((차림=차림[31,39],값=40) 자리 찾아보기) 보여주기.\n", "바른수",
                ResourceValue::None),
            ("((차림=차림[31,39]) 첫번째 찾기) 보여주기.\n", "바른수",
                ResourceValue::Fixed64(Fixed64::from_i64(31))),
        ] {
            let output = run(source);
            let rows = output.result_emissions.into_checked_madi(0)
                .unwrap_or_else(|error| panic!("{source}: {error}"));
            let [row] = rows.as_slice() else { panic!("{source}: expected one emission"); };
            let kind = crate::unit_wire::decode_result_output_field_type(&row.type_bytes).unwrap();
            assert_eq!(kind, RecordFieldType::Applied {
                name: "있없".into(),
                args: vec![RecordFieldType::Named { name: inner.into() }],
            }, "{source}");
            let mut expected_bytes = Vec::new();
            expected_value.encode_canon(&mut expected_bytes);
            assert_eq!(row.value_bytes, expected_bytes, "{source}");
        }
    }

    #[test]
    fn tuple_positions_and_fraction_are_supplied_by_the_compilation_owner() {
        let output=run("(1, 1 / 3) 보여주기.");
        let row=output.result_emissions.rows[0].as_ref().unwrap();
        let kind=crate::unit_wire::decode_recorded_field_type(&row.type_bytes).unwrap();
        assert!(matches!(kind,RecordFieldType::Tuple{..}));
        assert!(!row.value_bytes.is_empty());
    }

    #[test]
    fn missing_type_never_uses_the_runtime_value_to_issue_an_identity() {
        let mut staged=StagedResultEmissionsV1::default();
        staged.stage(0,None,&BTreeMap::new(),&Value::Bool(true),None,&[]);
        assert!(staged.rows[0].as_ref().unwrap_err().starts_with("E_UNSUPPORTED_RESULT_EVIDENCE"));
    }

    #[test]
    fn b3_atom_output_type_codec_is_strict_and_not_saved_admission() {
        let kind=RecordFieldType::RegisteredAtomV1;
        let mut bytes=Vec::new();kind.encode_canon(&mut bytes);
        assert_eq!(bytes,[5,1,0]);
        assert_eq!(crate::unit_wire::decode_result_output_field_type(&bytes).unwrap(),kind);
        assert!(crate::unit_wire::decode_recorded_field_type(&bytes).is_err());
        for bad in [&[][..],&[5][..],&[5,1][..],&[5,2,0][..],&[5,1,0,0][..],&[13,1,0][..]] {
            assert!(crate::unit_wire::decode_result_output_field_type(bad).is_err(),"{bad:?}");
        }
        let nested=RecordFieldType::Tuple{items:vec![kind]};
        let mut bytes=Vec::new();nested.encode_canon(&mut bytes);
        assert_eq!(crate::unit_wire::decode_result_output_field_type(&bytes).unwrap(),nested);
        assert!(crate::unit_wire::decode_recorded_field_type(&bytes).is_err());
    }

    #[test]
    fn b3_atom_output_type_without_source_proof_rejects_non_atom_carrier() {
        let mut staged=StagedResultEmissionsV1::default();
        staged.stage(0,Some(&RecordFieldType::RegisteredAtomV1),&BTreeMap::new(),&Value::Bool(true),None,&[]);
        assert!(staged.into_checked_madi(0).is_err());
    }

    #[test]
    fn b3_atom_output_direct_alias_and_tuple_use_actual_source_owner() {
        let output=run("표지 := #표지. 표지 보여주기. #표지 보여주기. (표지,1 / 3) 보여주기.");
        let rows=output.result_emissions.into_checked_madi(0).unwrap();
        assert_eq!(rows.len(),3);
        assert_eq!(rows[0].type_bytes,[5,1,0]);
        assert_eq!(rows[0].value_bytes[0],0x0d);
        assert_eq!(rows[0].type_bytes,rows[1].type_bytes);
        assert_eq!(rows[0].value_bytes,rows[1].value_bytes);
        let kind=crate::unit_wire::decode_result_output_field_type(&rows[2].type_bytes).unwrap();
        assert!(matches!(&kind,RecordFieldType::Tuple{items} if items[0]==RecordFieldType::RegisteredAtomV1));
    }
}
