// canon 관리 명령의 인수·문서 읽기·출력 연결. 계산은 기존 공통 canon kernel이 담당한다.
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use crate::artifact_output::{existing_file_identity_alias, existing_input_output_alias};
use crate::canon as tool_canon;
use crate::file_meta::{split_file_meta, format_file_meta};
use crate::preprocess::{validate_no_legacy_header, validate_no_legacy_boim_surface};

fn read_text_from_path_with_canon_policy(path:&str,legacy_document_bom:bool)->Result<String,String>{
    let mut buf=Vec::new();
    let mut file=std::fs::File::open(path).map_err(|e|format!("파일 열기 실패: {e}"))?;
    file.read_to_end(&mut buf).map_err(|e|format!("파일 읽기 실패: {e}"))?;
    if legacy_document_bom && buf.starts_with(&[0xef,0xbb,0xbf]){
        return String::from_utf8(buf).map_err(|e|format!("E_CLI_READ {e}"));
    }
    crate::native_worker::decode_source(&buf)
}

#[derive(Debug, Clone, Copy)]
enum CanonBridge {
    Age0Step01,
}

impl CanonBridge {
    fn parse(input: &str) -> Result<Self, String> {
        match input {
            "age0_step01" => Ok(Self::Age0Step01),
            _ => Err(format!("알 수 없는 bridge 값: {input}")),
        }
    }
}

fn ddn_output_path(input: &Path, out: &Path) -> PathBuf {
    if out.is_dir() {
        let stem = input.file_stem().and_then(|value| value.to_str()).unwrap_or("output");
        out.join(format!("{stem}.canon.ddn"))
    } else {
        out.to_path_buf()
    }
}

fn protect_primary_output(input: &Path, emit: &str, out: Option<&str>) -> Result<(), String> {
    let Some(out) = out.map(Path::new) else {
        return Ok(());
    };
    let aliases_input = |target: &Path| {
        existing_input_output_alias(input, target) || existing_file_identity_alias(input, target)
    };
    let conflict = match emit {
        "both" => input.file_stem().and_then(|value| value.to_str()).is_some_and(|stem| {
            aliases_input(&out.join(format!("{stem}.canon.ddn")))
                || aliases_input(&out.join(format!("{stem}.fixits.json")))
        }),
        "ddn" => {
            // Keep the established explicit in-place text route. A hard link
            // or a file derived from an output directory is a separate target.
            let target = ddn_output_path(input, out);
            aliases_input(&target) && (out.is_dir() || !existing_input_output_alias(input, out))
        }
        _ => aliases_input(out),
    };
    if conflict {
        return Err("E_CANON_ARTIFACT_SOURCE_CONFLICT 정본화의 별도 출력으로 원문을 덮어쓸 수 없습니다.".into());
    }
    Ok(())
}

fn run_canon(
    input_path: &str,
    emit: &str,
    out: Option<&str>,
    check: bool,
    bridge: Option<CanonBridge>,
    artifacts: crate::canon_artifacts::Paths,
    legacy_diagnostic_display: bool,
) -> Result<(), String> {
    use crate::canon::{V1_ALRIM_PLAN_UNSUPPORTED, V1_BLOCK_EDITOR_PLAN_UNSUPPORTED};
    match emit {
        "alrim-plan-json" => return Err(V1_ALRIM_PLAN_UNSUPPORTED.into()),
        "block-editor-plan-json" => return Err(V1_BLOCK_EDITOR_PLAN_UNSUPPORTED.into()),
        _ => {}
    }
    if !matches!(emit,"ddn"|"guseong-flat-json"|"exec-policy-map-json"|"maegim-control-json"|"fixits-json"|"both") {
        return Err(format!("지원하지 않는 --emit 값: {emit}"));
    }
    let v25_plan: Option<fn(&str) -> Result<String, tool_canon::CanonError>> = match emit {
        "guseong-flat-json" => Some(tool_canon::v25_guseong_plan),
        "maegim-control-json" => Some(tool_canon::v25_maegim_control_plan),
        _ => None,
    };
    if v25_plan.is_some() && bridge.is_some() {
        let plan_name = if emit == "guseong-flat-json" { "구성 계획" } else { "매김 제어 계획" };
        return Err(format!("E_SOURCE_PROFILE_UNSUPPORTED {plan_name}{particle} v1-core-v25 글판을 사용합니다",
            particle = ddonirang_lang::name_particle(&plan_name, "은")));
    }
    let source = read_text_from_path_with_canon_policy(input_path, v25_plan.is_none())?;
    validate_no_legacy_header(&source)?;
    validate_no_legacy_boim_surface(&source)?;
    crate::canon_artifacts::protect_source(&artifacts,Path::new(input_path))?;
    protect_primary_output(Path::new(input_path), emit, out)?;
    let mut fixits = crate::canon_artifacts::term_fixits(&source, Path::new(input_path))?;
    if let Some(project_plan) = v25_plan {
        let input = Path::new(input_path);
        let plan = match project_plan(&source) {
            Ok(plan) => plan,
            Err(error) => {
                crate::canon_artifacts::v25_plan_error_sidecars(&artifacts, &fixits, &error, &source, input)?;
                return Err(error.to_string());
            }
        };
        if check {
            let normalized = crate::runtime_surface::canonicalize_shared_source_with_supported_profile(
                &source, Some("v1-core-v25"),
            )?;
            if normalized.ddn.trim_end() != split_file_meta(&source).stripped.trim_end() {
                crate::canon_artifacts::sidecars(&artifacts, &fixits, "CANON_CHECK_FAIL", "정본 출력과 입력이 다릅니다", None)?;
                return Err("CANON_CHECK_FAIL: 정본 출력과 입력이 다릅니다".into());
            }
        }
        let meta = split_file_meta(&source).meta;
        crate::canon_artifacts::sidecars(&artifacts, &fixits, "OK", "정본화 완료", Some(&meta))?;
        return write_projection(out, &plan);
    }
    if artifacts.fixits.is_some() {
        fixits = crate::canon_artifacts::with_surface_fixits(
            &source, Path::new(input_path), &fixits, legacy_diagnostic_display,
        )?;
    }
    // UTF-8 BOM is a legacy document encoding marker for canon only.
    // The source file is untouched, and run/WASM admission stays strict.
    let meta_parse = split_file_meta(source.strip_prefix('\u{feff}').unwrap_or(&source));
    // Canon owns source normalization, not the run-time top-level VM wrapper.
    // The shared canon kernel already owns the explicit age0 bridge.
    let cleaned = ddonirang_lang::preprocess_frontdoor_source(&meta_parse.stripped);
    let output = match tool_canon::canonicalize(&cleaned, bridge.is_some()) {
        Ok(output)=>output,
        Err(error)=>{crate::canon_artifacts::error_sidecars(&artifacts,&fixits,&error,&source,Path::new(input_path))?;
          return Err(if legacy_diagnostic_display {
              error.to_string()
          } else {
              format!("파싱 실패: {error}")
          });}
    };
    for warning in output.warnings {
        if legacy_diagnostic_display {
            eprintln!("warning: {warning}");
        } else {
            eprintln!("{warning}");
        }
    }
    let projection=match emit {
        "exec-policy-map-json"=>Some(output.exec_policy_map_json.clone()),
        "fixits-json"=>Some(fixits.clone()),_=>None,
    };
    let mut output_body = output.ddn;
    if !output_body.ends_with('\n') {
        output_body.push('\n');
    }
    let cleaned_for_check = strip_leading_lines(&cleaned, meta_parse.meta_lines);
    if check && output_body.trim_end() != cleaned_for_check.trim_end() {
        crate::canon_artifacts::sidecars(&artifacts,&fixits,"CANON_CHECK_FAIL","정본 출력과 입력이 다릅니다",None)?;
        return Err("CANON_CHECK_FAIL: 정본 출력과 입력이 다릅니다".to_string());
    }
    if !meta_parse.dup_keys.is_empty() {
        eprintln!("warning: META_DUP_KEY {}", meta_parse.dup_keys.join(", "));
    }
    let mut output = String::new();
    output.push_str(&format_file_meta(&meta_parse.meta));
    output.push_str(&output_body);

    if emit=="ddn" && fixits.trim()!="[]" && out.is_some_and(|p|std::fs::canonicalize(p).ok()==std::fs::canonicalize(input_path).ok()) {
        return Err("E_CANON_FIXIT_INPLACE fix-it이 필요한 입력은 자동 반영할 수 없습니다.".into());
    }
    crate::canon_artifacts::sidecars(&artifacts,&fixits,"OK","정본화 완료",Some(&meta_parse.meta))?;
    if emit=="both" {
        let directory=out.ok_or("E_CLI_MISSING_OUT 출력 디렉터리가 필요합니다.")?;
        let stem=Path::new(input_path).file_stem().and_then(|s|s.to_str()).ok_or("E_CLI_BAD_PATH 파일 이름이 필요합니다.")?;
        let directory=Path::new(directory);
        crate::canon_artifacts::write(&directory.join(format!("{stem}.canon.ddn")),&output)?;
        crate::canon_artifacts::write(&directory.join(format!("{stem}.fixits.json")),&fixits)?;
        return Ok(());
    }
    if let Some(projection)=projection {
        return write_projection(out, &projection);
    }
    if let Some(out_path) = out {
        let final_path = ddn_output_path(Path::new(input_path), Path::new(out_path));
        std::fs::write(&final_path, output.as_bytes())
            .map_err(|e| format!("canon 출력 실패: {e}"))?;
        if !legacy_diagnostic_display {
            println!("canon_written: {}", final_path.display());
        }
    } else {
        let mut stdout = io::stdout();
        stdout
            .write_all(output.as_bytes())
            .map_err(|e| format!("canon 출력 실패: {e}"))?;
    }
    Ok(())
}

fn write_projection(out: Option<&str>, projection: &str) -> Result<(), String> {
    if let Some(path) = out {
        crate::canon_artifacts::write(Path::new(path), projection)
    } else {
        io::stdout().write_all(projection.as_bytes()).map_err(|error| format!("E_CLI_WRITE {error}"))
    }
}

fn strip_leading_lines(text: &str, count: usize) -> &str {
    if count == 0 {
        return text;
    }
    let mut idx = 0usize;
    let mut skipped = 0usize;
    for chunk in text.split_inclusive('\n') {
        if skipped >= count {
            break;
        }
        idx += chunk.len();
        skipped += 1;
    }
    &text[idx..]
}


#[doc(hidden)]
pub fn detect_legacy_block_header_colon_count(source: &str) -> usize {
    source
        .lines()
        .filter(|line| is_legacy_block_header_colon_line(line))
        .count()
}

fn is_legacy_block_header_colon_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
        return false;
    }
    let Some(colon_pos) = trimmed.find(':') else {
        return false;
    };
    let head = trimmed[..colon_pos].trim();
    if head.is_empty() {
        return false;
    }
    let tail = trimmed[colon_pos + 1..].trim_start();
    if !tail.starts_with('{') {
        return false;
    }
    // 타입 선언/대입/경로 표면은 제외하고, 헤더형 `키워드: {`만 감지한다.
    if head.contains('=') || head.contains("<-") || head.contains('.') {
        return false;
    }
    true
}

#[doc(hidden)]
pub fn append_block_header_warning_if_needed(warnings: &mut Vec<String>, count: usize) {
    if count == 0 {
        return;
    }
    if warnings
        .iter()
        .any(|w| w.contains("W_BLOCK_HEADER_COLON_DEPRECATED"))
    {
        return;
    }
    warnings.push(format!(
        "W_BLOCK_HEADER_COLON_DEPRECATED 블록 헤더의 `키워드:` 표기는 예정된 비권장입니다. `키워드 {{` 표기로 전환하세요 (count={count})"
    ));
}

#[doc(hidden)]
pub fn detect_forbidden_event_surface_alias(source: &str) -> Option<&'static str> {
    for line in source.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        if trimmed.starts_with("알림 \"")
            && (trimmed.contains("\"가 오면") || trimmed.contains("\"이 오면"))
        {
            return Some("prefix_form");
        }
        if trimmed.starts_with('"') && (trimmed.contains(" 일때") || trimmed.contains(" 일때:"))
        {
            return Some("ilttae_form");
        }
        if trimmed.contains("라는 소식") && trimmed.contains("오면") {
            return Some("noun_alias");
        }
        if trimmed.contains("라는 알람") && trimmed.contains("오면") {
            return Some("noun_alias");
        }
    }
    None
}

/// `canon` 뒤의 원래 인수를 받는다. 정책 gate는 호출 입구에서 유지한다.
pub fn run(args:impl IntoIterator<Item=String>)->i32{
    let args=args.into_iter();
            let mut input: Option<String> = None;
            let mut emit = "ddn".to_string();
            let mut out: Option<String> = None;
            let mut check = false;
            let mut legacy_diagnostic_display = false;
            let mut artifacts=crate::canon_artifacts::Paths::default();
            let mut bridge: Option<CanonBridge> = None;
            let remaining: Vec<String> = args.collect();
            let mut idx = 0usize;
            while idx < remaining.len() {
                match remaining[idx].as_str() {
                    "--emit" => {
                        idx += 1;
                        if idx >= remaining.len() {
                            eprintln!("사용법: cargo run -p ddonirang-tool -- canon <file.ddn> [--emit ddn] [--out <path>] [--bridge age0_step01] [--check]");
                            return 2;
                        }
                        emit = remaining[idx].clone();
                    }
                    "--fixits-json"|"--diag-jsonl"|"--meta-out"=>{
                        let option=remaining[idx].clone();idx+=1;
                        if idx>=remaining.len(){eprintln!("{option} 경로가 필요합니다.");return 2;}
                        let path=Some(std::path::PathBuf::from(&remaining[idx]));
                        match option.as_str(){"--fixits-json"=>artifacts.fixits=path,"--diag-jsonl"=>artifacts.diagnostic=path,_=>artifacts.metadata=path}
                    }
                    "--out" => {
                        idx += 1;
                        if idx >= remaining.len() {
                            eprintln!("사용법: cargo run -p ddonirang-tool -- canon <file.ddn> [--emit ddn] [--out <path>] [--bridge age0_step01] [--check]");
                            return 2;
                        }
                        out = Some(remaining[idx].clone());
                    }
                    "--bridge" => {
                        idx += 1;
                        if idx >= remaining.len() {
                            eprintln!("사용법: cargo run -p ddonirang-tool -- canon <file.ddn> [--emit ddn] [--out <path>] [--bridge age0_step01] [--check]");
                            return 2;
                        }
                        match CanonBridge::parse(&remaining[idx]) {
                            Ok(value) => bridge = Some(value),
                            Err(err) => {
                                eprintln!("{err}");
                                return 2;
                            }
                        }
                    }
                    "--legacy-diagnostic-display" => {
                        legacy_diagnostic_display = true;
                    }
                    "--check" => {
                        check = true;
                        idx += 1;
                        continue;
                    }
                    value => {
                        if input.is_none() {
                            input = Some(value.to_string());
                        } else {
                            eprintln!("알 수 없는 인자: {value}");
                            return 2;
                        }
                    }
                }
                idx += 1;
            }

            let input = match input {
                Some(v) => v,
                None => {
                    eprintln!("사용법: cargo run -p ddonirang-tool -- canon <file.ddn> [--emit ddn] [--out <path>] [--bridge age0_step01] [--check]");
                    return 2;
                }
            };
            if let Err(err) = run_canon(&input, &emit, out.as_deref(), check, bridge, artifacts, legacy_diagnostic_display) {
                eprintln!("{err}");
                return 1;
            }

    0
}
