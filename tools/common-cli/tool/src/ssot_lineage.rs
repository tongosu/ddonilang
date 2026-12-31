//! Current SSOT lineage shared by every native product front door.
//!
//! These constants are a build-time compatibility anchor. Repository checks
//! verify them against the administrator-owned current manifest and seal.

use serde::{Deserialize, Serialize};

pub const CURRENT_SSOT_VERSION: &str = "24.15.1";
pub const CURRENT_SSOT_BUNDLE_HASH: &str =
    "sha256:9c93730bc0779ec529771984da442737ce55243b10da1f0ed54c9aac1c51182e";
pub const CURRENT_SSOT_MANIFEST_FILE: &str = "SSOT_ALL_MANIFEST_v24.15.1.md";
pub const CURRENT_SSOT_MANIFEST_SHA256: &str =
    "sha256:4ae1f26b93f0cc307620f8c051446a8b0f59238d006533e64bf36cef1a1700f2";
pub const CURRENT_TOOLCHAIN_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectSsotPin {
    Unspecified,
    Current,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ProductSsotLineage {
    pub ssot_version: &'static str,
    pub ssot_bundle_hash: &'static str,
    pub toolchain_version: &'static str,
    pub project_ssot_pin_status: &'static str,
}

impl ProductSsotLineage {
    pub const fn for_project_pin(pin: ProjectSsotPin) -> Self {
        Self {
            ssot_version: CURRENT_SSOT_VERSION,
            ssot_bundle_hash: CURRENT_SSOT_BUNDLE_HASH,
            toolchain_version: CURRENT_TOOLCHAIN_VERSION,
            project_ssot_pin_status: match pin {
                ProjectSsotPin::Unspecified => "unspecified",
                ProjectSsotPin::Current => "current",
            },
        }
    }

    pub const fn for_project_discovery() -> Self {
        Self {
            ssot_version: CURRENT_SSOT_VERSION,
            ssot_bundle_hash: CURRENT_SSOT_BUNDLE_HASH,
            toolchain_version: CURRENT_TOOLCHAIN_VERSION,
            project_ssot_pin_status: "not_checked_discovery",
        }
    }

    pub fn to_stored(self) -> StoredProductSsotLineage {
        StoredProductSsotLineage {
            ssot_version: self.ssot_version.to_string(),
            ssot_bundle_hash: self.ssot_bundle_hash.to_string(),
            toolchain_version: self.toolchain_version.to_string(),
            project_ssot_pin_status: self.project_ssot_pin_status.to_string(),
        }
    }
}

/// Owned lineage carried by persisted project-derived artifacts.
///
/// Empty defaults are accepted by serde only so callers can return a typed,
/// Korean diagnostic for historical lineage-less artifacts. Product builders
/// always populate all four fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct StoredProductSsotLineage {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ssot_version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ssot_bundle_hash: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub toolchain_version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub project_ssot_pin_status: String,
}

impl StoredProductSsotLineage {
    pub fn is_absent(&self) -> bool {
        self.ssot_version.is_empty()
            && self.ssot_bundle_hash.is_empty()
            && self.toolchain_version.is_empty()
            && self.project_ssot_pin_status.is_empty()
    }
}

pub fn validate_stored_product_lineage(lineage: &StoredProductSsotLineage) -> Result<(), String> {
    if lineage.is_absent() {
        return Err(
            "E_ARTIFACT_SSOT_LINEAGE_MISSING 산출물에 SSOT·도구 계보가 없습니다.".to_string(),
        );
    }
    if lineage.ssot_version.is_empty()
        || lineage.ssot_bundle_hash.is_empty()
        || lineage.toolchain_version.is_empty()
        || lineage.project_ssot_pin_status.is_empty()
    {
        return Err(
            "E_ARTIFACT_SSOT_LINEAGE_INCOMPLETE 산출물의 SSOT·도구 계보가 불완전합니다."
                .to_string(),
        );
    }
    if lineage.ssot_version != CURRENT_SSOT_VERSION {
        return Err(format!(
            "E_ARTIFACT_SSOT_VERSION_MISMATCH 산출물={} 도구={}",
            lineage.ssot_version, CURRENT_SSOT_VERSION
        ));
    }
    if lineage.ssot_bundle_hash != CURRENT_SSOT_BUNDLE_HASH {
        return Err(format!(
            "E_ARTIFACT_SSOT_BUNDLE_HASH_MISMATCH 산출물={} 도구={}",
            lineage.ssot_bundle_hash, CURRENT_SSOT_BUNDLE_HASH
        ));
    }
    if !matches!(
        lineage.project_ssot_pin_status.as_str(),
        "current" | "unspecified"
    ) {
        return Err(format!(
            "E_ARTIFACT_PROJECT_SSOT_PIN_STATUS 지원하지 않는 프로젝트 핀 상태입니다: {}",
            lineage.project_ssot_pin_status
        ));
    }
    Ok(())
}

pub fn validate_project_ssot_pin(
    ssot_requires: Option<&str>,
    ssot_bundle_hash: Option<&str>,
) -> Result<ProjectSsotPin, String> {
    match (ssot_requires, ssot_bundle_hash) {
        (None, None) => Ok(ProjectSsotPin::Unspecified),
        (None, Some(_)) => Err(
            "E_PROJECT_SSOT_PIN_INCOMPLETE ssot_bundle_hash가 있지만 ssot_requires가 없습니다."
                .to_string(),
        ),
        (Some(_), None) => Err(
            "E_PROJECT_SSOT_PIN_INCOMPLETE ssot_requires가 있지만 ssot_bundle_hash가 없습니다."
                .to_string(),
        ),
        (Some(version), Some(hash)) => {
            if version != CURRENT_SSOT_VERSION {
                return Err(format!(
                    "E_PROJECT_SSOT_VERSION_MISMATCH 프로젝트={} 도구={}",
                    version, CURRENT_SSOT_VERSION
                ));
            }
            if hash != CURRENT_SSOT_BUNDLE_HASH {
                return Err(format!(
                    "E_PROJECT_SSOT_BUNDLE_HASH_MISMATCH 프로젝트={} 도구={}",
                    hash, CURRENT_SSOT_BUNDLE_HASH
                ));
            }
            Ok(ProjectSsotPin::Current)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_unspecified_legacy_policy_fragment() {
        assert_eq!(
            validate_project_ssot_pin(None, None),
            Ok(ProjectSsotPin::Unspecified)
        );
    }

    #[test]
    fn accepts_exact_current_pin() {
        assert_eq!(
            validate_project_ssot_pin(Some(CURRENT_SSOT_VERSION), Some(CURRENT_SSOT_BUNDLE_HASH)),
            Ok(ProjectSsotPin::Current)
        );
    }

    #[test]
    fn rejects_incomplete_pin() {
        let missing_hash = validate_project_ssot_pin(Some(CURRENT_SSOT_VERSION), None)
            .expect_err("version-only pin must fail");
        assert!(missing_hash.starts_with("E_PROJECT_SSOT_PIN_INCOMPLETE"));

        let missing_version = validate_project_ssot_pin(None, Some(CURRENT_SSOT_BUNDLE_HASH))
            .expect_err("hash-only pin must fail");
        assert!(missing_version.starts_with("E_PROJECT_SSOT_PIN_INCOMPLETE"));
    }

    #[test]
    fn rejects_old_version_and_wrong_hash() {
        let old = validate_project_ssot_pin(Some("20.12.0"), Some(CURRENT_SSOT_BUNDLE_HASH))
            .expect_err("old SSOT pin must fail");
        assert!(old.starts_with("E_PROJECT_SSOT_VERSION_MISMATCH"));

        let wrong_hash = validate_project_ssot_pin(
            Some(CURRENT_SSOT_VERSION),
            Some("sha256:0000000000000000000000000000000000000000000000000000000000000000"),
        )
        .expect_err("wrong bundle hash must fail");
        assert!(wrong_hash.starts_with("E_PROJECT_SSOT_BUNDLE_HASH_MISMATCH"));
    }

    #[test]
    fn exposes_effective_lineage_and_pin_status_for_product_artifacts() {
        let current = ProductSsotLineage::for_project_pin(ProjectSsotPin::Current);
        assert_eq!(current.ssot_version, CURRENT_SSOT_VERSION);
        assert_eq!(current.ssot_bundle_hash, CURRENT_SSOT_BUNDLE_HASH);
        assert_eq!(current.toolchain_version, CURRENT_TOOLCHAIN_VERSION);
        assert_eq!(current.project_ssot_pin_status, "current");

        let unspecified = ProductSsotLineage::for_project_pin(ProjectSsotPin::Unspecified);
        assert_eq!(unspecified.project_ssot_pin_status, "unspecified");
        assert_eq!(
            ProductSsotLineage::for_project_discovery().project_ssot_pin_status,
            "not_checked_discovery"
        );

        let stored = current.to_stored();
        assert_eq!(stored.ssot_version, CURRENT_SSOT_VERSION);
        assert_eq!(validate_stored_product_lineage(&stored), Ok(()));
    }

    #[test]
    fn rejects_missing_partial_and_mismatched_stored_artifact_lineage() {
        assert!(
            validate_stored_product_lineage(&StoredProductSsotLineage::default())
                .unwrap_err()
                .starts_with("E_ARTIFACT_SSOT_LINEAGE_MISSING")
        );

        let mut partial = ProductSsotLineage::for_project_pin(ProjectSsotPin::Current).to_stored();
        partial.toolchain_version.clear();
        assert!(validate_stored_product_lineage(&partial)
            .unwrap_err()
            .starts_with("E_ARTIFACT_SSOT_LINEAGE_INCOMPLETE"));

        let mut old = ProductSsotLineage::for_project_pin(ProjectSsotPin::Current).to_stored();
        old.ssot_version = "20.12.0".to_string();
        assert!(validate_stored_product_lineage(&old)
            .unwrap_err()
            .starts_with("E_ARTIFACT_SSOT_VERSION_MISMATCH"));
    }
}
