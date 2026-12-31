//! Private A.5 aggregation. Inputs come only from the restored project owner
//! and its complete sealed root/DDN capture list, never from a selected tab.
use ddonirang_lang::lexer::lesson_words::{JA, KO};
use std::collections::BTreeSet;

pub(super) struct OwnedFile<'a> {
    pub path: &'a str,
    pub text: &'a str,
    pub captured_text: &'a str,
    pub owner_kind: &'a str,
    pub owner_id: &'a str,
    pub japanese_selected: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct SelectedFile<'a> {
    pub path: &'a str,
    pub owner_kind: &'a str,
    pub owner_id: &'a str,
    pub canonical_name: &'static str,
}

pub(super) fn inspect<'a>(files: &[OwnedFile<'a>], capture_paths: &[&str])
    -> Result<Vec<SelectedFile<'a>>, &'static str> {
    let mut paths = BTreeSet::new();
    let mut selected = Vec::new();
    for file in files {
        if !paths.insert(file.path) || file.text != file.captured_text
            || !matches!(file.owner_kind, "root" | "module") || file.owner_id.is_empty() {
            return Err("E_OWNED_SOURCE_LANGUAGE_OWNERSHIP");
        }
        // Existing exact byte-zero language selection: no mark means Korean.
        // A Japanese mark also needs the actual checked per-source context.
        let canonical_name = match file.text.lines().next().unwrap_or("") {
            first if first == KO.header => KO.canonical_name,
            first if first == JA.header && file.japanese_selected => JA.canonical_name,
            first if first.starts_with("#!") => return Err("E_OWNED_SOURCE_LANGUAGE_SELECTION"),
            _ if file.text.starts_with('\u{feff}') => return Err("E_OWNED_SOURCE_LANGUAGE_SELECTION"),
            _ => KO.canonical_name,
        };
        selected.push(SelectedFile {path: file.path, owner_kind: file.owner_kind,
            owner_id: file.owner_id, canonical_name});
    }
    let captures = capture_paths.iter().copied().collect::<BTreeSet<_>>();
    if paths.is_empty() || captures.len() != capture_paths.len() || paths != captures {
        return Err("E_OWNED_SOURCE_LANGUAGE_INCOMPLETE");
    }
    selected.sort_by_key(|file| file.path);
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn file<'a>(path: &'a str, text: &'a str, japanese: bool) -> OwnedFile<'a> {
        OwnedFile {path, text, captured_text: text, owner_kind: "module", owner_id: "checked-owner-fixture", japanese_selected: japanese}
    }
    #[test] fn complete_one_includes_unreached_owned_files_and_ignores_identifier_script() {
        let files=[file("main.ddn","실행 日本語",false),file("unused.ddn","#!한국어\n// unused",false)];
        let rows=inspect(&files,&["main.ddn","unused.ddn"]).unwrap();
        assert_eq!(rows.len(),2);assert!(rows.iter().all(|r|r.canonical_name=="한국어"));
    }
    #[test] fn complete_two_uses_per_file_checked_selection_not_project_profile() {
        let files=[file("root.ddn","뿌리",false),file("included.ddn","#!日本語\n登録済み",true)];
        let rows=inspect(&files,&["root.ddn","included.ddn"]).unwrap();
        assert_eq!(rows.iter().map(|r|r.canonical_name).collect::<BTreeSet<_>>().len(),2);
    }
    #[test] fn missing_or_extra_capture_is_incomplete() {
        let files=[file("main.ddn","값",false)];
        for captures in [vec![],vec!["main.ddn","outside.ddn"],vec!["main.ddn","main.ddn"]] {
            assert_eq!(inspect(&files,&captures).unwrap_err(),"E_OWNED_SOURCE_LANGUAGE_INCOMPLETE");
        }
    }
    #[test] fn unknown_or_unbound_language_is_not_zero() {
        for text in ["#!Türkçe\n", "#!日本語\n", "\u{feff}#!한국어"] {
            assert_eq!(inspect(&[file("main.ddn",text,false)],&["main.ddn"]).unwrap_err(),"E_OWNED_SOURCE_LANGUAGE_SELECTION");
        }
    }
    #[test] fn capture_bytes_and_unique_ownership_are_required() {
        let mut f=file("main.ddn","A",false);f.captured_text="B";
        assert!(inspect(&[f],&["main.ddn"]).is_err());
        assert!(inspect(&[file("main.ddn","A",false),file("main.ddn","A",false)],&["main.ddn"]).is_err());
    }
}
