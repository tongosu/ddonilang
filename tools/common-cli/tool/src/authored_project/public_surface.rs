//! Source-owned public declaration facts, never registration or DDL admission.
//! Every exported target must resolve to one actual declaration in the module
//! closure. Types/effects/Definition and Pin issuance remain with their owners.
use super::{ModuleId, ProjectArtifact};
use ddonirang_lang::{CanonProgram, Lexer, ModuleDirectiveContext, ParseMode, Parser, SeedDef, Stmt, TopLevelItem, TokenKind};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone)]
pub(crate) enum DeclarationNode {
    // Any NodeId in these parser nodes is source-local, never a persistent
    // DefinitionIdentity/ParamPinIdentity or a successful type/effect proof.
    Callable(SeedDef),
    Data(Stmt),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::authored_project::{SourceFile,SourceSnapshot};
    const F:&str="(왼값:나눔수~에, 오른값:나눔수~을) 더하다:나눔수:셈씨 := { 더하다 <- 왼값 + 오른값. }.\n";
    const G:&str="(값:나눔수~을) 두배하다:나눔수:셈씨 := { 두배하다 <- 값 + 값. }.\n";
    fn project(public_g:bool,split:bool)->ProjectArtifact {
        let exports=if public_g {"(첫째=더하다, 둘째=두배하다) 드러냄.\n"} else {"(첫째=더하다) 드러냄.\n"};
        let mut files=vec![
            SourceFile{path:"root.ddn".into(),text:format!("(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"main.ddn\",원문=\"main.ddn\"),(이름=모음,머리=\"모음.ddn\",원문={})], 시작=(모듈=앱,정의=실행)) 얽음.\n",if split {"차림[\"모음.ddn\",\"추가.ddn\"]"}else{"\"모음.ddn\""})},
            SourceFile{path:"main.ddn".into(),text:"실행:움직씨 := { 0 보여주기. }.\n".into()},
            SourceFile{path:"모음.ddn".into(),text:format!("#!한국어\n// 日本語 원문 위치\n{exports}{F}{}",if split{""}else{G})},
        ];
        if split {files.push(SourceFile{path:"추가.ddn".into(),text:G.into()});}
        let created=ProjectArtifact::create("v1-core-v25".into(),SourceSnapshot{entry_path:"main.ddn".into(),root_path:Some("root.ddn".into()),files},String::new()).unwrap();
        crate::authored_project::open(created.save().unwrap().as_bytes()).unwrap()
    }
    fn facts(project:&ProjectArtifact)->SourceOwnedPublicFacts {
        let owner=project.authored_identity.modules.iter().find(|m|m.name=="모음").unwrap();
        project.source_owned_public_facts(owner.id.as_str()).unwrap()
    }
    #[test]
    fn r20_public_denominator_uses_all_real_exports_and_declared_pins() {
        let project=project(true,false);let facts=facts(&project);
        assert_eq!(facts.declarations.len(),2);
        assert!(facts.check_export_name_coverage(&["첫째"]).is_err());
        assert!(facts.check_export_name_coverage(&["첫째","둘째"]).is_ok());
        assert!(facts.check_export_name_coverage(&["첫째","둘째","둘째"]).is_err());
        assert_eq!(facts.project_content_sha256,project.content_sha256);
        for (name,count) in [("더하다",2),("두배하다",1)] {
            let row=facts.declarations.iter().find(|r|r.internal_name==name).unwrap();
            let DeclarationNode::Callable(seed)=&row.node else {panic!("실제 callable 원문이어야 합니다")};
            assert_eq!(seed.params.len(),count);assert!(seed.result_type.is_some());
            let text=&project.source_snapshot.files.iter().find(|f|f.path==row.source_path).unwrap().text;
            let start=row.declaration_offset+seed.span.start;let end=row.declaration_offset+seed.span.end;
            assert!(text.get(start..end).unwrap().contains(name));
            assert_eq!(row.source_sha256,hex::encode(<sha2::Sha256 as sha2::Digest>::digest(text.as_bytes())));
        }
    }
    #[test]
    fn r20_private_definition_is_not_public_and_module_fragments_are_not_dropped() {
        let private=project(false,false);let private_facts=facts(&private);
        assert_eq!(private_facts.public_targets(),["더하다".to_string()].into_iter().collect());
        assert!(private_facts.check_export_name_coverage(&["첫째"]).is_ok());
        let split=project(true,true);let split_facts=facts(&split);
        assert_eq!(split_facts.source_paths.len(),2);assert_eq!(split_facts.declarations.len(),2);
        assert_eq!(split_facts.declarations.iter().find(|r|r.internal_name=="두배하다").unwrap().source_path,"추가.ddn");
        let owner=split.authored_identity.modules.iter().find(|m|m.name=="모음").unwrap();
        assert_eq!(split_facts.module,owner.id);
    }
    #[test]
    fn r20_stale_foreign_owner_and_missing_declaration_are_rejected() {
        let mut stale=project(true,false);let owner=stale.authored_identity.modules.iter().find(|m|m.name=="모음").unwrap().id.clone();
        let checked=facts(&stale);checked.recheck(&stale).unwrap();
        stale.content_sha256="00".repeat(32);
        assert!(stale.source_owned_public_facts(owner.as_str()).is_err());
        assert!(checked.recheck(&stale).is_err());
        let good=project(true,false);
        assert!(good.source_owned_public_facts(&"ff".repeat(32)).unwrap_err().contains("MODULE_OWNER_REQUIRED"));
        let mut snapshot=good.source_snapshot.clone();
        let head=snapshot.files.iter_mut().find(|f|f.path=="모음.ddn").unwrap();
        head.text=head.text.replace("둘째=두배하다","둘째=없는정의");
        let created=ProjectArtifact::create("v1-core-v25".into(),snapshot,String::new()).unwrap();
        let changed=crate::authored_project::open(created.save().unwrap().as_bytes()).unwrap();
        let owner=changed.authored_identity.modules.iter().find(|m|m.name=="모음").unwrap();
        let error=changed.source_owned_public_facts(owner.id.as_str()).unwrap_err();
        assert!(error.contains("E_RD457_EXPORT_TARGET_PRIVATE_OR_UNKNOWN"),"{error}");
    }
    #[test]
    fn r20_rootless_existing_first_callable_is_preserved_without_synthetic_root() {
        let raw="(총액합하다=총액합하다) 드러냄.\n(금액:나눔수~에, 세액:나눔수~을~를) 총액합하다{총액합하기}:나눔수:셈씨 := { 총액합하다 <- 금액 + 세액. }.\n";
        let created=ProjectArtifact::create("v1-core-v25".into(),SourceSnapshot{entry_path:"세금.ddn".into(),root_path:None,files:vec![SourceFile{path:"세금.ddn".into(),text:raw.into()}]},"세금".into()).unwrap();
        let original=crate::authored_project::open(created.save().unwrap().as_bytes()).unwrap();
        let owner=&original.authored_identity.modules[0];
        assert!(original.source_owned_public_facts(owner.id.as_str()).is_err());
        let ddl="#!日本語\n(金額:有理数~に, 税額:有理数~を) 合計する:有理数:関数 :={...}.\n";
        let r=ddonirang_lang::ddl::FIRST_CALLABLE_JA_REGISTRATION;
        original.first_callable_registration_context(owner.id.as_str(),"세금.ddn",ddl,"税.ddl",r.language_profile_identity,r.registration_revision).unwrap();
    }
    #[test]
    fn r20_existing_closed_consumer_uses_actual_rooted_public_supply() {
        let original=project(false,false);let mut snapshot=original.source_snapshot.clone();
        snapshot.files.iter_mut().find(|f|f.path=="모음.ddn").unwrap().text=
            "(총액합하다=총액합하다) 드러냄.\n(금액:나눔수~에, 세액:나눔수~을~를) 총액합하다{총액합하기}:나눔수:셈씨 := { 총액합하다 <- 금액 + 세액. }.\n".into();
        let created=ProjectArtifact::create("v1-core-v25".into(),snapshot,String::new()).unwrap();
        let original=crate::authored_project::open(created.save().unwrap().as_bytes()).unwrap();
        let owner=original.authored_identity.modules.iter().find(|m|m.name=="모음").unwrap();
        let ddl="#!日本語\n(金額:有理数~に, 税額:有理数~を) 合計する:有理数:関数 :={...}.\n";
        let r=ddonirang_lang::ddl::FIRST_CALLABLE_JA_REGISTRATION;
        original.first_callable_registration_context(owner.id.as_str(),"모음.ddn",ddl,"税.ddl",r.language_profile_identity,r.registration_revision).unwrap();
    }
    fn rational_body_facts(expression:&str,extra:&str)->SourceOwnedPublicFacts {
        let mut snapshot=project(true,false).source_snapshot;
        let file=snapshot.files.iter_mut().find(|file|file.path=="모음.ddn").unwrap();
        file.text=file.text.replace("더하다 <- 왼값 + 오른값.",
            &format!("더하다 <- {expression}."));
        file.text.push_str(extra);
        let project=ProjectArtifact::create("v1-core-v25".into(),snapshot,String::new()).unwrap();
        let verified=crate::authored_project::open(project.save().unwrap().as_bytes()).unwrap();
        facts(&verified)
    }

    #[test]
    fn r697_public_rational_multiply_and_literal_body_use_real_ast() {
        for (expression,expected) in [
            ("왼값 * 오른값","mul(pin:왼값,pin:오른값)"),
            ("왼값 + 오른값 + (1,1) 나눔수","add(add(pin:왼값,pin:오른값),rational(1,1))"),
            ("왼값 * (2,4) 나눔수","mul(pin:왼값,rational(1,2))"),
            ("왼값 * (-2,4) 나눔수","mul(pin:왼값,rational(-1,2))"),
            ("왼값 - 오른값","sub(pin:왼값,pin:오른값)"),
            ("왼값 + 1","add(pin:왼값,literal(1))"),
        ] {
            let facts=rational_body_facts(expression,"");
            let declaration=facts.declarations.iter().find(|row|row.internal_name=="더하다").unwrap();
            let (_,body)=check_ddl_callable_shape(declaration).unwrap_or_else(|error|panic!("{expression}: {error}"));
            assert_eq!(body,expected);
        }
    }

    #[test]
    fn r697_public_rational_body_rejects_other_calls_and_invalid_constants() {
        for expression in [
            "왼값 / 오른값",
            "왼값 + (1,0) 나눔수",
            "왼값 + (0.5,1) 나눔수",
            "왼값 + (1.0000000000001,1) 나눔수",
            "왼값 + (왼값,1) 나눔수",
            "(왼값) 두배하다",
        ] {
            let facts=rational_body_facts(expression,"");
            let declaration=facts.declarations.iter().find(|row|row.internal_name=="더하다").unwrap();
            assert!(check_ddl_callable_shape(declaration).is_err(),"{expression}");
        }
        let facts=rational_body_facts("왼값 + (1,1) 나눔수",
            "\n(p:수~에,q:수~을) 나눔수:나눔수:셈씨 := { 나눔수 <- (p,q) 유리수. }.\n");
        let declaration=facts.declarations.iter().find(|row|row.internal_name=="더하다").unwrap();
        assert!(check_ddl_callable_shape(declaration).is_err(),"same-spelling user constructor");
    }

}

#[derive(Debug, Clone)]
pub(crate) struct PublicDeclarationFacts {
    external_name: String,
    internal_name: String,
    source_path: String,
    /// AST spans are relative to this verbatim declaration tail, not a new identity.
    declaration_offset: usize,
    source_sha256: String,
    node: DeclarationNode,
    rational_constructor_unshadowed: bool,
    unshadowed_builtins: BTreeSet<&'static str>,
}

impl PublicDeclarationFacts {
    pub(crate) fn external_name(&self) -> &str { &self.external_name }
    pub(crate) fn internal_name(&self) -> &str { &self.internal_name }
    pub(crate) fn source_path(&self) -> &str { &self.source_path }
    pub(crate) fn declaration_offset(&self) -> usize { self.declaration_offset }
    pub(crate) fn source_sha256(&self) -> &str { &self.source_sha256 }
    pub(crate) fn node(&self) -> &DeclarationNode { &self.node }
}

#[derive(Debug, Clone)]
pub(crate) struct SourceOwnedPublicFacts {
    module: ModuleId,
    project_content_sha256: String,
    source_paths: Vec<String>,
    declarations: Vec<PublicDeclarationFacts>,
    private_callables: Vec<PublicDeclarationFacts>,
}

impl SourceOwnedPublicFacts {
    pub(crate) fn module(&self) -> &ModuleId { &self.module }
    pub(crate) fn source_paths(&self) -> &[String] { &self.source_paths }
    pub(crate) fn declarations(&self) -> &[PublicDeclarationFacts] { &self.declarations }
    pub(crate) fn public_targets(&self) -> BTreeSet<String> {
        self.declarations.iter().map(|row| row.internal_name.clone()).collect()
    }
    /// Checks only names, not types/effects/profile/coverage admission.
    pub(crate) fn check_export_name_coverage(&self, names: &[&str]) -> Result<(), String> {
        let expected=self.declarations.iter().map(|row|row.external_name.as_str()).collect::<BTreeSet<_>>();
        let actual=names.iter().copied().collect::<BTreeSet<_>>();
        if actual.len()!=names.len() || actual!=expected {
            return Err("E_PUBLIC_SURFACE_INCOMPLETE: 실제 공개 선언 전체의 대응이 필요합니다".into());
        }
        Ok(())
    }
    pub(crate) fn recheck(&self, project: &ProjectArtifact) -> Result<(),String> {
        let current=from_project(project,self.module.as_str())?;
        if current.project_content_sha256!=self.project_content_sha256 || current.source_paths!=self.source_paths {
            return Err("E_PUBLIC_SURFACE_STALE: 실제 공개 원본 판본이 달라졌습니다".into());
        }
        Ok(())
    }
}

fn declaration_nodes(program: &CanonProgram) -> Vec<(String, DeclarationNode)> {
    let mut nodes=Vec::new();
    fn data(nodes: &mut Vec<(String,DeclarationNode)>, statement: &Stmt) {
        match statement {
            Stmt::Definition{name,..}|Stmt::DerivedBinding{name,..} => nodes.push((name.clone(),DeclarationNode::Data(statement.clone()))),
            Stmt::DeclBlock{items,..} => for item in items {nodes.push((item.name.clone(),DeclarationNode::Data(statement.clone())));},
            _=>{},
        }
    }
    for item in &program.items {
        let TopLevelItem::SeedDef(seed)=item;
        nodes.push((seed.canonical_name.clone(),DeclarationNode::Callable(seed.clone())));
        // The same top-level declaration rule as the existing module owner;
        // callable-local declarations never become public module targets.
        if let Some(body)=&seed.body {
            for statement in &body.stmts {
                if let Stmt::DeclBlock{span,..}=statement {
                    if span.start<=seed.span.start {data(&mut nodes,statement);}
                }
            }
        }
    }
    for statement in &program.root_stmts {data(&mut nodes,statement);}
    nodes
}

pub(super) fn from_project(project: &ProjectArtifact, module_identity: &str) -> Result<SourceOwnedPublicFacts,String> {
    from_project_diagnostic(project, module_identity, None)
}

pub(super) fn from_project_diagnostic(
    project: &ProjectArtifact,
    module_identity: &str,
    diagnostic_out: Option<&mut Option<crate::preprocess::ExecutionDiagnostic>>,
) -> Result<SourceOwnedPublicFacts,String> {
    project.validate()?;
    if project.content_sha256!=project.checksum()? {
        return Err("E_MULTILANG_ORIGINAL_CHECKSUM_STALE: 검증된 원본 판본이 필요합니다".into());
    }
    let module=project.authored_identity.modules.iter().find(|m|m.id.as_str()==module_identity)
        .ok_or("E_MULTILANG_ORIGINAL_MODULE_OWNER_REQUIRED")?;
    let j1=if project.source_profile==ddonirang_lang::ddl::J1_SOURCE_PROFILE{
        Some(ddonirang_lang::ddl::CheckedJ1Profile::resolve(&project.source_profile).map_err(|error|error.to_string())?)
    }else{None};
    let source=super::snapshot_source_selected(&project.source_snapshot,j1)?;
    let directives=match j1{
        Some(profile)=>crate::local_project::resolve_work_project_module_directives_with_j1_profile(&source,&module.head,profile),
        None=>crate::local_project::resolve_work_project_module_directives(&source,&module.head),
    }.map_err(|error| {
        if let Some(out) = diagnostic_out {
            if let Some(diagnostic) = error.cause.as_deref().filter(|cause| cause.phase == "lang_parse") {
                *out = Some(diagnostic.clone());
            }
        }
        format!("{}: {}", error.code, error.message)
    })?;
    if !directives.typed_current {return Err("E_PUBLIC_SURFACE_CURRENT_DECLARATIONS_REQUIRED".into());}
    // Targets come from the real owner's validated exports, not an arbitrary
    // token allowlist or a first-function spelling supplied by the consumer.
    let targets=directives.exports.iter().map(|row|row.internal_name.clone()).collect::<BTreeSet<_>>();
    let context=ModuleDirectiveContext::default().with_public_definitions(targets)
        .with_known_imports(directives.imports.iter().map(|row|row.source.clone()));
    let mut definitions:BTreeMap<String,Vec<PublicDeclarationFacts>>=BTreeMap::new();
    for path in &module.sources {
        let file=project.source_snapshot.files.iter().find(|file|&file.path==path)
            .ok_or("E_MULTILANG_ORIGINAL_SOURCE_REQUIRED")?;
        let (program,offset)=if let Some(profile)=j1{
            let prefix=ddonirang_lang::module_directive::parse_module_directive_prefix_with_j1_profile(&file.text,path,&context,profile).map_err(|error|error.to_string())?;
            if path!=&module.head && (prefix.imports.is_some()||prefix.exports.is_some()){
                return Err("E_PUBLIC_SURFACE_FRAGMENT_DIRECTIVE_UNSUPPORTED: 조각의 별도 공개 결속 공급이 필요합니다".into());
            }
            // The checked J1 parser retains the entire original source. Its
            // node spans are already original coordinates, including the prefix.
            (Parser::parse_unlinked_j1_module(&file.text,path,profile).map_err(|error|error.to_string())?,0)
        }else{
        let (mut source_lexer,_)=Lexer::with_korean_source_header(&file.text).map_err(|error|error.message)?;
        let source_tokens=source_lexer.tokenize().map_err(|error|error.message)?;
        // Module records start with a tuple. Other declarations, including
        // ordinary data in fragments, stay with the same unlinked parser.
        // Keep the existing retired brace directive rejection as well.
        let metadata_prefix=matches!(source_tokens.first().map(|t|&t.kind),Some(TokenKind::LParen))
            || matches!((source_tokens.first().map(|t|&t.kind),source_tokens.get(1).map(|t|&t.kind)),
                (Some(TokenKind::Ident(name)|TokenKind::Josa(name)),Some(TokenKind::LBrace)) if matches!(name.as_str(),"쓰임"|"드러냄"|"공개"));
        let (declaration_source,offset)=if metadata_prefix {
            let prefix=ddonirang_lang::parse_module_directive_prefix(&file.text,path,&context).map_err(|error|error.to_string())?;
            if path!=&module.head && (prefix.imports.is_some()||prefix.exports.is_some()) {
                return Err("E_PUBLIC_SURFACE_FRAGMENT_DIRECTIVE_UNSUPPORTED: 조각의 별도 공개 결속 공급이 필요합니다".into());
            }
            let offset=file.text.len().checked_sub(prefix.declaration_source.len())
                .filter(|offset|file.text.get(*offset..)==Some(prefix.declaration_source.as_str()))
                .ok_or("E_MULTILANG_ORIGINAL_SPAN_SUPPLY_REQUIRED")?;
            (prefix.declaration_source,offset)
        }else {(file.text.clone(),0)};
        let (mut declaration_lexer,_)=Lexer::with_korean_source_header(&declaration_source).map_err(|error|error.message)?;
        let tokens=declaration_lexer.tokenize().map_err(|error|error.message)?;
        let program=Parser::new_v25_with_mode(tokens,ParseMode::Strict)
            .parse_unlinked_module_with_schema_headers(declaration_source,path.clone(),
                // 첫머리를 떼어 낸 글에는 쓰임이 없으므로 별칭은 떼기 전의 글에서 읽는다.
                &crate::local_project::module_sum_headers(&file.text,project.source_snapshot.files.iter()
                    .filter(|other|&other.path!=path&&module.sources.contains(&other.path)).map(|other|other.text.as_str()))
            ).map_err(|error|error.to_string())?;
            (program,offset)
        };
        let fingerprint=hex::encode(<sha2::Sha256 as sha2::Digest>::digest(file.text.as_bytes()));
        for (name,node) in declaration_nodes(&program) {
            definitions.entry(name.clone()).or_default().push(PublicDeclarationFacts{
                external_name:String::new(),internal_name:name,source_path:path.clone(),
                declaration_offset:offset,source_sha256:fingerprint.clone(),node,
                rational_constructor_unshadowed:false,
                unshadowed_builtins: BTreeSet::new(),
            });
        }
    }
    let rational_constructor_unshadowed=!definitions.keys().any(|name|
        ddonirang_lang::stdlib::canonicalize_stdlib_alias(name)=="나눔수" || name=="有理数");
    use ddonirang_lang::stdlib::builtin_registry::{COS, SIN, SQRT, 길이, 글로, 바른수, 아님, 풀기, 변환, 반올림, 바닥};
    let unshadowed_builtins: BTreeSet<_> = [SQRT, SIN, COS, 길이, 글로, 바른수, 아님, 풀기, 변환, 반올림, 바닥, "참", "거짓"].into_iter().filter(|builtin| {
        directives.imports.is_empty() && !definitions.keys().any(|name|
            ddonirang_lang::stdlib::canonicalize_stdlib_alias(name) == *builtin)
    }).collect();
    let mut declarations=Vec::new();
    for export in directives.exports {
        let candidates=definitions.get(&export.internal_name)
            .ok_or("E_PUBLIC_SURFACE_DECLARATION_SUPPLY_REQUIRED: 공개 선언의 실제 원본 공급이 없습니다")?;
        if candidates.len()!=1 {return Err("E_PUBLIC_SURFACE_DECLARATION_AMBIGUOUS: 공개 선언의 실제 소유가 유일하지 않습니다".into());}
        let mut row=candidates[0].clone();
        row.external_name=export.external_name;
        row.rational_constructor_unshadowed=rational_constructor_unshadowed;
        row.unshadowed_builtins = unshadowed_builtins.clone();
        declarations.push(row);
    }
    let exposed: BTreeSet<_> = declarations.iter().map(|row| row.internal_name()).collect();
    let mut private_callables = Vec::new();
    for (name, mut rows) in definitions {
        if exposed.contains(name.as_str()) || rows.len() != 1 {
            continue;
        }
        if let Some(mut row) = rows.pop() {
            if matches!(row.node, DeclarationNode::Callable(_)) {
                row.rational_constructor_unshadowed = rational_constructor_unshadowed;
                row.unshadowed_builtins = unshadowed_builtins.clone();
                private_callables.push(row);
            }
        }
    }
    Ok(SourceOwnedPublicFacts{module:module.id.clone(),project_content_sha256:project.content_sha256.clone(),
        source_paths:module.sources.clone(),declarations,private_callables})
}

#[cfg(test)]
mod r31_j1_public_owner_tests{
    use super::*;
    const SNAPSHOT:&str="{\"root_path\":\"root.ddn\",\"entry_path\":\"main.ddn\",\"files\":[{\"path\":\"root.ddn\",\"text\":\"#!日本語\\n(版=\\\"v25\\\", モジュール群=列[\\n  (名前=アプリ, 見出し=\\\"main.ddn\\\", 原文=\\\"main.ddn\\\"),\\n  (名前=計算, 見出し=\\\"calc.ddn\\\", 原文=\\\"calc.ddn\\\")\\n], 開始=(モジュール=アプリ, 定義=実行)) 構成.\\n\"},{\"path\":\"calc.ddn\",\"text\":\"#!日本語\\n(F=合計, G=倍) 公開.\\n(金額:有理数~に, 税額:有理数~を) 合計:有理数:関数 := {\\n  合計 <- 金額 + 税額.\\n}.\\n(金額:有理数~を) 倍:有理数:関数 := {\\n  倍 <- 金額 + 金額.\\n}.\\n(金額:有理数~を) 内部:有理数:関数 := {\\n  内部 <- 金額 + 金額.\\n}.\\n\"},{\"path\":\"main.ddn\",\"text\":\"#!日本語\\n(計算=計算) 使用.\\n実行:手続き := {\\n  ((税額=(3,1) 有理数, 金額=(12,1) 有理数) 計算.F) 表示.\\n  ((金額=(4,1) 有理数) 計算.G) 表示.\\n}.\\n\"}]}";
    fn project()->ProjectArtifact{
        let snapshot=serde_json::from_str(SNAPSHOT).unwrap();
        let project=ProjectArtifact::create(ddonirang_lang::ddl::J1_SOURCE_PROFILE.into(),snapshot,String::new()).unwrap();
        crate::authored_project::open(project.save().unwrap().as_bytes()).unwrap()
    }
    #[test]fn r31_j1_actual_public_owner_denominator_and_original_spans(){
        let project=project();let module=project.authored_identity.modules.iter().find(|module|module.name=="計算").unwrap();
        let facts=from_project(&project,module.id.as_str()).unwrap();
        assert_eq!(facts.module,module.id);assert_eq!(facts.declarations.len(),2);
        facts.check_export_name_coverage(&["F","G"]).unwrap();assert!(facts.check_export_name_coverage(&["F"]).is_err());
        assert!(!facts.declarations.iter().any(|row|row.internal_name=="内部"));
        for row in &facts.declarations{
            assert_eq!(row.declaration_offset,0);let file=project.source_snapshot.files.iter().find(|file|file.path==row.source_path).unwrap();
            let DeclarationNode::Callable(seed)=&row.node else{panic!("callable owner expected")};
            assert!(file.text[seed.span.start..seed.span.end].contains(&row.internal_name));
            assert_eq!(seed.params[0].type_ref,ddonirang_lang::TypeRef::Named("나눔수".into()));
        }
    }
    #[test]fn r31_j1_same_spelling_other_owner_and_stale_original_refused(){
        let first=project();let second=project();let one=first.authored_identity.modules.iter().find(|m|m.name=="計算").unwrap();
        let two=second.authored_identity.modules.iter().find(|m|m.name=="計算").unwrap();assert_ne!(one.id,two.id);
        assert!(from_project(&first,two.id.as_str()).is_err());let mut stale=first.clone();
        stale.source_snapshot.files.iter_mut().find(|file|file.path=="calc.ddn").unwrap().text.push(' ');
        assert!(from_project(&stale,one.id.as_str()).unwrap_err().contains("CHECKSUM_STALE"));
    }
}


// Source-only check shared by original inspection and actual registration.
pub(crate) struct PublicCallableScopeError {
    message: &'static str,
    source_span: Option<ddonirang_lang::Span>,
}

impl std::fmt::Display for PublicCallableScopeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "E_RESOLVED_SUPPLY: E_DDL_PUBLIC_BODY_SCOPE: {}", self.message)
    }
}

impl PublicCallableScopeError {
    pub(crate) fn source_diagnostic(
        &self,
        declaration: &PublicDeclarationFacts,
        source_text: &str,
    ) -> Option<crate::preprocess::ExecutionDiagnostic> {
        let span = self.source_span?;
        let offset = declaration.declaration_offset();
        let start = offset.checked_add(span.start)?;
        let end = offset.checked_add(span.end)?;
        if start >= end || source_text.get(start..end).is_none() {
            return None;
        }
        Some(crate::preprocess::ExecutionDiagnostic {
            code: "E_DDL_PUBLIC_BODY_SCOPE",
            message: self.to_string(),
            source_path: declaration.source_path().into(),
            span: Some((start, end)),
            phase: "source_prepare",
            cause: None,
            offending_field: None,
            expected: None,
            actual: None,
        })
    }
}

fn public_callable_scope_error(message: &'static str) -> PublicCallableScopeError {
    PublicCallableScopeError { message, source_span: None }
}
impl SourceOwnedPublicFacts {
    fn public_body_audit(&self) -> PublicBodyAudit<'_> {
        PublicBodyAudit { declarations: &self.declarations, private: &self.private_callables,
            active: BTreeSet::new(), proven: BTreeMap::new() }
    }

    pub(crate) fn check_ddl_callable_shape<'a>(&'a self, declaration: &'a PublicDeclarationFacts)
        -> Result<(&'a SeedDef, String), PublicCallableScopeError>
    {
        self.public_body_audit().declaration(declaration)
    }

    pub(crate) fn checked_private_callables(&self) -> Result<Vec<&PublicDeclarationFacts>, PublicCallableScopeError> {
        let mut audit = self.public_body_audit();
        for declaration in &self.declarations {
            audit.declaration(declaration)?;
        }
        Ok(self.private_callables.iter().filter(|row| audit.proven.contains_key(row.internal_name())).collect())
    }
}

#[cfg(test)]
fn check_ddl_callable_shape(declaration: &PublicDeclarationFacts)
    -> Result<(&SeedDef, String), PublicCallableScopeError>
{
    PublicBodyAudit { declarations: &[], private: &[], active: BTreeSet::new(), proven: BTreeMap::new() }
        .declaration(declaration)
}

struct PublicBodyAudit<'a> {
    declarations: &'a [PublicDeclarationFacts],
    private: &'a [PublicDeclarationFacts],
    active: BTreeSet<&'a str>,
    proven: BTreeMap<&'a str, String>,
}

impl<'a> PublicBodyAudit<'a> {
    fn declaration(&mut self, declaration: &'a PublicDeclarationFacts)
        -> Result<(&'a SeedDef, String), PublicCallableScopeError>
    {
        let DeclarationNode::Callable(seed) = declaration.node() else {
            return Err(public_callable_scope_error("공개 비함수의 실제 공급이 필요합니다"));
        };
        let unsupported_pin = seed.params.iter().find(|pin| pin.optional || pin.default_value.is_some());
        if seed.seed_kind != ddonirang_lang::SeedKind::Semssi || unsupported_pin.is_some()
            || seed.result_type.is_none() || !seed.type_params.is_empty()
            || seed.proof_header.is_some() || !seed.modifiers.is_empty()
        {
            return Err(PublicCallableScopeError {
                message: "공개 연결에는 실제 필수 핀과 결과 씨가 지정된 셈씨가 필요합니다",
                source_span: Some(unsupported_pin.map_or(seed.span, |pin| pin.span)),
            });
        }
        let name = declaration.internal_name();
        if let Some(proof) = self.proven.get(name) {
            return Ok((seed, proof.clone()));
        }
        if self.active.len() >= 32 || !self.active.insert(name) {
            return Err(public_callable_scope_error("공개 본문 의존성의 순환 또는 깊이 한도입니다"));
        }
        let checked = self.body(declaration, seed);
        self.active.remove(name);
        let proof = checked?;
        self.proven.insert(name, proof.clone());
        Ok((seed, proof))
    }

    fn body(&mut self, declaration: &PublicDeclarationFacts, seed: &SeedDef)
        -> Result<String, PublicCallableScopeError>
    {
        let body = seed.body.as_ref().ok_or(PublicCallableScopeError {
            message: "실제 본문이 없습니다",
            source_span: Some(seed.span),
        })?;
        self.audit_block(body, seed, declaration, &mut BTreeMap::new(), true, 0, false, false)
    }

    fn audit_block<'b>(&mut self, body: &'b ddonirang_lang::Body, seed: &SeedDef,
        declaration: &PublicDeclarationFacts, locals: &mut BTreeMap<&'b str, &'b ddonirang_lang::TypeRef>,
        needs_result: bool, depth: usize, in_collection_loop: bool, mut result_initialized: bool,
    ) -> Result<String, PublicCallableScopeError> {
        use ddonirang_lang::{ExprKind, TypeRef};

        let unsupported = || PublicCallableScopeError {
            message: "공개 본문에는 검증 가능한 지역 선언·갱신·조건·결과가 필요합니다",
            source_span: Some(body.span),
        };
        if depth > 32 || (needs_result && body.stmts.is_empty()) {
            return Err(unsupported());
        }
        let mut proof = Vec::new();
        for (index, stmt) in body.stmts.iter().enumerate() {
            let result = needs_result && index + 1 == body.stmts.len();
            match stmt {
                Stmt::Definition {name, type_ref, value, reaction: None, ..} if !result => {
                    if locals.contains_key(name.as_str())
                        || *name == seed.canonical_name || seed.params.iter().any(|pin| pin.pin_name == *name)
                    {
                        return Err(unsupported());
                    }
                    let expression = self.audit(value, seed, declaration, locals, 0)?;
                    locals.insert(name.as_str(), type_ref);
                    proof.push(format!("let({name:?},{type_ref:?},{expression})"));
                }
                Stmt::Mutate {target, value, deferred: false, keep_on_failure: None, ..} => {
                    let ExprKind::Var(name) = &target.kind else { return Err(unsupported()); };
                    let local_initializer = matches!(&value.kind, ExprKind::Call { func, .. }
                        if !locals.contains_key(func.as_str()) && !seed.params.iter().any(|pin| pin.pin_name == *func)
                            && (self.private.iter().any(|row|
                                row.internal_name() == func && row.source_path() == declaration.source_path())
                                || (func == ddonirang_lang::stdlib::builtin_registry::글로
                                    && Self::unshadowed_builtin(func, seed, declaration, locals))))
                        || matches!(&value.kind, ExprKind::MultiAxisSelection(selection) if !selection.writable);
                    let value = self.audit(value, seed, declaration, locals, 0)?;
                    if *name == seed.canonical_name && !in_collection_loop {
                        proof.push(if result { value } else { format!("result-set({value})") });
                        result_initialized = true;
                    } else if (!result || result_initialized) && locals.contains_key(name.as_str()) {
                        proof.push(format!("local-set({name:?},{value})"));
                    } else if local_initializer && !result
                        && !seed.params.iter().any(|pin| pin.pin_name == *name)
                        && !self.declarations.iter().chain(self.private).any(|row| row.internal_name() == name)
                    {
                        // Runtime V25 pure callables own ordinary bindings. Keep
                        // first writes limited to checked value-producing forms.
                        locals.insert(name, &TypeRef::Infer);
                        proof.push(format!("local-init({name:?},{value})"));
                    } else {
                        return Err(unsupported());
                    }
                }
                Stmt::Return {value, ..} if result => {
                    proof.push(self.audit(value, seed, declaration, locals, 0)?);
                }
                Stmt::If {condition, then_body, else_body, ..} => {
                    let condition = self.audit(condition, seed, declaration, locals, 0)?;
                    let yes = self.audit_block(then_body, seed, declaration, &mut locals.clone(), result, depth + 1, in_collection_loop, result_initialized)?;
                    let no = match else_body {
                        Some(other) => self.audit_block(other, seed, declaration, &mut locals.clone(), result, depth + 1, in_collection_loop, result_initialized)?,
                        None if !result || result_initialized => "none".into(),
                        None => return Err(unsupported()),
                    };
                    proof.push(format!("if({condition},{yes},{no})"));
                }
                Stmt::ForEach { item, item_type, iterable, body, .. } if !result => {
                    let element = Self::collection_element(iterable, seed, locals).ok_or_else(unsupported)?;
                    if *item == seed.canonical_name || locals.contains_key(item.as_str())
                        || seed.params.iter().any(|pin| pin.pin_name == *item)
                        || item_type.as_ref().is_some_and(|kind| kind != element)
                    {
                        return Err(unsupported());
                    }
                    let iterable = self.audit(iterable, seed, declaration, locals, 0)?;
                    let mut loop_locals = locals.clone();
                    loop_locals.insert(item, element);
                    let body = self.audit_block(body, seed, declaration, &mut loop_locals, false, depth + 1, true, false)?;
                    proof.push(format!("collection-for({item:?},{element:?},{iterable},{body})"));
                }
                Stmt::While { condition, body, .. } if !result => {
                    let condition = self.audit(condition, seed, declaration, locals, 0)?;
                    let body = self.audit_block(body, seed, declaration, &mut locals.clone(), false, depth + 1, true, false)?;
                    proof.push(format!("while({condition},{body})"));
                }
                Stmt::Break { .. } if in_collection_loop && !result => {
                    proof.push("collection-break".into());
                }
                _ => return Err(unsupported()),
            }
        }
        if proof.len() == 1 {
            Ok(proof.pop().unwrap())
        } else {
            Ok(format!("body({})", proof.join(",")))
        }
    }

    // This bounded audit is evidence about actual AST dependencies,
    // never the claim that every Semssi or static type is PURE.
    fn unshadowed_builtin(
        name: &str,
        seed: &SeedDef,
        declaration: &PublicDeclarationFacts,
        locals: &BTreeMap<&str, &ddonirang_lang::TypeRef>,
    ) -> bool {
        use ddonirang_lang::stdlib::canonicalize_stdlib_alias;
        declaration.unshadowed_builtins.contains(name)
            && !locals.keys().any(|local| canonicalize_stdlib_alias(local) == name)
            && !seed.params.iter().any(|pin| canonicalize_stdlib_alias(&pin.pin_name) == name)
    }

    fn is_exact_integer(
        expr: &ddonirang_lang::Expr,
        seed: &SeedDef,
        locals: &BTreeMap<&str, &ddonirang_lang::TypeRef>,
    ) -> bool {
        use ddonirang_lang::{ExprKind, TypeRef};

        if let ExprKind::Var(name) = &expr.kind {
            let kind = locals.get(name.as_str()).copied().or_else(||
                seed.params.iter().find(|pin| pin.pin_name == *name).map(|pin| &pin.type_ref));
            return matches!(kind, Some(TypeRef::Named(kind)) if matches!(kind.as_str(), "바른수" | "큰바른수"));
        }
        expr.numeric_literal_source.as_ref().is_some_and(|value|
            !value.is_decimal() && value.raw().parse::<i64>().is_ok())
    }

    fn rational_literal(args:&[ddonirang_lang::ArgBinding])->Option<String> {
        let [numerator,denominator]=args else {return None;};
        if args.iter().any(|arg|arg.josa.is_some() || arg.resolved_pin.is_some()
            || arg.binding_reason!=ddonirang_lang::BindingReason::Positional) {
            return None;
        }
        let integer = |expr: &ddonirang_lang::Expr| {
            use ddonirang_lang::{ExprKind, Literal};
            // The parser lowers a unary minus to a subtraction from a
            // synthetic zero. Authored subtraction has an authored lhs.
            let (literal, negative) = match &expr.kind {
                ExprKind::Infix { left, op, right }
                    if op == "-" && left.numeric_literal_source.is_none()
                        && matches!(&left.kind, ExprKind::Literal(Literal::Fixed64(zero))
                            if *zero == ddonirang_core::Fixed64::ZERO) =>
                    (right.as_ref(), true),
                _ => (expr, false),
            };
            let value = match &literal.kind {
                ExprKind::Literal(Literal::Int(value)) => *value,
                ExprKind::Literal(Literal::Fixed64(value)) => {
                    if *value == ddonirang_core::Fixed64::MIN && literal.numeric_literal_source.is_none() {
                        // The parser's signed minimum literal takes this exact path.
                        value.int_part()
                    } else {
                        let token = literal.numeric_literal_source.as_ref()?;
                        if token.is_decimal() || value.frac_part() != 0 {
                            return None;
                        }
                        let integer = token.raw().parse::<i64>().ok()?;
                        if integer != value.int_part() {
                            return None;
                        }
                        integer
                    }
                }
                _ => return None,
            };
            let signed = if negative { value.checked_neg()? } else { value };
            signed.checked_mul(ddonirang_core::Fixed64::ONE_RAW)?;
            Some(signed)
        };
        let n = integer(&numerator.expr)?;
        let d = integer(&denominator.expr)?;
        if d == 0 {
            return None;
        }
        let value = num_rational::BigRational::new(num_bigint::BigInt::from(n), num_bigint::BigInt::from(d));
        Some(format!("rational({},{})",value.numer(),value.denom()))
    }
    fn collection_element<'b>(
        expr: &ddonirang_lang::Expr,
        seed: &'b SeedDef,
        locals: &BTreeMap<&str, &'b ddonirang_lang::TypeRef>,
    ) -> Option<&'b ddonirang_lang::TypeRef> {
        use ddonirang_lang::{ExprKind, TypeRef};
        let ExprKind::Var(name) = &expr.kind else { return None; };
        let kind = locals.get(name.as_str()).copied().or_else(||
            seed.params.iter().find(|pin| pin.pin_name == *name).map(|pin| &pin.type_ref))?;
        let TypeRef::Applied { name, args } = kind else { return None; };
        let [element] = args.as_slice() else { return None; };
        (name == "차림").then_some(element)
    }

    fn is_binary64(
        expr: &ddonirang_lang::Expr,
        seed: &SeedDef,
        locals: &BTreeMap<&str, &ddonirang_lang::TypeRef>,
        depth: usize,
    ) -> bool {
        use ddonirang_lang::{ExprKind, Literal, TypeRef};

        if depth > 32 {
            return false;
        }
        match &expr.kind {
            ExprKind::Var(name) => {
                let kind = locals.get(name.as_str()).copied().or_else(||
                    seed.params.iter().find(|pin| pin.pin_name == *name).map(|pin| &pin.type_ref));
                matches!(kind, Some(TypeRef::Named(kind)) if kind == "8셈수")
            }
            ExprKind::Literal(Literal::Binary64 { .. }) => true,
            ExprKind::Call { func, .. } => func == ddonirang_lang::ast::BINARY64_CONVERSION_FORM,
            ExprKind::Infix { left, op, right } if matches!(op.as_str(), "+" | "-" | "*" | "/") =>
                Self::is_binary64(left, seed, locals, depth + 1)
                    || Self::is_binary64(right, seed, locals, depth + 1),
            _ => false,
        }
    }

    // Keep exact division local to the default rounding operand.
    fn exact_round_operand(
        expr: &ddonirang_lang::Expr,
        seed: &SeedDef,
        locals: &BTreeMap<&str, &ddonirang_lang::TypeRef>,
        depth: usize,
    ) -> Option<String> {
        use ddonirang_lang::{ExprKind, Literal, TypeRef};
        if depth > 32 {
            return None;
        }
        match &expr.kind {
            ExprKind::Var(name) => {
                let pin = seed.params.iter().find(|pin| pin.pin_name == *name);
                let kind = locals.get(name.as_str()).copied().or_else(|| pin.map(|p| &p.type_ref));
                if !matches!(kind, Some(TypeRef::Named(kind)) if matches!(kind.as_str(), "바른수" | "나눔수")) {
                    return None;
                }
                let role = if pin.is_some() { "pin" } else { "local" };
                Some(format!("{role}:{name}"))
            }
            ExprKind::Literal(Literal::Int(_) | Literal::Fixed64(_))
                if Self::is_exact_integer(expr, seed, locals) =>
            {
                let token = expr.numeric_literal_source.as_ref()?;
                Some(format!("literal({})", token.raw()))
            }
            ExprKind::Literal(Literal::ExactDecimal { spelling, .. }) => Some(format!("literal({spelling})")),
            ExprKind::Infix { left, op, right } => {
                let operation = match op.as_str() {
                    "+" => "add",
                    "-" => "sub",
                    "*" => "mul",
                    "/" if right.numeric_literal_source.as_ref()
                        .and_then(|token| token.raw().parse::<i64>().ok())
                        .is_some_and(|value| value != 0) => "div",
                    _ => return None,
                };
                let left = Self::exact_round_operand(left, seed, locals, depth + 1)?;
                let right = Self::exact_round_operand(right, seed, locals, depth + 1)?;
                Some(format!("{operation}({left},{right})"))
            }
            _ => None,
        }
    }

    // Only authored unit basis values prove a closed compound denominator here.
    fn unit_basis_product(expr: &ddonirang_lang::Expr, depth: usize) -> bool {
        use ddonirang_lang::{AtSuffix, ExprKind, Literal};

        if depth > 32 {
            return false;
        }
        match &expr.kind {
            ExprKind::Suffix { value, at: AtSuffix::Unit(_) } => {
                let authored_one = value.numeric_literal_source.as_ref()
                    .is_some_and(|token| token.raw() == "1");
                match &value.kind {
                    ExprKind::Literal(Literal::ExactDecimal { spelling, .. }) => spelling == "1",
                    ExprKind::Literal(Literal::Int(1)) => authored_one,
                    ExprKind::Literal(Literal::Fixed64(number)) => authored_one && *number == ddonirang_core::Fixed64::ONE,
                    _ => false,
                }
            }
            ExprKind::Infix { left, op, right } if op == "*" =>
                Self::unit_basis_product(left, depth + 1) && Self::unit_basis_product(right, depth + 1),
            _ => false,
        }
    }
    fn tuple_path<'b>(expr: &ddonirang_lang::Expr, seed: &'b SeedDef,
        locals: &BTreeMap<&str, &'b ddonirang_lang::TypeRef>, depth: usize)
        -> Option<(&'b ddonirang_lang::TypeRef, String)>
    {
        use ddonirang_lang::{ExprKind, TensorAxisSelector, TypeRef};

        if depth > 32 {
            return None;
        }
        match &expr.kind {
            ExprKind::Var(name) => {
                if let Some(kind) = locals.get(name.as_str()) {
                    return Some((*kind, format!("local:{name}")));
                }
                let pin = seed.params.iter().find(|pin| pin.pin_name == *name)?;
                Some((&pin.type_ref, format!("pin:{name}")))
            }
            ExprKind::MultiAxisSelection(selection) if !selection.writable => {
                let [TensorAxisSelector::Index(index)] = selection.selectors.as_slice() else {
                    return None;
                };
                let token = index.numeric_literal_source.as_ref()?;
                if token.is_decimal() || index.source_negated_operand().is_some() {
                    return None;
                }
                let index = token.raw().parse::<usize>().ok()?;
                let (TypeRef::Tuple(elements), parent) = Self::tuple_path(&selection.target, seed, locals, depth + 1)? else {
                    return None;
                };
                Some((elements.get(index)?, format!("tuple-index({parent},{index})")))
            }
            _ => None,
        }
    }
    fn audit(&mut self, expr: &ddonirang_lang::Expr, seed: &SeedDef, declaration: &PublicDeclarationFacts,
        locals: &BTreeMap<&str, &ddonirang_lang::TypeRef>, depth: usize) -> Result<String, PublicCallableScopeError>
    {
        if depth > 32 {
            return Err(PublicCallableScopeError {
                message: "본문 깊이 한도",
                source_span: Some(expr.span),
            });
        }
        use ddonirang_lang::{AtSuffix, ExprKind, Literal, TypeRef};

        match &expr.kind {
            ExprKind::Var(name) if seed.params.iter().any(|pin| pin.pin_name == *name) => Ok(format!("pin:{name}")),
            ExprKind::Var(name) if locals.contains_key(name.as_str()) => Ok(format!("local:{name}")),
            ExprKind::Eval { thunk, mode: ddonirang_lang::ThunkEvalMode::Bool } => {
                if let ExprKind::Thunk(body) = &thunk.kind {
                    if let [Stmt::Expr { expr: condition, .. }] = body.stmts.as_slice() {
                        return Ok(format!("condition({})", self.audit(condition, seed, declaration, locals, depth + 1)?));
                    }
                }
                Err(PublicCallableScopeError {
                    message: "공개 조건에는 단일 조건식이 필요합니다",
                    source_span: Some(expr.span),
                })
            }
            ExprKind::CollectionConstructor { elements } => {
                let fields = elements.iter()
                    .map(|element| self.audit(element, seed, declaration, locals, depth + 1))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(format!("collection({})", fields.join(",")))
            }
            ExprKind::TupleConstructor { elements } => {
                let fields = elements.iter()
                    .map(|element| self.audit(element, seed, declaration, locals, depth + 1))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(format!("tuple({})", fields.join(",")))
            }
            ExprKind::MultiAxisSelection(selection) if !selection.writable => {
                if let Some((_, body)) = Self::tuple_path(expr, seed, locals, depth) {
                    return Ok(body);
                }
                let unsupported = || PublicCallableScopeError {
                    message: "공개 위치 읽기에는 확인된 묶음 또는 차림의 정수 자리가 필요합니다",
                    source_span: Some(expr.span),
                };
                let [ddonirang_lang::TensorAxisSelector::Index(index)] = selection.selectors.as_slice() else {
                    return Err(unsupported());
                };
                let ExprKind::Var(name) = &selection.target.kind else { return Err(unsupported()); };
                if Self::collection_element(&selection.target, seed, locals).is_none()
                    && !locals.contains_key(name.as_str())
                {
                    return Err(unsupported());
                }
                if !Self::is_exact_integer(index, seed, locals) {
                    return Err(unsupported());
                }
                let target = self.audit(&selection.target, seed, declaration, locals, depth + 1)?;
                let index = self.audit(index, seed, declaration, locals, depth + 1)?;
                Ok(format!("collection-index({target},{index})"))
            }
            ExprKind::FieldAccess { target, field, .. }
                if matches!(&target.kind, ExprKind::Var(name) if locals.contains_key(name.as_str())) =>
                Ok(format!("local-field({},{field:?})", self.audit(target, seed, declaration, locals, depth + 1)?)),
            ExprKind::FormulaEval { formula, inject }
                if Self::unshadowed_builtin(ddonirang_lang::stdlib::builtin_registry::풀기, seed, declaration, locals) =>
            {
                let unsupported = || PublicCallableScopeError {
                    message: "공개 수식에는 모두 결속된 8셈수 주입과 고정 산술이 필요합니다",
                    source_span: Some(expr.span),
                };
                let mut names = BTreeSet::new();
                let mut ordered = Vec::new();
                for (name, value) in inject {
                    if !names.insert(name.clone()) || !Self::is_binary64(value, seed, locals, 0) {
                        return Err(unsupported());
                    }
                    ordered.push((name, self.audit(value, seed, declaration, locals, depth + 1)?));
                }
                if !crate::ddn_runtime::closed_public_binary64_formula(formula, &names) {
                    return Err(unsupported());
                }
                Ok(format!("binary64-formula({:?},{ordered:?})", formula.raw))
            }
            ExprKind::Literal(Literal::Int(_) | Literal::Fixed64(_)) => {
                expr.numeric_literal_source.as_ref().map(|literal| format!("literal({})", literal.raw()))
                    .ok_or(PublicCallableScopeError {
                        message: "공개 상수에는 확인된 수 리터럴 원문이 필요합니다",
                        source_span: Some(expr.span),
                    })
            }
            ExprKind::Literal(Literal::ExactDecimal { spelling, .. }) => {
                Ok(format!("literal({spelling})"))
            }
            ExprKind::Literal(Literal::String(text)) => Ok(format!("text({text:?})")),
            ExprKind::Literal(Literal::Bool(value)) => Ok(format!("bool({value})")),
            ExprKind::Var(name) if matches!(name.as_str(), "참" | "거짓")
                && declaration.unshadowed_builtins.contains(name.as_str()) =>
                Ok(format!("bool({})", name == "참")),
            ExprKind::SumBranchValue { applied_owner: Some(owner), branch, payload, .. }
                if matches!(owner, TypeRef::Applied { name, args } if name == "맺음" && args.len() == 2)
                    && seed.result_type.as_ref() == Some(owner) =>
            {
                let pin = match branch.as_str() {
                    "잘됨" => "값",
                    "안됨" => "까닭",
                    _ => return Err(public_callable_scope_error("공개 맺음 갈래가 고정되지 않았습니다")),
                };
                let [field] = payload.as_slice() else {
                    return Err(public_callable_scope_error("공개 맺음에는 값 또는 까닭 하나가 필요합니다"));
                };
                if field.pin != pin {
                    return Err(public_callable_scope_error("공개 맺음 갈래의 핀이 일치하지 않습니다"));
                }
                Ok(format!("sum({owner:?},{branch:?},{pin:?},{})",
                    self.audit(&field.value, seed, declaration, locals, depth + 1)?))
            }
            ExprKind::Literal(Literal::Binary64 { spelling, .. }) => Ok(format!("binary64({spelling:?})")),
            ExprKind::Suffix { value, at: AtSuffix::Unit(unit) }
                if seed.params.is_empty() && seed.result_type == Some(TypeRef::Named("값".into())) =>
            {
                Ok(format!("unit({},{unit:?})", self.audit(value, seed, declaration, locals, depth + 1)?))
            }
            ExprKind::Pack { fields }
                if matches!(&seed.result_type, Some(TypeRef::Named(name)) if name == "묶음") =>
            {
                let mut checked = Vec::new();
                for (name, value) in fields {
                    checked.push(format!("{name:?}:{}", self.audit(value, seed, declaration, locals, depth + 1)?));
                }
                Ok(format!("pack({})", checked.join(",")))
            }
            ddonirang_lang::ExprKind::Infix { left, op, right }
                if op == "/" && (Self::is_binary64(left, seed, locals, 0) || Self::is_binary64(right, seed, locals, 0)
                    || matches!(seed.result_type.as_ref(), Some(TypeRef::Named(name)) if matches!(name.as_str(), "수" | "8셈수"))
                    || (seed.params.is_empty()
                        && right.numeric_literal_source.as_ref().and_then(|literal| literal.raw().parse::<i64>().ok())
                            .is_some_and(|denominator| denominator != 0))
                    || (seed.params.is_empty() && seed.result_type == Some(TypeRef::Named("값".into()))
                        && Self::unit_basis_product(right, depth + 1))) =>
            {
                Ok(format!("div({},{})",
                    self.audit(left, seed, declaration, locals, depth + 1)?,
                    self.audit(right, seed, declaration, locals, depth + 1)?))
            }
            ExprKind::Infix {left, op, right} if matches!(op.as_str(), "+" | "-" | "*" | "%" | "<" | ">" | "<=" | ">=" | "==" | "!=" | "그리고" | "또는") => {
                let operation = match op.as_str() {
                    "+" => "add",
                    "-" => "sub",
                    "<" => "less",
                    ">" => "greater",
                    "==" => "equal",
                    "!=" => "not-equal",
                    "%" => "remainder",
                    "<=" => "less-equal",
                    ">=" => "greater-equal",
                    "그리고" => "and",
                    "또는" => "or",
                    _ => "mul",
                };
                Ok(format!("{}({},{})",operation,
                    self.audit(left, seed, declaration, locals, depth + 1)?,
                    self.audit(right, seed, declaration, locals, depth + 1)?))
            },
            ddonirang_lang::ExprKind::Call{func,args}
                if func=="나눔수" && declaration.rational_constructor_unshadowed && !locals.contains_key(func.as_str())
                    && !seed.params.iter().any(|pin|
                        ddonirang_lang::stdlib::canonicalize_stdlib_alias(&pin.pin_name)=="나눔수"
                            || pin.pin_name=="有理数") =>
                {
                    if let Some(literal) = Self::rational_literal(args) {
                        return Ok(literal);
                    }
                    let mut order = Vec::new();
                    let mut slots = BTreeSet::new();
                    for arg in args {
                        let pin = arg.resolved_pin.as_deref().filter(|pin| matches!(*pin, "분자" | "분모"));
                        let Some(pin) = pin.filter(|_| arg.josa.is_none()
                            && arg.binding_reason == ddonirang_lang::BindingReason::UserFixed
                            && Self::is_exact_integer(&arg.expr, seed, locals)) else {
                            return Err(public_callable_scope_error("정확한 나눔수에는 정수 분자·분모의 명시 핀이 필요합니다"));
                        };
                        if !slots.insert(pin) {
                            return Err(public_callable_scope_error("정확한 나눔수 핀이 중복됐습니다"));
                        }
                        order.push((pin, self.audit(&arg.expr, seed, declaration, locals, depth + 1)?));
                    }
                    if slots.len() != 2 {
                        return Err(public_callable_scope_error("정확한 나눔수에는 분자와 분모가 필요합니다"));
                    }
                    Ok(format!("rational-call({order:?})"))
                },
            ExprKind::Call { func, args }
                if matches!(func.as_str(), ddonirang_lang::stdlib::builtin_registry::바른수
                    | ddonirang_lang::stdlib::builtin_registry::길이
                    | ddonirang_lang::stdlib::builtin_registry::글로
                    | ddonirang_lang::stdlib::builtin_registry::아님)
                    && Self::unshadowed_builtin(func, seed, declaration, locals) =>
            {
                let [arg] = args.as_slice() else {
                    return Err(public_callable_scope_error("공개 순수 연산에는 인자 하나가 필요합니다"));
                };
                let expected_pin = match func.as_str() {
                    ddonirang_lang::stdlib::builtin_registry::길이 => Some("대상"),
                    ddonirang_lang::stdlib::builtin_registry::글로 => Some("값"),
                    _ => None,
                };
                if arg.josa.is_some() || (arg.resolved_pin.is_some() && arg.resolved_pin.as_deref() != expected_pin) {
                    return Err(public_callable_scope_error("공개 순수 연산의 핀을 결속할 수 없습니다"));
                }
                Ok(format!("pure-builtin({func:?},{})", self.audit(&arg.expr, seed, declaration, locals, depth + 1)?))
            }
            ExprKind::Call { func, args } if func == ddonirang_lang::stdlib::builtin_registry::변환
                && Self::unshadowed_builtin(func, seed, declaration, locals) =>
            {
                let unsupported = || PublicCallableScopeError {
                    message: "공개 변환에는 차림과 고정된 단일 8셈수 함수 핀이 필요합니다",
                    source_span: Some(expr.span),
                };
                let [items, callable] = args.as_slice() else { return Err(unsupported()); };
                let ExprKind::Var(name) = &callable.expr.kind else { return Err(unsupported()); };
                let callback_kind = seed.params.iter().find(|pin| pin.pin_name == *name).map(|pin| &pin.type_ref);
                let Some(TypeRef::Function { params, result }) = callback_kind else { return Err(unsupported()); };
                let binary64 = |kind: &TypeRef| matches!(kind, TypeRef::Named(kind) if kind == "8셈수");
                if !matches!(params.as_slice(), [kind] if binary64(kind)) || !binary64(result)
                    || args.iter().any(|arg| arg.josa.is_some() || arg.resolved_pin.is_some()
                        || arg.binding_reason != ddonirang_lang::BindingReason::Positional)
                    || !matches!(&items.expr.kind, ExprKind::CollectionConstructor { elements }
                        if elements.iter().all(|element| Self::is_binary64(element, seed, locals, 0)))
                {
                    return Err(unsupported());
                }
                Ok(format!("binary64-map({},{})",
                    self.audit(&items.expr, seed, declaration, locals, depth + 1)?,
                    self.audit(&callable.expr, seed, declaration, locals, depth + 1)?))
            }
            ExprKind::Call { func, args }
                if matches!(func.as_str(), ddonirang_lang::stdlib::builtin_registry::반올림
                    | ddonirang_lang::stdlib::builtin_registry::바닥)
                    && Self::unshadowed_builtin(func, seed, declaration, locals) =>
            {
                let [arg] = args.as_slice() else {
                    return Err(public_callable_scope_error("공개 반올림과 바닥에는 수 하나가 필요합니다"));
                };
                if arg.josa.is_some() || arg.resolved_pin.is_some()
                    || arg.binding_reason != ddonirang_lang::BindingReason::Positional
                {
                    return Err(public_callable_scope_error("공개 반올림과 바닥은 기본 호출만 받습니다"));
                }
                let operand = Self::exact_round_operand(&arg.expr, seed, locals, depth + 1)
                    .ok_or(PublicCallableScopeError {
                        message: "공개 반올림과 바닥에는 단위 없는 정확한 수가 필요합니다",
                        source_span: Some(arg.expr.span),
                    })?;
                Ok(format!("numeric({func:?},{operand})"))
            }
            ExprKind::Call { func, args } if func == ddonirang_lang::ast::BINARY64_CONVERSION_FORM
                || (matches!(func.as_str(), ddonirang_lang::stdlib::builtin_registry::SQRT
                    | ddonirang_lang::stdlib::builtin_registry::SIN | ddonirang_lang::stdlib::builtin_registry::COS)
                    && Self::unshadowed_builtin(func, seed, declaration, locals)) =>
            {
                let [arg] = args.as_slice() else {
                    return Err(public_callable_scope_error("공개 수 연산에는 인자 하나가 필요합니다"));
                };
                if arg.josa.is_some() || arg.resolved_pin.is_some()
                    || arg.binding_reason != ddonirang_lang::BindingReason::Positional
                {
                    return Err(public_callable_scope_error("공개 수 연산에는 고정 입구의 인자가 필요합니다"));
                }
                use ddonirang_lang::stdlib::builtin_registry::{COS, SIN};
                if matches!(func.as_str(), SIN | COS) && !Self::is_binary64(&arg.expr, seed, locals, 0) {
                    return Err(PublicCallableScopeError {
                        message: "공개 삼각함수에는 8셈수 피연산자가 필요합니다",
                        source_span: Some(arg.expr.span),
                    });
                }
                Ok(format!("numeric({func:?},{})", self.audit(&arg.expr, seed, declaration, locals, depth + 1)?))
            }
            ExprKind::Call { func, args } if !locals.contains_key(func.as_str())
                && !seed.params.iter().any(|pin| pin.pin_name == *func) =>
            {
                let unsupported = || PublicCallableScopeError {
                    message: "같은 원문의 검증된 함수 정의와 명시 핀에만 연결할 수 있습니다",
                    source_span: Some(expr.span),
                };
                let canonical = ddonirang_lang::stdlib::canonicalize_stdlib_alias(func);
                if canonical != func || !crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule| rule.is_none()) {
                    return Err(unsupported());
                }
                let dependency = self.declarations.iter().chain(self.private).find(|item| item.internal_name() == func
                    && item.source_path() == declaration.source_path()).ok_or_else(unsupported)?;
                let DeclarationNode::Callable(target) = dependency.node() else { return Err(unsupported()); };
                let mut pins = BTreeSet::new();
                let mut order = Vec::new();
                for arg in args {
                    let name = arg.resolved_pin.as_deref().filter(|_| arg.josa.is_none())
                        .ok_or_else(unsupported)?;
                    if !target.params.iter().any(|pin| pin.pin_name == name) || !pins.insert(name) {
                        return Err(unsupported());
                    }
                    order.push((name, self.audit(&arg.expr, seed, declaration, locals, depth + 1)?));
                }
                if pins.len() != target.params.len() {
                    return Err(unsupported());
                }
                let (_, body) = self.declaration(dependency).map_err(|_| unsupported())?;
                let dependency_hash = <sha2::Sha256 as sha2::Digest>::digest(body.as_bytes());
                let ownership = if dependency.external_name().is_empty() { "private-call" } else { "public-call" };
                Ok(format!("{ownership}({func:?},{},{order:?})", hex::encode(dependency_hash)))
            }
            _ => Err(PublicCallableScopeError {
                message: "미공급 호출·연산·세계 의존을 공개하지 않습니다",
                source_span: Some(expr.span),
            }),
        }
    }
}
