//! Crate-private expectations supplied by the actual execution owner.
//! These values are not an identity issuer, authorization token or JSON API.
//! Only the runtime owner can establish their provenance at the call site.

fn fail(message: &str) -> String { format!("E_AUTHORED_BOGAE: {message}") }

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BranchContext {
    pub(crate) parent_run_id: String,
    pub(crate) madi: u64,
    pub(crate) state_hash: String,
}

impl BranchContext {
    pub(crate) fn check_metadata(&self, parent: Option<&str>, madi: Option<u64>, state: Option<&str>)
        -> Result<(), String>
    {
        if self.parent_run_id.is_empty() || self.state_hash.is_empty()
            || parent != Some(self.parent_run_id.as_str()) || madi != Some(self.madi)
            || state != Some(self.state_hash.as_str()) {
            return Err(fail("축 표본의 branch 출처가 다릅니다"));
        }
        Ok(())
    }
}

pub(crate) fn check_optional_branch(expected: Option<&BranchContext>, parent: Option<&str>,
    madi: Option<u64>, state: Option<&str>) -> Result<Option<BranchContext>, String>
{
    if let Some(expected) = expected {
        expected.check_metadata(parent, madi, state)?;
        return Ok(Some(expected.clone()));
    }
    if parent.is_some_and(|s| !s.is_empty()) || madi.is_some() || state.is_some_and(|s| !s.is_empty()) {
        return Err(fail("branch 표본에는 명시된 부모 문맥이 필요합니다"));
    }
    Ok(None)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExecutionBranch {
    pub(crate) source_identity: String,
    pub(crate) revision_identity: String,
    pub(crate) run_id: String,
    pub(crate) lock_identity: String,
    pub(crate) parent: BranchContext,
}

pub(crate) struct FrameContext<'a> {
    pub(crate) source: Option<&'a str>,
    pub(crate) revision: Option<&'a str>,
    pub(crate) run: Option<&'a str>,
    pub(crate) lock: Option<&'a str>,
    pub(crate) madi: u64,
    pub(crate) state_hash: Option<&'a str>,
}

impl ExecutionBranch {
    pub(crate) fn check_request(&self, source: &str, revision: &str, madi: u64) -> Result<(), String> {
        self.parent.check_metadata(Some(&self.parent.parent_run_id), Some(self.parent.madi), Some(&self.parent.state_hash))?;
        if self.source_identity.is_empty() || self.revision_identity.is_empty() || self.run_id.is_empty()
            || source != self.source_identity || revision != self.revision_identity {
            return Err(fail("갈래 문맥과 보기의 원문·판본·실행이 다릅니다"));
        }
        if madi < self.parent.madi {
            return Err(fail("부모의 과거 마디를 자식 갈래로 표시할 수 없습니다"));
        }
        Ok(())
    }

    pub(crate) fn check_frame(&self, frame: FrameContext<'_>) -> Result<(), String> {
        if frame.source != Some(self.source_identity.as_str())
            || frame.revision != Some(self.revision_identity.as_str())
            || frame.run != Some(self.run_id.as_str())
            || frame.lock.unwrap_or("") != self.lock_identity {
            return Err(fail("갈래 frame의 source·revision·run·lock 출처가 다르거나 없습니다"));
        }
        if frame.madi < self.parent.madi {
            return Err(fail("부모 frame을 자식 갈래 prefix에 섞을 수 없습니다"));
        }
        if frame.state_hash.is_none_or(str::is_empty)
            || (frame.madi == self.parent.madi && frame.state_hash != Some(self.parent.state_hash.as_str())) {
            return Err(fail("갈래 frame의 실제 상태 또는 부모 접점 상태가 다릅니다"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn context() -> ExecutionBranch {
        ExecutionBranch { source_identity: "source-a".into(), revision_identity: "revision-a".into(),
            run_id: "child-a".into(), lock_identity: "lock-a".into(),
            parent: BranchContext { parent_run_id: "parent-a".into(), madi: 4, state_hash: "state-a".into() } }
    }
    fn frame<'a>(b: &'a ExecutionBranch, madi: u64, state: &'a str) -> FrameContext<'a> {
        FrameContext { source: Some(&b.source_identity), revision: Some(&b.revision_identity),
            run: Some(&b.run_id), lock: Some(&b.lock_identity), madi, state_hash: Some(state) }
    }
    #[test] fn accepts_exact_owner_expectations_and_distinct_later_state() {
        let b=context(); b.check_request("source-a", "revision-a", 5).unwrap();
        b.check_frame(frame(&b, 4, "state-a")).unwrap(); b.check_frame(frame(&b, 5, "state-b")).unwrap();
        b.parent.check_metadata(Some("parent-a"), Some(4), Some("state-a")).unwrap();
    }
    #[test] fn rejects_each_parent_coordinate_and_empty_expectations() {
        let b=context();
        assert!(b.parent.check_metadata(Some("other"), Some(4), Some("state-a")).is_err());
        assert!(b.parent.check_metadata(Some("parent-a"), Some(3), Some("state-a")).is_err());
        assert!(b.parent.check_metadata(Some("parent-a"), Some(4), Some("other")).is_err());
        assert!(b.parent.check_metadata(None, None, None).is_err());
        let mut empty=b; empty.parent.parent_run_id.clear();
        assert!(empty.check_request("source-a", "revision-a", 5).is_err());
    }
    #[test] fn rejects_foreign_or_absent_source_revision_run_and_lock() {
        let b=context();
        for field in 0..4 {
            let mut f=frame(&b, 5, "state-b");
            match field {0=>f.source=Some("other"),1=>f.revision=Some("other"),2=>f.run=Some("parent-a"),_=>f.lock=Some("other")}
            assert!(b.check_frame(f).is_err());
            let mut f=frame(&b, 5, "state-b");
            match field {0=>f.source=None,1=>f.revision=None,2=>f.run=None,_=>f.lock=None}
            assert!(b.check_frame(f).is_err());
        }
        assert!(b.check_request("other", "revision-a", 5).is_err());
        assert!(b.check_request("source-a", "other", 5).is_err());
    }
    #[test] fn rejects_parent_prefix_and_anchor_state_without_requiring_later_state_equality() {
        let b=context(); assert!(b.check_request("source-a", "revision-a", 3).is_err());
        assert!(b.check_frame(frame(&b, 3, "state-a")).is_err());
        assert!(b.check_frame(frame(&b, 4, "other")).is_err());
        assert!(b.check_frame(frame(&b, 5, "")).is_err());
        let mut unlocked=b; unlocked.lock_identity.clear();
        let mut f=frame(&unlocked, 5, "state-b"); f.lock=None; unlocked.check_frame(f).unwrap();
    }
    #[test] fn unbound_branch_cannot_be_relabelled_as_an_ordinary_run() {
        assert!(check_optional_branch(None, None, None, None).unwrap().is_none());
        assert!(check_optional_branch(None, Some(""), None, Some("")).unwrap().is_none());
        assert!(check_optional_branch(None, Some("parent-a"), None, None).is_err());
        assert!(check_optional_branch(None, None, Some(0), None).is_err());
        assert!(check_optional_branch(None, None, None, Some("state-a")).is_err());
        let b=context();
        assert_eq!(check_optional_branch(Some(&b.parent),Some("parent-a"),Some(4),Some("state-a")).unwrap(),Some(b.parent));
    }
}
