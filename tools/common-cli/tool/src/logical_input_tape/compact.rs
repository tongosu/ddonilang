//! Single-file direct input only. Read cursors cannot issue a recording,
//! pass an authored checkpoint gate, or supply original result evidence.
use super::*;

const CHECKPOINT_INTERVAL: u64 = 600;

pub(crate) struct CompactRun {
    live: LogicalInputSession,
    events: BTreeMap<u64, Vec<LogicalEvent>>,
    proofs: Vec<[u8; 32]>,
    checkpoints: BTreeMap<u64, LogicalInputSession>,
}

impl LogicalInputSession {
    // Only for a private, completed read boundary. The cursor receives
    // its own meter, slice, emission owner, and world.
    fn fork_for_observation(&self) -> Result<Self, String> {
        self.require_madi_boundary()?;
        let mut world = ddonirang_core::platform::DetNuri::new();
        *world.world_mut() = self.world.world().clone();
        Ok(Self {
            result_emissions: crate::replay_evidence::ResultEmissionSinkV1::
                for_private_continuation_cursor(self.result_emissions.next_madi()),
            result_evidence_required: false,
            result_original_start: None,
            binding: self.binding.clone(),
            runner: self.runner.fork_for_observation()?,
            world,
            settled: self.settled.clone(),
            private_cursor: true,
            frames: Vec::new(),
            core_inputs: Vec::new(),
            receipts: Vec::new(),
            failure: None,
            pending_madi: None,
            handed_off_madi: false,
            last_bogae_projection: self.last_bogae_projection.clone(),
            display_outputs: self.display_outputs.clone(),
            human_output_history: self.human_output_history.clone(),
            last_observation_table: self.last_observation_table.clone(),
            observation_frames: Vec::new(),
        })
    }

    fn observation_proof(&self, value: &serde_json::Value) -> Result<[u8; 32], String> {
        let core = self.core_inputs.last().ok_or("E_LOGICAL_INPUT_MISSING_CORE")?;
        if core.tick_id + 1 != self.result_emissions.next_madi()
            || core.rng_seed != ddonirang_core::deterministic_mix::tick_seed(self.binding.initial_rng, core.tick_id)
            || core.dt.raw_i64() != self.binding.dt_raw {
            return Err("E_RESULT_RNG_MISMATCH".into());
        }
        let mut digest = Sha256::new();
        digest.update(core.tick_id.to_be_bytes());
        digest.update(core.rng_seed.to_be_bytes());
        digest.update(serde_json::to_vec(value).map_err(|e| e.to_string())?);
        Ok(digest.finalize().into())
    }

    fn take_observation_proof(&mut self, value: &serde_json::Value) -> Result<[u8; 32], String> {
        let proof = self.observation_proof(value)?;
        self.frames.clear();
        self.core_inputs.clear();
        crate::unit_wire::clear_retained_json_rows(&mut self.receipts);
        crate::unit_wire::clear_retained_json_rows(&mut self.observation_frames);
        Ok(proof)
    }
}

impl CompactRun {
    pub(crate) fn new(mut live: LogicalInputSession) -> Result<Self, String> {
        if live.result_emissions.next_madi() != 0 || live.result_evidence_required {
            return Err("E_RESULT_FRESH_START_REQUIRED".into());
        }
        live.private_cursor = true;
        let mut checkpoints = BTreeMap::new();
        checkpoints.insert(0, live.fork_for_observation()?);
        Ok(Self { live, events: BTreeMap::new(), proofs: Vec::new(), checkpoints })
    }

    pub(crate) fn step(&mut self, input: &LogicalSnapshot) -> Result<serde_json::Value, String> {
        if !self.live.frames.is_empty() {
            return Err("E_LOGICAL_INPUT_SESSION_ABORTED".into());
        }
        let result = self.live.step(input)?;
        if result["bogae_projection"]["schema"] == "ddn.bogae_projection.v2" {
            let reason = "E_RESUME_EXECUTION_STATE_UNSUPPORTED: 전체 관찰이 필요한 보개는 일반 실행을 사용하세요";
            self.live.reject_input(reason.to_owned());
            return Err(reason.into());
        }
        let proof = self.live.take_observation_proof(&result).map_err(|reason| {
            self.live.reject_input(reason.clone());
            reason
        })?;
        if !input.events.is_empty() {
            self.events.insert(input.madi, input.events.clone());
        }
        self.proofs.push(proof);
        let next = self.live.result_emissions.next_madi();
        if next % CHECKPOINT_INTERVAL == 0 {
            // A runner with a pending continuation is never a read checkpoint.
            if let Ok(cursor) = self.live.fork_for_observation() {
                self.checkpoints.insert(next, cursor);
            }
        }
        Ok(result)
    }

    fn snapshot(&self, cursor: &LogicalInputSession, madi: u64) -> Result<LogicalSnapshot, String> {
        let events = self.events.get(&madi).cloned().unwrap_or_default();
        let mut held = cursor.settled.clone();
        for event in &events {
            let state = held.get_mut(&event.channel).ok_or("E_LOGICAL_INPUT_SCHEMA")?;
            match event.event {
                EventKind::Press => *state = true,
                EventKind::Release => *state = false,
                EventKind::Repeat => {}
                _ => return Err("E_LOGICAL_INPUT_TEXT_UNSUPPORTED".into()),
            }
        }
        Ok(LogicalSnapshot { madi, events, held })
    }

    fn reproduce(&self, cursor: &mut LogicalInputSession, madi: u64) -> Result<serde_json::Value, String> {
        let input = self.snapshot(cursor, madi)?;
        let result = cursor.step(&input)?;
        let proof = cursor.take_observation_proof(&result)?;
        if self.proofs.get(madi as usize) != Some(&proof) {
            return Err("E_LOGICAL_INPUT_WORLD_MISMATCH".into());
        }
        Ok(result)
    }

    pub(crate) fn read(&self, madi: u64) -> Result<serde_json::Value, String> {
        if madi >= self.proofs.len() as u64 {
            return Err("E_LOGICAL_INPUT_ORDER".into());
        }
        let (&start, checkpoint) = self.checkpoints.range(..=madi).next_back()
            .ok_or("E_LOGICAL_INPUT_MISSING_CHECKPOINT")?;
        let mut cursor = checkpoint.fork_for_observation()?;
        for index in start..madi {
            self.reproduce(&mut cursor, index)?;
        }
        self.reproduce(&mut cursor, madi)
    }

    pub(crate) fn reject(&mut self, message: String) {
        self.live.reject_input(message);
    }

    pub(crate) fn materialize(&mut self) -> Result<&mut LogicalInputSession, String> {
        if self.live.failure.is_some() {
            return Err("E_LOGICAL_INPUT_SESSION_ABORTED".into());
        }
        if self.live.frames.len() == self.proofs.len() {
            return Ok(&mut self.live);
        }
        let mut cursor = self.checkpoints[&0].fork_for_observation()?;
        let mut frames = Vec::with_capacity(self.proofs.len());
        let mut inputs = Vec::with_capacity(self.proofs.len());
        let mut receipts = Vec::with_capacity(self.proofs.len());
        for index in 0..self.proofs.len() as u64 {
            let input = self.snapshot(&cursor, index)?;
            let result = cursor.step(&input)?;
            if self.proofs[index as usize] != cursor.observation_proof(&result)? {
                return Err("E_LOGICAL_INPUT_WORLD_MISMATCH".into());
            }
            frames.push(cursor.frames.pop().ok_or("E_LOGICAL_INPUT_MISSING_FRAME")?);
            inputs.push(cursor.core_inputs.pop().ok_or("E_LOGICAL_INPUT_MISSING_CORE")?);
            receipts.push(cursor.receipts.pop().ok_or("E_LOGICAL_INPUT_MISSING_RECEIPT")?);
            crate::unit_wire::clear_retained_json_rows(&mut cursor.observation_frames);
        }
        if cursor.world.world().state_hash() != self.live.world.world().state_hash()
            || cursor.settled != self.live.settled
            || cursor.reconstructed_work_cost() != self.live.reconstructed_work_cost() {
            return Err("E_LOGICAL_INPUT_WORLD_MISMATCH".into());
        }
        self.live.frames = frames;
        self.live.core_inputs = inputs;
        self.live.receipts = receipts;
        Ok(&mut self.live)
    }
}
