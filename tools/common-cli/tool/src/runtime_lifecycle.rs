//! Existing lifecycle selection shared by actual runtime consumers.
//! Internal Rust transport only; no parser, new surface or persisted identity.
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LifecycleFamily {
    Pan,
    Madang,
}

impl LifecycleFamily {
    pub fn as_korean(self) -> &'static str {
        match self {
            LifecycleFamily::Pan => "판",
            LifecycleFamily::Madang => "마당",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LifecycleTransitionVerb {
    Start,
    Next,
    Call,
}

impl LifecycleTransitionVerb {
    pub fn as_korean(self) -> &'static str {
        match self {
            LifecycleTransitionVerb::Start => "시작하기",
            LifecycleTransitionVerb::Next => "넘어가기",
            LifecycleTransitionVerb::Call => "불러오기",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LifecycleFamilyHint {
    None,
    Pan,
    Madang,
    Ambiguous,
}

impl LifecycleFamilyHint {
    fn has_hint(self) -> bool {
        !matches!(self, LifecycleFamilyHint::None)
    }

    fn as_family(self) -> Option<LifecycleFamily> {
        match self {
            LifecycleFamilyHint::Pan => Some(LifecycleFamily::Pan),
            LifecycleFamilyHint::Madang => Some(LifecycleFamily::Madang),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub enum LifecycleSelectionError {
    Unknown { verb: &'static str, target: String, family: &'static str },
    FamilyConflict { verb: &'static str, target: String, hint_family: &'static str, declared_family: &'static str },
    Ambiguous { verb: &'static str, target: String },
}

#[derive(Clone, Copy, Debug)]
pub struct LifecycleSelection {
    pub family: LifecycleFamily,
    pub index: usize,
    /// Start/Next activate before running; Call preserves the active unit.
    pub activate: bool,
}

pub struct LifecycleView<'a> {
    pub lifecycle_pan_name_to_index: &'a BTreeMap<String, usize>,
    pub lifecycle_madang_name_to_index: &'a BTreeMap<String, usize>,
    pub pan_count: usize,
    pub madang_count: usize,
    pub lifecycle_active_pan: Option<usize>,
    pub lifecycle_active_madang: Option<usize>,
}

impl LifecycleView<'_> {
    fn infer_lifecycle_family(
        &self,
        target_name: Option<&str>,
        default_family: LifecycleFamily,
    ) -> LifecycleFamily {
        let Some(target_name) = target_name else {
            return default_family;
        };
        let named_as_pan = self.lifecycle_pan_name_to_index.contains_key(target_name);
        let named_as_madang = self
            .lifecycle_madang_name_to_index
            .contains_key(target_name);
        match (named_as_pan, named_as_madang) {
            (true, false) => return LifecycleFamily::Pan,
            (false, true) => return LifecycleFamily::Madang,
            _ => {}
        }
        if target_name.ends_with("마당") || target_name.contains("마당") {
            return LifecycleFamily::Madang;
        }
        if target_name.ends_with("판") || target_name.contains("판") {
            return LifecycleFamily::Pan;
        }
        default_family
    }

    fn hinted_lifecycle_family(&self, target_name: &str) -> LifecycleFamilyHint {
        let has_madang = target_name.ends_with("마당") || target_name.contains("마당");
        let has_pan = target_name.ends_with("판") || target_name.contains("판");
        match (has_pan, has_madang) {
            (false, false) => LifecycleFamilyHint::None,
            (true, false) => LifecycleFamilyHint::Pan,
            (false, true) => LifecycleFamilyHint::Madang,
            (true, true) => LifecycleFamilyHint::Ambiguous,
        }
    }

    fn lifecycle_units_len(&self, family: LifecycleFamily) -> usize {
        match family {
            LifecycleFamily::Pan => self.pan_count,
            LifecycleFamily::Madang => self.madang_count,
        }
    }

    fn lifecycle_active_index(&self, family: LifecycleFamily) -> Option<usize> {
        match family {
            LifecycleFamily::Pan => self.lifecycle_active_pan,
            LifecycleFamily::Madang => self.lifecycle_active_madang,
        }
    }

    pub fn select(&self, verb: LifecycleTransitionVerb, target_name: Option<&str>)
        -> Result<Option<LifecycleSelection>, LifecycleSelectionError> {
        let default_family = match verb {
            LifecycleTransitionVerb::Start | LifecycleTransitionVerb::Next => {
                LifecycleFamily::Madang
            }
            LifecycleTransitionVerb::Call => LifecycleFamily::Pan,
        };
        let family = self.infer_lifecycle_family(target_name, default_family);
        let (pan_named_index, madang_named_index, explicit_target_index) = match target_name {
            Some(target_name) => {
                let pan_named_index = self.lifecycle_pan_name_to_index.get(target_name).copied();
                let madang_named_index = self
                    .lifecycle_madang_name_to_index
                    .get(target_name)
                    .copied();
                let explicit_target_index = match family {
                    LifecycleFamily::Pan => pan_named_index,
                    LifecycleFamily::Madang => madang_named_index,
                };
                (pan_named_index, madang_named_index, explicit_target_index)
            }
            None => (None, None, None),
        };
        if let Some(target_name) = target_name {
            let hinted_family = self.hinted_lifecycle_family(target_name);
            let has_family_hint = hinted_family.has_hint();
            let has_any_lifecycle_units =
                self.pan_count != 0 || self.madang_count != 0;
            if matches!(hinted_family, LifecycleFamilyHint::Ambiguous) && has_any_lifecycle_units {
                return Err(LifecycleSelectionError::Ambiguous {
                    verb: verb.as_korean(),
                    target: target_name.to_string(),
                });
            }
            let declared_family = match (pan_named_index, madang_named_index) {
                (Some(_), None) => Some(LifecycleFamily::Pan),
                (None, Some(_)) => Some(LifecycleFamily::Madang),
                _ => None,
            };
            if let (Some(hinted_family), Some(declared_family)) =
                (hinted_family.as_family(), declared_family)
            {
                if hinted_family != declared_family {
                    return Err(LifecycleSelectionError::FamilyConflict {
                        verb: verb.as_korean(),
                        target: target_name.to_string(),
                        hint_family: hinted_family.as_korean(),
                        declared_family: declared_family.as_korean(),
                        });
                }
            }
            if explicit_target_index.is_none() && !has_family_hint && has_any_lifecycle_units {
                return Err(LifecycleSelectionError::Unknown {
                    verb: verb.as_korean(),
                    target: target_name.to_string(),
                    family: family.as_korean(),
                });
            }
        }
        let units_len = self.lifecycle_units_len(family);
        if units_len == 0 { return Ok(None); }
        let (index, activate) = match verb {
            LifecycleTransitionVerb::Start => (explicit_target_index.unwrap_or(0), true),
            LifecycleTransitionVerb::Next => (explicit_target_index.unwrap_or_else(|| {
                match self.lifecycle_active_index(family) {
                    Some(active) if active + 1 < units_len => active + 1,
                    Some(_) | None => 0,
                }
            }), true),
            LifecycleTransitionVerb::Call => (explicit_target_index
                .or_else(|| self.lifecycle_active_index(family)).unwrap_or(0), false),
        };
        Ok(Some(LifecycleSelection { family, index, activate }))
    }
}
