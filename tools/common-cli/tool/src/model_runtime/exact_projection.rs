//! Staged exact output fields and view cells use the same producers as the
//! synchronous time-model projection. Their indices survive protected reopen
//! without rerunning a completed field or charging its repeated construction.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExactProjectionState {
    pub(super) owners_indexed: bool,
    fields: Vec<JsonValue>,
    observation_indexed: bool,
    view_index: usize,
    field_index: usize,
    view_started: bool,
    observations: Vec<JsonValue>,
}

impl ExactProjectionState {
    pub(super) fn validate(&self, program: &ModelProgram, request: &RunRequest, context: &ReceiptContext) -> Result<(),ModelExecutionError> {
        let invalid = || exact_slice::custody_error(context, request.span);
        if self.fields.len() > request.output_selection.len()
            || (!self.owners_indexed && !self.fields.is_empty())
            || (self.observation_indexed && self.fields.len() != request.output_selection.len())
            || (!self.observation_indexed && (self.view_index != 0 || self.view_started || self.field_index != 0 || !self.observations.is_empty()))
            || self.view_index > program.ir.views.len()
            || (!self.view_started && self.field_index != 0)
        { return Err(invalid()); }
        if self.view_started {
            let view = program.ir.views.get(self.view_index).ok_or_else(invalid)?;
            if self.field_index >= view.fields.len() { return Err(invalid()); }
        }
        if !self.fields.iter().zip(&request.output_selection).all(|(value,name)| {
            value["name"] == *name && value["numerator"].is_string() && value["denominator"].is_string()
        }) { return Err(invalid()); }
        let expected_rows = program.ir.views[..self.view_index].iter().try_fold(self.field_index, |count,view| count.checked_add(view.fields.len())).ok_or_else(invalid)?;
        if expected_rows != self.observations.len() { return Err(invalid()); }
        // Authenticate the exact ordered prefix independently of the cursor.
        // The original owner already checked the view path and numeric values.
        let expected = program.ir.views.iter().flat_map(|view| view.fields.iter().enumerate()).take(expected_rows);
        if !self.observations.iter().zip(expected).all(|(row,(index,field))| {
            row["name"] == field.name && row["source_start"] == field.span.start && row["source_end"] == field.span.end
                && row["starts_observation_event"] == (index == 0)
        }) { return Err(invalid()); }
        Ok(())
    }

    async fn pause_if_reached(
        &self, solved: &exact_slice::ExactSolveProgress, environment: &BTreeMap<String,ExactQuantity>,
        context: &ReceiptContext, span: ModelSpan, archive: Option<&ModelPassArchive<'_>>,
    ) -> Result<(),ModelExecutionError> {
        if solved.budget.reached(&context.work_cost.borrow()) {
            exact_slice::pause(solved, environment, Some(self), context, span, archive).await?;
        }
        Ok(())
    }

    pub(super) async fn project(
        &mut self, program: &ModelProgram, definition: &ModelDefinition, request: &RunRequest,
        environment: &BTreeMap<String,ExactQuantity>, solved: &exact_slice::ExactSolveProgress,
        context: &ReceiptContext, archive: Option<&ModelPassArchive<'_>>,
    ) -> Result<(),ModelExecutionError> {
        let declarations = result_declarations(definition,request,context,self.owners_indexed)?;
        if !self.owners_indexed {
            self.owners_indexed = true;
            self.pause_if_reached(solved,environment,context,request.span,archive).await?;
        }
        for name in &request.output_selection[self.fields.len()..] {
            self.fields.push(result_field(name,&declarations,request,environment,context)?);
            self.pause_if_reached(solved,environment,context,request.span,archive).await?;
        }
        let by_name = observation_index(&self.fields,request,context,self.observation_indexed)?;
        if !self.observation_indexed {
            self.observation_indexed = true;
            self.pause_if_reached(solved,environment,context,request.span,archive).await?;
        }
        while let Some(view) = program.ir.views.get(self.view_index) {
            if !self.view_started {
                charge_model_elements(context,view.span,1)?;
                if view.fields.is_empty() {
                    self.view_index += 1;
                } else {
                    self.view_started = true;
                }
                self.pause_if_reached(solved,environment,context,view.span,archive).await?;
                if !self.view_started { continue; }
            }
            let field = &view.fields[self.field_index];
            self.observations.push(observation_field(field,self.field_index,request,&by_name,context)?);
            self.field_index += 1;
            if self.field_index == view.fields.len() {
                self.view_index += 1;
                self.field_index = 0;
                self.view_started = false;
            }
            self.pause_if_reached(solved,environment,context,field.span,archive).await?;
        }
        Ok(())
    }

    pub(super) fn finish(self) -> (JsonValue, Vec<JsonValue>) {
        (result_pack_from_fields(self.fields), self.observations)
    }
}
