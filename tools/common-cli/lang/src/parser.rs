// lang/src/parser.rs
use crate::ast::*;
use crate::delivery::MessageTransfer;
use crate::lexer::lesson_words::{JA, KO};
use crate::lexer::{Lexer, Token, TokenKind};
use crate::normalizer::{NormalizationLevel, Normalizer};
use crate::stdlib::minimal_stdlib_sigs;
use crate::term_map;
use ddonirang_core::{is_known_unit, unit_spec_from_symbol, Fixed64, UnitDim};
use std::collections::{HashMap, HashSet};
use std::fmt;

pub const MISSING_STMT_PERIOD_MESSAGE: &str = "마침표(.)가 빠진 것 같습니다";

/// Words that readers write for the show statement. Only a source that already
/// failed is compared with them, so an authored name with the same spelling works.
pub fn show_statement_hint(word: &str) -> Option<&'static str> {
    match word {
        "보여줘" | "보여준다" | "출력" | "출력하기" => Some("값을 보이려면 `보여주기`를 쓰세요"),
        "出力" | "表示する" => Some("값을 보이려면 `表示`를 쓰세요"),
        _ => None,
    }
}
const NAME_FIRST_CALL_ERROR: &str = "Gate0: 이름(인자) 호출은 금지입니다. (인자) 이름 형태를 사용하세요";

struct ResultPlaceOwner {
    canonical_name: String,
    scope_depth: usize,
    generated_call_forms: Vec<String>,
}

/// Names of one module that its other sources declare. Syntax only: the linked
/// program must still contain the declarations themselves.
#[derive(Debug, Clone, Default)]
pub struct ModuleHeaders {
    pub schemas: HashSet<String>,
    pub sums: HashMap<String, Vec<SumBranchDecl>>,
    pub setup_names: HashSet<String>,
}

enum DiscardedName {
    Unused,
    BareMovement(String),
    MissingName(String),
    MissingArguments(String),
    Unknown(String),
}

pub struct Parser {
    piecewise_definitions: HashMap<NodeId, PiecewiseDefinition>,
    tokens: Vec<Token>,
    source_epoch: SourceEpoch,
    j1_executable_type_roles: bool,
    j1_embedded_korean_ranges: Vec<std::ops::Range<usize>>,
    j1_probe_scope_start: Option<usize>,
    j1_declared_type_words: HashSet<String>,
    discovering_module_declarations: bool,
    mathematical_condition: bool,
    type_reference_sites: Option<Vec<(String,Span,bool)>>,
    source: String,
    help_blocks: Vec<crate::help_block::HelpBlock>,
    definition_help: HashMap<NodeId, crate::help_block::HelpBlock>,
    pos: usize,
    nid: u64,
    root_hide: bool,
    beat_depth: usize,
    body_depth: usize,
    in_loop_body: bool,
    probing_loop_head: bool,
    power_depth: u8,
    chaebi_forbidden_depth: usize,
    declared_scopes: Vec<DeclaredNames>,
    /// Names the program binds outside named definitions, wherever they appear.
    program_names: HashSet<String>,
    setup_names: HashSet<String>,
    hook_depth: usize,
    declared_type_scopes: Vec<HashMap<String, TypeRef>>,
    attached_names: HashMap<usize, attached_names::AttachedNames>,
    attached_types: attached_names::AttachedTypes,
    seed_kind_stack: Vec<SeedKind>,
    result_place_owner: Option<ResultPlaceOwner>,
    result_place_writes: HashSet<NodeId>,
    named_terminal_allowed: bool,
    /// How many `{ … }` value blocks enclose the current statement.
    value_block_depth: usize,
    pub(crate) help_example_start: Option<usize>,
    natural_foreach_ids: HashSet<NodeId>,
    current_item_stack: Vec<(String, TypeRef, Span)>,
    registered_forms: HashMap<String, String>,
    registered_form_candidates: HashMap<String, Vec<NodeId>>,
    registered_call_candidates: HashMap<NodeId, Vec<NodeId>>,
    authored_call_candidates: HashMap<NodeId, Vec<NodeId>>,
    cleanup_sum_calls: Vec<(NodeId, Span)>,
    j1_basic_overload_targets: HashMap<NodeId, &'static str>,
    authored_call_name_spans: HashMap<NodeId,Span>,
    authored_definition_name_spans: HashMap<NodeId, Span>,
    authored_argument_order: HashMap<NodeId,Vec<NodeId>>,
    authored_pin_label_spans: HashMap<NodeId,Span>,
    authored_particle_spans: HashMap<NodeId,Span>,
    shadowed_recovery_causes: Vec<Span>,
    authored_advice: Vec<(Span, &'static str, String)>,
    short_promises: std::collections::HashMap<NodeId, ShortPromise>,
    simultaneous: std::collections::HashSet<NodeId>,
    promise_old: std::collections::HashMap<NodeId, Vec<Expr>>,
    promise_answers: std::collections::HashSet<NodeId>,
    after_condition: Option<(Vec<Expr>, bool)>,
    implicit_j1_numeric_particles: HashSet<NodeId>,
    static_structure_calls: HashMap<NodeId, StaticStructureBinding>,
    static_algebra_calls: HashMap<NodeId, StaticAlgebraBinding>,
    registered_call_spans: HashMap<NodeId, Span>,
    registered_definitions: HashMap<NodeId, SeedDef>,
    rd714_niladic_calls: HashMap<NodeId, String>,
    // Discarded name statements awaiting the existing niladic call resolution.
    discarded_call_candidates: HashMap<NodeId, (Span, DiscardedName)>,
    /// LANG v25.156.0 §3.4 in bodies that name resolution leaves to their owner
    /// (hooks, `…에 대해`): generated niladic forms that name nothing else, by spelling.
    owner_scope_niladic_forms: HashMap<String, String>,
    owner_scope_depth: usize,
    explicitly_registered_owners: HashSet<String>,
    product_definitions: HashMap<String, (NodeId, Vec<ParamPin>)>,
    schema_categories: HashMap<String, SchemaCategory>,
    schema_header_names: HashSet<String>,
    product_sequence_names: HashSet<String>,
    schema_construction_nodes: HashSet<NodeId>,
    /// Calls written `(받는자리=값)인 셈씨`.
    labelled_in_calls: HashSet<NodeId>,
    /// Callables that act, by every name a call can use.
    acting_callables: HashSet<String>,
    sum_definitions: HashMap<String, Vec<SumBranchDecl>>,
    /// 고름씨 that this source or its module declares anywhere at the top level.
    declared_sums: HashMap<String, Vec<SumBranchDecl>>,
    lifecycle_named_units: HashMap<String, Span>,
    bytes_calls: HashMap<NodeId, crate::bytes::BytesConversion>,
    vc17_named_calls: HashMap<NodeId, crate::stdlib::vc17::Definition>,
    atom_value_occurrences: HashMap<NodeId, AtomValueOccurrence>,
    retirement_commands: HashMap<NodeId,RetirementCommandBinding>,
    subject_reference_calls: HashMap<NodeId,SubjectReferenceCallBinding>,
    manipulation_phase_calls: HashMap<NodeId,ManipulationPhaseCallBinding>,
    mode: ParseMode,
    public_callable_context: Option<std::sync::Arc<RegisteredPublicCallableContext>>,
    public_callable_module: bool,
    first_callable_ddl: bool,
    first_callable_context: Option<std::sync::Arc<RegisteredFirstCallableContext>>,
}

/// Immutable compilation context; neither a source-profile version nor a
/// persisted semantic identity. The original public source and exact DDL stay
/// owned here, so callers cannot attach a binding from a different analysis.
#[derive(Debug, Clone)]
pub struct RegisteredFirstCallableContext {
    pub(crate) original: crate::frontdoor::ModuleDirectiveFrontdoorResult,
    pub(crate) projection: SeedDef,
    pub(crate) ddl_source: String,
    pub(crate) ddl_path: String,
    pub(crate) activation:Option<FirstCallableModuleActivation>,
    pub(crate) prefix_profile:Option<crate::ddl::CheckedFirstCallableProfile>,
}
#[derive(Debug,Clone)]
pub(crate) struct FirstCallableModuleActivation {
    pub profile:crate::ddl::CheckedFirstCallableProfile,
    pub binding:crate::module_directive::ModuleDirectiveEntry,
}

impl RegisteredFirstCallableContext {
    /// Checked lexical supply for module-request inspection only. This does
    /// not satisfy activation; parsing a consumer still requires `옮김`.
    pub fn with_prefix_profile(mut self,profile:crate::ddl::CheckedFirstCallableProfile)->Self{self.prefix_profile=Some(profile);self}

    pub fn from_public_and_ddl(
        original: crate::frontdoor::ModuleDirectiveFrontdoorResult,
        ddl_source: &str, ddl_path: &str,
        language_profile_identity: &str, registration_revision: u32,
    ) -> Result<Self, ParseError> {
        let fail = |span, message: &str| ParseError { span, message: message.into() };
        if !(ddl_path.ends_with(".ddl") || ddl_path.ends_with(".옮김")) {
            return Err(fail(Span::new(0, 0), "E_DDL_EXTENSION_UNSUPPORTED: .ddl 또는 .옮김이 필요합니다"));
        }
        let binding = crate::ddl::bind_first_callable_ja_declaration(
            &original, language_profile_identity, registration_revision,
        ).map_err(|e| ParseError { span: e.span, message: format!("{}: {}", e.code, e.message) })?;
        let tokens = Lexer::with_first_callable_registration(ddl_source, &binding)
            .and_then(|mut lexer| lexer.tokenize())
            .map_err(|e| fail(Span::new(e.pos, e.pos + ddl_source[e.pos..].chars().next().map_or(0, char::len_utf8)), &e.message))?;
        let mut parser = Parser::new_v25_with_mode(tokens, ParseMode::Strict);
        parser.source = ddl_source.into();
        parser.first_callable_ddl = true;
        let projection = parser.parse_seed_def()?;
        if !parser.is_at_end() {
            return Err(parser.error("E_DDL_FIRST_EXTRA_DECLARATION: 첫 범위의 공개 함수 하나만 필요합니다"));
        }
        let registry = crate::ddl::FIRST_CALLABLE_JA_REGISTRATION;
        if projection.canonical_name != registry.callable_name || !projection.alternate_forms.is_empty()
            || projection.seed_kind != SeedKind::Semssi || projection.body.is_some()
            || projection.result_type != Some(TypeRef::Named(registry.rational_type_name.into()))
            || projection.params.len() != 2
        {
            return Err(fail(projection.span, "E_DDL_FIRST_PROJECTION_MISMATCH: 실제 원본의 전체 공개 선언과 일치해야 합니다"));
        }
        for (index, pin) in projection.params.iter().enumerate() {
            if pin.pin_name != registry.pin_names[index] || pin.optional || pin.default_value.is_some()
                || pin.type_ref != TypeRef::Named(registry.rational_type_name.into())
                || pin.josa_list.as_slice() != [registry.pin_particles[index]]
            {
                return Err(fail(pin.span, "E_DDL_FIRST_PIN_PROJECTION_MISMATCH: 필수 핀·타입·역할을 모두 투영해야 합니다"));
            }
        }
        Ok(Self { original, projection, ddl_source: ddl_source.into(), ddl_path: ddl_path.into(),activation:None,prefix_profile:None })
    }

    /// Compilation-only handoff. Tool's original module/G1 owner remains
    /// responsible for exported-DDL and durable admission; no serde success.
    pub fn with_module_activation(mut self,profile:crate::ddl::CheckedFirstCallableProfile,
        binding:crate::module_directive::ModuleDirectiveEntry)->Result<Self,ParseError>{
        if binding.local_name.is_empty()||binding.target.is_empty(){return Err(ParseError{span:Span::new(0,0),message:"E_DDL_ACTIVATION_BINDING_REQUIRED".into()});}
        self.activation=Some(FirstCallableModuleActivation{profile,binding});Ok(self)
    }
    pub fn original_public(&self) -> &crate::frontdoor::ModuleDirectiveFrontdoorResult { &self.original }
    pub fn ddl_source(&self) -> &str { &self.ddl_source }
    pub fn ddl_path(&self) -> &str { &self.ddl_path }
    pub fn projection(&self) -> &SeedDef { &self.projection }
}
/// Compilation-only whole-public correspondence. Durable identities and
/// actual export admission remain with the tool's checked source owner.
#[derive(Debug,Clone)]
pub struct PublicCallableBinding {
    pub definition:String,pub pin_identities:Vec<String>,pub original:SeedDef,
    pub source_path:String,pub source_text:String,
}
#[derive(Debug,Clone)]
pub struct RegisteredPublicCallableContext {
    pub(crate) profile:crate::ddl::RegisteredSuccessorProfile,
    pub(crate) bindings:Vec<PublicCallableBinding>,
    pub(crate) private_callables:Vec<SeedDef>,
    pub(crate) projections:Vec<SeedDef>,pub(crate) ddl_source:String,pub(crate) ddl_path:String,
    pub(crate) activation:Option<crate::module_directive::ModuleDirectiveEntry>,
    pub(crate) next_node:u64,
    pub(crate) consumer_j1:Option<crate::ddl::CheckedJ1Profile>,
    selected_bundle: Option<crate::module_directive::DdlBundleSelection>,
}
impl RegisteredPublicCallableContext {
    pub fn from_public_and_ddl(profile:crate::ddl::RegisteredSuccessorProfile,
        bindings:Vec<PublicCallableBinding>,ddl_source:&str,ddl_path:&str,next_node:u64,
    )->Result<Self,ParseError>{
        let fail=|message:&str|ParseError{span:Span::new(0,ddl_source.len()),message:message.into()};
        if profile.is_logic_builtin(){return Err(fail("E_DDL_PUBLIC_PROFILE_KIND"));}
        if !(ddl_path.ends_with(".ddl")||ddl_path.ends_with(".옮김"))||ddl_source.len()>16384||bindings.is_empty()
            ||bindings.len()!=profile.surfaces().len(){return Err(fail("E_DDL_PUBLIC_COVERAGE"));}
        let tokens=Lexer::with_public_callable_projection(ddl_source,&profile,true)
            .and_then(|mut lexer|lexer.tokenize()).map_err(|e|ParseError{span:Span::new(e.pos,e.pos+ddl_source.get(e.pos..).and_then(|s|s.chars().next()).map_or(0,char::len_utf8)),message:e.message})?;
        let mut parser=Parser::new_v25_with_mode(tokens,ParseMode::Strict);parser.source=ddl_source.into();parser.first_callable_ddl=true;
        let mut projections=Vec::new();
        while !parser.is_at_end(){projections.push(parser.parse_seed_def()?);if projections.len()>128{return Err(fail("E_DDL_PUBLIC_LIMIT"));}}
        if projections.len()!=bindings.len(){return Err(fail("E_DDL_PUBLIC_COVERAGE"));}
        let mut ids=HashSet::new();let mut originals=HashSet::new();
        for row in profile.surfaces(){
            let matched=bindings.iter().filter(|binding|binding.definition==row.identity).collect::<Vec<_>>();
            if matched.len()!=1||!ids.insert(row.identity.clone()){return Err(fail("E_DDL_PUBLIC_DEFINITION_OWNER"));}
            let binding=matched[0];let original=&binding.original;
            if !originals.insert(original.canonical_name.clone())||original.seed_kind!=SeedKind::Semssi||original.body.is_none()||!original.type_params.is_empty()||original.proof_header.is_some()||!original.modifiers.is_empty()
                ||original.params.len()!=row.pins.len()||binding.pin_identities.len()!=row.pins.len()
                || original.result_type.is_none() {return Err(fail("E_DDL_PUBLIC_ORIGINAL_REQUIRED"));}
            let found=projections.iter().filter(|projection|projection.canonical_name==row.surface).collect::<Vec<_>>();
            if found.len()!=1{return Err(fail("E_DDL_PUBLIC_COVERAGE"));}let projection=found[0];
            if projection.seed_kind!=SeedKind::Semssi||projection.body.is_some()||!projection.alternate_forms.is_empty()||!projection.type_params.is_empty()||projection.proof_header.is_some()||!projection.modifiers.is_empty()
                || projection.params.len()!=row.pins.len() {return Err(ParseError { span: projection.span, message: "E_DDL_PUBLIC_PROJECTION".into() });}
            if !projection.result_type.as_ref().zip(original.result_type.as_ref())
                .is_some_and(|(projected, source)| crate::ddl::public_ddl_type_matches(projected, source))
            {
                return Err(ParseError { span: projection.span, message: "E_DDL_PUBLIC_RESULT_TYPE".into() });
            }
            for (index,pin) in row.pins.iter().enumerate(){
                let original_pin=&original.params[index];let projected=&projection.params[index];
                if binding.pin_identities[index]!=pin.identity||original_pin.optional||original_pin.default_value.is_some()
                    || projected.pin_name != pin.surface
                    || !crate::ddl::public_ddl_type_matches(&projected.type_ref, &original_pin.type_ref)
                    || projected.optional || projected.default_value.is_some()
                    ||projected.josa_list.as_slice()!=[pin.particle.as_str()]{return Err(ParseError{span:projected.span,message:"E_DDL_PUBLIC_PIN_OWNER".into()});}
            }
        }
        Ok(Self{profile,bindings,private_callables:Vec::new(),projections,ddl_source:ddl_source.into(),ddl_path:ddl_path.into(),activation:None,consumer_j1:None,selected_bundle:None,next_node})
    }
    /// The original-source owner supplies only the checked private dependency closure.
    pub fn with_checked_private_callables(mut self, callables: Vec<SeedDef>) -> Result<Self, ParseError> {
        let mut names: HashSet<_> = self.bindings.iter().map(|binding| binding.original.canonical_name.as_str()).collect();
        let mut ids: HashSet<_> = self.bindings.iter().map(|binding| binding.original.id).collect();
        for seed in &callables {
            if !names.insert(&seed.canonical_name) || !ids.insert(seed.id)
                || seed.seed_kind != SeedKind::Semssi || seed.body.is_none()
                || !seed.alternate_forms.is_empty()
            {
                return Err(ParseError { span: seed.span, message: "E_DDL_PRIVATE_CALLABLE_OWNER".into() });
            }
        }
        self.private_callables=callables;
        Ok(self)
    }
    pub fn profile(&self)->&crate::ddl::RegisteredSuccessorProfile{&self.profile}
    pub fn ddl_source(&self)->&str{&self.ddl_source}
    pub fn ddl_path(&self)->&str{&self.ddl_path}
    pub fn bindings(&self)->&[PublicCallableBinding]{&self.bindings}
    /// The checked provider contributes both the public entries and their private dependency closure.
    pub fn is_original_callable(&self, id: NodeId) -> bool {
        self.bindings.iter().any(|binding| binding.original.id == id)
            || self.private_callables.iter().any(|seed| seed.id == id)
    }
    /// Selected by the verified consumer artifact, never by a header alone.
    pub fn with_consumer_j1(mut self,profile:Option<crate::ddl::CheckedJ1Profile>)->Self {
        self.consumer_j1=profile;self
    }
    pub fn consumer_j1(&self)->Option<crate::ddl::CheckedJ1Profile>{self.consumer_j1}
    pub fn with_selected_bundle(mut self, bundle: Option<crate::module_directive::DdlBundleSelection>) -> Self {
        self.selected_bundle = bundle;
        self
    }
    pub fn with_module_activation(mut self,binding:crate::module_directive::ModuleDirectiveEntry)->Result<Self,ParseError>{
        if binding.local_name.is_empty()||binding.target.is_empty(){return Err(ParseError{span:Span::new(0,0),message:"E_DDL_ACTIVATION_BINDING_REQUIRED".into()});}
        self.activation=Some(binding);Ok(self)
    }
}

#[derive(Clone,Default)]
struct DeclaredNames {
    // Keep root-hide authorization distinct from ordinary value bindings.
    explicit: HashSet<String>,
    ordinary: HashSet<String>,
    binding_types: HashMap<String, attached_names::TypeEvidence>,
}
struct ArgSuffix {
    particle_span: Option<Span>,
    implicit_j1_numeric: bool,
    josa: Option<String>,
    binding_reason: BindingReason,
    fixed_pin: Option<String>,
}
enum ParsedTypeOperand {
    Single(TypeRef),
    FunctionParams(Vec<TypeRef>),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseMode {
    SuccessorDefault,
    HistoricalMigrationEvidence,
}
impl ParseMode {
    #[allow(non_upper_case_globals)]
    pub const Strict: Self = Self::SuccessorDefault;
}
#[derive(Debug, Clone, Copy)]
enum DimState {
    Known(UnitDim),
    Unknown,
}
impl Parser {
    /// Compiler-local syntax provenance for a known AST type prefix. This
    /// invokes the same grammar without adding a type resolver or public wire.
    /// A separate parser owns these sites, so speculative program lookahead
    /// cannot leave ghost type occurrences in a completed module.
    pub fn parse_type_reference_prefix(source:&str,tokens:Vec<Token>)
        ->Result<(TypeRef,Vec<(String,Span,bool)>),ParseError> {
        let mut parser=Self::new_v25_with_mode(tokens,ParseMode::Strict);
        parser.source=source.into();parser.type_reference_sites=Some(Vec::new());
        let ty=parser.parse_type_ref()?;
        Ok((ty,parser.type_reference_sites.take().unwrap_or_default()))
    }
    pub fn new(tokens: Vec<Token>) -> Self {
        Self::new_with_mode(tokens, ParseMode::SuccessorDefault)
    }
    pub fn new_with_mode(tokens: Vec<Token>, mode: ParseMode) -> Self {
        Self::new_with_epoch(tokens, SourceEpoch::PreV25, mode)
    }
    pub fn new_v25_with_mode(tokens: Vec<Token>, mode: ParseMode) -> Self {
        Self::new_with_epoch(tokens, SourceEpoch::V25, mode)
    }
    fn new_with_epoch(mut tokens: Vec<Token>, source_epoch: SourceEpoch, mode: ParseMode) -> Self {
        // V25 has no `샘` production: it is an ordinary name. Only the authored
        // spelling is released. An alias keeps its token, so two different
        // spellings never become one name.
        if source_epoch == SourceEpoch::V25 {
            for token in &mut tokens {
                if token.kind == TokenKind::KwSam && token.raw == "샘" {
                    token.kind = TokenKind::Ident("샘".to_string());
                }
            }
        }
        Self {
            tokens,
            source_epoch,
            j1_executable_type_roles: false,
            j1_embedded_korean_ranges: Vec::new(),
            j1_probe_scope_start: None,
            j1_declared_type_words: HashSet::new(),
            discovering_module_declarations: false,
            mathematical_condition: false,
            type_reference_sites:None,
            piecewise_definitions: HashMap::new(),
            source: String::new(),
            pos: 0,
            nid: 1,
            root_hide: false,
            beat_depth: 0,
            body_depth: 0,
            in_loop_body: false,
            probing_loop_head: false,
            power_depth: 0,
            chaebi_forbidden_depth: 0,
            declared_scopes: vec![DeclaredNames::default()],
            program_names: HashSet::new(),
            setup_names: HashSet::new(),
            hook_depth: 0,
            declared_type_scopes: vec![HashMap::new()],
            attached_names: HashMap::new(),
            attached_types: attached_names::AttachedTypes::default(),
            seed_kind_stack: Vec::new(),
            result_place_owner: None,
            result_place_writes: HashSet::new(),
            named_terminal_allowed: false,
            value_block_depth: 0,
            help_example_start: None,
            natural_foreach_ids: HashSet::new(),
            current_item_stack: Vec::new(),
            registered_forms: HashMap::new(),
            registered_form_candidates: HashMap::new(),
            cleanup_sum_calls: Vec::new(),
            registered_call_candidates: HashMap::new(),
            authored_call_candidates: HashMap::new(),
            j1_basic_overload_targets: HashMap::new(),
            authored_call_name_spans: HashMap::new(),
            authored_definition_name_spans: HashMap::new(),
            help_blocks: Vec::new(),
            definition_help: HashMap::new(),
            authored_argument_order: HashMap::new(),
            authored_pin_label_spans: HashMap::new(),
            authored_particle_spans: HashMap::new(),
            shadowed_recovery_causes: Vec::new(),
            authored_advice: Vec::new(),
            short_promises: std::collections::HashMap::new(),
            simultaneous: std::collections::HashSet::new(),
            promise_old: Default::default(),
            promise_answers: Default::default(),
            after_condition: None,
            implicit_j1_numeric_particles: HashSet::new(),
                static_structure_calls: HashMap::new(),
                static_algebra_calls: HashMap::new(),
            registered_call_spans: HashMap::new(),
            registered_definitions: HashMap::new(),
            rd714_niladic_calls: HashMap::new(),
            discarded_call_candidates: HashMap::new(),
            owner_scope_niladic_forms: HashMap::new(),
            owner_scope_depth: 0,
            explicitly_registered_owners: HashSet::new(),
            product_definitions: HashMap::new(),
            schema_categories: HashMap::new(),
            schema_header_names: HashSet::new(),
            product_sequence_names: HashSet::new(),
            schema_construction_nodes: HashSet::new(),
            labelled_in_calls: HashSet::new(),
            acting_callables: HashSet::new(),
            sum_definitions: HashMap::new(),
            declared_sums: HashMap::new(),
            lifecycle_named_units: HashMap::new(),
            bytes_calls: HashMap::new(),
            vc17_named_calls: HashMap::new(),
            atom_value_occurrences: HashMap::new(),
            retirement_commands: HashMap::new(),
            subject_reference_calls: HashMap::new(),
            manipulation_phase_calls: HashMap::new(),
            mode,
            public_callable_context: None,
            public_callable_module: false,
            first_callable_ddl: false,
            first_callable_context: None,
        }
    }

    /// Reparse retained original tails through the same V25 parser, carrying
    /// one compilation-node counter across files; no source concatenation or
    /// path-derived semantic identity is used.
    pub fn parse_public_original_tail(source:&str,path:&str,next_node:u64)->Result<(CanonProgram,u64),ParseError>{
        let tokens=Lexer::new(source).tokenize().map_err(|e|ParseError{span:Span::new(e.pos,e.pos+1),message:e.message})?;
        let mut parser=Self::new_v25_with_mode(tokens,ParseMode::Strict);parser.nid=next_node;
        let program=parser.parse_program(source.into(),path.into())?;Ok((program,parser.nid))
    }
    pub fn parse_with_public_callable_context(source:&str,path:&str,context:std::sync::Arc<RegisteredPublicCallableContext>)->Result<CanonProgram,ParseError>{
        Self::parse_public_callable_consumer(source,path,context,false)
    }

    /// Internal building block for a linked J1 module; this does not select
    /// an execution entry or accept a storage carrier.
    pub fn parse_with_public_callable_module_context(
        source:&str,path:&str,context:std::sync::Arc<RegisteredPublicCallableContext>,
    )->Result<CanonProgram,ParseError>{
        if context.consumer_j1().is_none(){
            return Err(ParseError{span:Span::new(0,0),message:"E_J1_PROFILE_REQUIRED".into()});
        }
        Self::parse_public_callable_consumer(source,path,context,true)
    }

    /// Collect only local, uniquely declared targets before validating a module export.
    pub fn j1_local_export_targets(
        source: &str,
        path: &str,
        syntax: crate::ddl::CheckedJ1Profile,
    ) -> Result<std::collections::BTreeSet<String>, ParseError> {
        let program = Self::parse_unlinked_j1_module(source, path, syntax)?;
        Ok(Self::local_export_targets(&program))
    }

    fn local_export_targets(program: &CanonProgram) -> std::collections::BTreeSet<String> {
        let mut counts = HashMap::new();
        for TopLevelItem::SeedDef(seed) in &program.items {
            let (count, has_body) = counts.entry(seed.canonical_name.as_str()).or_insert((0, false));
            *count += 1;
            *has_body |= seed.body.is_some();
        }
        counts.into_iter()
            .filter(|(_, (count, has_body))| *count == 1 && *has_body)
            .map(|(name, _)| name.to_owned())
            .collect()
    }

    pub fn public_callable_module_prefix(
        source: &str,
        path: &str,
        context: &RegisteredPublicCallableContext,
    ) -> Result<crate::ModuleDirectiveDocument, ParseError> {
        Self::public_callable_consumer_tokens(source, path, context, true)
            .map(|(document, _)| document)
    }

    fn public_callable_consumer_tokens(
        source: &str,
        path: &str,
        context: &RegisteredPublicCallableContext,
        module: bool,
    ) -> Result<(crate::ModuleDirectiveDocument, Vec<Token>), ParseError> {
        let activation=context.activation.as_ref().ok_or_else(||ParseError{span:Span::new(0,0),message:"E_DDL_ACTIVATION_REQUIRED".into()})?;
        let mut directive_context = crate::ModuleDirectiveContext::default()
            .with_known_imports([activation.target.clone()]);
        if module {
            let syntax = context.consumer_j1().ok_or_else(|| ParseError {
                span: Span::new(0, 0), message: "E_J1_PROFILE_REQUIRED".into(),
            })?;
            directive_context = directive_context.with_public_definitions(
                Self::j1_local_export_targets(source, path, syntax)?,
            );
        }
        let (document,tokens)=crate::module_directive::public_callable_module_tokens(source,path,&directive_context,&context)?;
        let imports=document.imports.as_ref().ok_or_else(||ParseError{span:Span::new(0,0),message:"E_DDL_ACTIVATION_REQUIRED".into()})?;
        let request=imports.translation.as_ref().ok_or_else(||ParseError{span:imports.span,message:"E_DDL_ACTIVATION_REQUIRED".into()})?;
        if request.bundle != context.selected_bundle {
            return Err(ParseError { span: request.span, message: "E_DDL_BUNDLE_SELECTION_MISMATCH: 지정한 DDL 묶음과 등록 공급이 다릅니다".into() });
        }
        if imports.entries.as_slice()!=std::slice::from_ref(activation)||(!module && document.exports.is_some())
            ||request.target_language!=context.profile.canonical_name()||request.target_version!=context.profile.version(){return Err(ParseError{span:imports.span,message:"E_DDL_ACTIVATION_OWNER_OR_PROFILE".into()});}
        Ok((document, tokens))
    }

    fn parse_public_callable_consumer(
        source:&str,path:&str,context:std::sync::Arc<RegisteredPublicCallableContext>,module:bool,
    )->Result<CanonProgram,ParseError>{
        let (document, tokens) = Self::public_callable_consumer_tokens(source, path, &context, module)?;
        let start=source.len()-document.declaration_source.len();
        let tokens=tokens.into_iter().filter(|token|token.span.start>=start).collect::<Vec<_>>();
        let syntax=context.consumer_j1();
        let shows=tokens.iter().filter(|t|matches!(t.kind,TokenKind::KwBoyeojugi)&&t.raw==JA.show)
            .map(|t|t.span.start).collect::<Vec<_>>();
        let mut parser=Self::new_v25_with_mode(tokens,ParseMode::Strict);
        parser.j1_executable_type_roles = syntax.is_some();
        parser.nid=context.next_node;parser.public_callable_context=Some(context);
        parser.public_callable_module=module;
        let mut program=parser.parse_program(source.into(),path.into())?;
        if syntax.is_some() {
            resolve_j1_expression_roles(&mut program,&shows)?;
        }
        Ok(program)
    }

    pub fn parse_with_first_callable_context(
        source: &str, path: &str, context: std::sync::Arc<RegisteredFirstCallableContext>,
    ) -> Result<CanonProgram, ParseError> {
        let binding = crate::ddl::bind_first_callable_ja_declaration(
            &context.original, crate::ddl::FIRST_CALLABLE_JA_REGISTRATION.language_profile_identity,
            crate::ddl::FIRST_CALLABLE_JA_REGISTRATION.registration_revision,
        ).map_err(|e| ParseError { span: e.span, message: format!("{}: {}", e.code, e.message) })?;
        let tokens=if let Some(activation)=&context.activation {
            let directive_context=crate::module_directive::ModuleDirectiveContext::default().with_known_imports([activation.binding.target.clone()]);
            let (document,tokens)=crate::module_directive::first_callable_module_tokens(source,path,&directive_context,&context)?;
            let imports=document.imports.as_ref().ok_or_else(||ParseError{span:Span::new(0,0),message:"E_DDL_ACTIVATION_REQUIRED".into()})?;
            let request=imports.translation.as_ref().ok_or_else(||ParseError{span:imports.span,message:"E_DDL_ACTIVATION_REQUIRED".into()})?;
            if request.bundle.is_some() {
                return Err(ParseError { span: request.span, message: "E_DDL_BUNDLE_SUPPLY_REQUIRED: 이 등록에는 지정한 DDL 묶음 공급이 없습니다".into() });
            }
            let profile=crate::ddl::resolve_first_callable_profile_name(&request.target_language,&request.target_version)
                .map_err(|e|ParseError{span:request.span,message:e.to_string()})?;
            if imports.entries.as_slice()!=[activation.binding.clone()] || document.exports.is_some()
                ||profile.identity()!=activation.profile.identity()||profile.version()!=activation.profile.version(){
                return Err(ParseError{span:imports.span,message:"E_DDL_ACTIVATION_OWNER_OR_PROFILE: 명시된 실제 모듈·말씨 판본과 다릅니다".into()});
            }
            let start=source.len()-document.declaration_source.len();
            tokens.into_iter().filter(|token|token.span.start>=start).collect()
        } else {
            Lexer::with_first_callable_registration(source, &binding).and_then(|mut lexer| lexer.tokenize())
                .map_err(|e| ParseError { span: Span::new(e.pos, e.pos + source[e.pos..].chars().next().map_or(0, char::len_utf8)), message: e.message })?
        };
        let mut parser = Self::new_v25_with_mode(tokens, ParseMode::Strict);
        parser.nid = context.original.declaration_program.as_ref().unwrap().id.checked_add(1)
            .ok_or_else(|| ParseError { span: Span::new(0, 0), message: "E_DDL_NODE_LIMIT".into() })?;
        parser.first_callable_context = Some(context);
        parser.parse_program(source.into(), path.into())
    }
    fn is_sum_match_stmt_start(&self) -> bool {
        self.sum_match_boundary().is_some()
    }

    // RD-613 owns a general Expression subject, not an identifier-only form.
    // Locate its grammatical boundary without rewriting authored source.
    fn sum_match_boundary(&self) -> Option<(usize,Option<usize>)> {
        let word=|kind:&TokenKind,text:&str|matches!(kind,TokenKind::Ident(name)|TokenKind::Josa(name) if name==text);
        let mut depth=0usize;
        for index in self.pos..self.tokens.len() {
            let token=&self.tokens[index];
            if depth==0 {
                let followed_by_brace = self.tokens.get(index + 1)
                    .is_some_and(|next| matches!(next.kind, TokenKind::LBrace));
                if index > self.pos && followed_by_brace && token.raw != "따라"
                    && word(&token.kind, "따라")
                {
                    return Some((index, None));
                }
                let followed_by_body=self.tokens.get(index+1).is_some_and(|next|next.raw=="따라" && word(&next.kind,"따라"))
                    && self.tokens.get(index+2).is_some_and(|next|matches!(next.kind,TokenKind::LBrace));
                if followed_by_body && index>self.pos && word(&token.kind,"에") {
                    return Some((index,None));
                }
                if followed_by_body && matches!(&token.kind,TokenKind::Ident(name) if name.len()>'에'.len_utf8() && name.ends_with('에')) {
                    return Some((index+1,Some(index)));
                }
                match &token.kind {
                    TokenKind::KwHaebogo if self.tokens.get(index + 1).is_some_and(|next| next.raw == "안되면") => return None,
                    TokenKind::Eof|TokenKind::Semicolon|TokenKind::Arrow|TokenKind::Define => return None,
                    TokenKind::Dot => {
                        let postfix=self.tokens.get(index.wrapping_sub(1)).is_some_and(|previous|previous.span.end==token.span.start)
                            && self.tokens.get(index+1).is_some_and(|next|next.span.start==token.span.end
                                && matches!(next.kind,TokenKind::Ident(_)|TokenKind::BranchRole(_)));
                        if !postfix {return None;}
                    }
                    _=>{}
                }
            }
            match &token.kind {
                TokenKind::LParen|TokenKind::LBracket|TokenKind::LBrace=>depth+=1,
                TokenKind::RParen|TokenKind::RBracket|TokenKind::RBrace=>{
                    if depth==0 {return None;}
                    depth-=1;
                }
                _=>{}
            }
        }
        None
    }

    fn is_sum_definition_stmt_start(&self) -> bool {
        self.check_ident()
            && self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::Colon))
            && self.peek_kind_n_is(2, |kind| matches!(kind, TokenKind::KwGallaessi))
            && self.peek_kind_n_is(3, |kind| matches!(kind, TokenKind::Define))
    }

    fn parse_sum_definition_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.current_span();
        let name = self.expect_ident("고름씨 이름")?.name().to_owned();
        if self.sum_definitions.contains_key(&name) {
            return Err(ParseError {
                span: start,
                message: format!("E_SUM_DEFINITION_DUPLICATE: `{name}` 고름씨가 이미 선언되었습니다"),
            });
        }
        self.expect(&TokenKind::Colon, ":")?;
        let kind = self.current().span;
        if self.source.get(kind.start..kind.end)==Some("遅延式") {
            return Err(self.error("E_SUM_DEFINITION_KIND: `遅延式`은 아직 지원하지 않습니다"));
        }
        if self.current().raw!="고름씨" {
            return Err(self.error("E_SUM_DEFINITION_KIND: 고름씨 선언에는 `고름씨`를 사용해야 합니다"));
        }
        self.expect(&TokenKind::KwGallaessi, "고름씨")?;
        self.expect(&TokenKind::Define, ":=")?;
        self.expect(&TokenKind::LBrace, "{")?;
        let mut branches = Vec::new();
        let mut branch_names = HashSet::new();
        while !self.check(&TokenKind::RBrace) {
            let branch_start = self.current_span();
            let branch_token = match self.current().kind.clone() {
                TokenKind::BranchRole(branch) => {
                    let token = self.advance();
                    (branch, self.to_ast_span(token.span))
                }
                _ => return Err(self.error("E_SUM_SCHEMA_BRANCH_NAME_REQUIRED: 고름씨 선언 안에는 소유자 접두어 없이 `$이름`을 사용해야 합니다")),
            };
            if !branch_names.insert(branch_token.0.clone()) {
                return Err(ParseError {
                    span: branch_token.1,
                    message: format!("E_SUM_BRANCH_DUPLICATE: `{name}.${}` 갈래가 중복되었습니다", branch_token.0),
                });
            }
            let mut payload = Vec::new();
            if self.check(&TokenKind::LParen) {
                self.advance();
                let mut pins=HashSet::new();
                loop {
                    let binder_token = self.expect_ident("고름씨 값 갈래 받는 이름")?;
                    let binder = binder_token.raw.clone();
                    if !pins.insert(binder.clone()) {
                        return Err(ParseError {span:self.to_ast_span(binder_token.span),
                            message:format!("E_SUM_PAYLOAD_PIN_DUPLICATE: 갈래 받는 이름이 중복되었습니다: {binder}")});
                    }
                    self.expect(&TokenKind::Colon, ":")?;
                    let type_ref = self.parse_type_ref()?;
                    payload.push(SumBranchPayload {
                        binder, binder_span:self.to_ast_span(binder_token.span), type_ref,
                    });
                    if !self.check(&TokenKind::Comma) {break;}
                    self.advance();
                }
                self.expect(&TokenKind::RParen, ")")?;
            }
            self.expect(&TokenKind::Dot, ".")?;
            branches.push(SumBranchDecl {
                id: self.next_id(),
                span: branch_start.merge(&self.previous_span()),
                name: branch_token.0,
                payload,
            });
        }
        if branches.is_empty() {
            return Err(ParseError {
                span: start,
                message: "E_SUM_BRANCH_REQUIRED: 고름씨에는 하나 이상의 갈래가 필요합니다".to_string(),
            });
        }
        self.expect(&TokenKind::RBrace, "}")?;
        let mood = self.consume_stmt_terminator()?;
        self.sum_definitions.insert(name.clone(), branches.clone());
        Ok(Stmt::SumDefinition {
            id: self.next_id(),
            span: start.merge(&self.previous_span()),
            mood,
            name,
            branches,
        })
    }

    /// A definition or hook body runs after the whole source has been read, so it
    /// may use a 고름씨 written later. The root body still reads in order.
    fn known_sum(&self, name: &str) -> Option<&Vec<SumBranchDecl>> {
        self.sum_definitions.get(name)
            .or_else(|| self.runs_after_reading().then(|| self.declared_sums.get(name)).flatten())
    }

    fn scan_sum_definitions(&mut self) -> HashMap<String, Vec<SumBranchDecl>> {
        if self.source_epoch != SourceEpoch::V25 { return HashMap::new(); }
        let (pos, nid) = (self.pos, self.nid);
        let read = std::mem::take(&mut self.sum_definitions);
        let sites = self.type_reference_sites.take();
        let mut depth = 0usize;
        for index in 0..self.tokens.len() {
            if depth == 0 {
                self.pos = index;
                // The ordinary reading reports a malformed declaration in place.
                if self.is_sum_definition_stmt_start() { let _ = self.parse_sum_definition_stmt(); }
            }
            match self.tokens[index].kind {
                TokenKind::LBrace => depth += 1,
                TokenKind::RBrace => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        (self.pos, self.nid) = (pos, nid);
        self.type_reference_sites = sites;
        std::mem::replace(&mut self.sum_definitions, read)
    }

    /// 모듬마다 읽을 때 `별칭.이름`의 이름 자리. 별칭은 이 모듬의 쓰임에서 정한 것만
    /// 머리 이름 목록에 `별칭.` 꼴로 들어 있다. 이은 뒤의 글에는 이 꼴이 남지 않는다.
    fn imported_name_follows(&self, index: usize) -> bool {
        let (Some(alias), Some(dot), Some(name)) =
            (self.tokens.get(index), self.tokens.get(index + 1), self.tokens.get(index + 2)) else { return false; };
        self.discovering_module_declarations
            && matches!(alias.kind, TokenKind::Ident(_) | TokenKind::Josa(_))
            && matches!(dot.kind, TokenKind::Dot)
            && matches!(name.kind, TokenKind::Ident(_) | TokenKind::Josa(_))
            && alias.span.end == dot.span.start && dot.span.end == name.span.start
            && self.schema_header_names.contains(&format!("{}.", alias.raw))
    }

    /// `별칭.이름`이 가리키는 정의는 다른 모듬에 있다. 갈래와 값의 검사는 이은 글을 읽을 때 한다.
    fn is_imported_owner(&self, owner: &str) -> bool {
        self.discovering_module_declarations && owner.contains('.')
    }

    fn expect_owner_name(&mut self, expected: &str) -> Result<String, ParseError> {
        let imported = self.imported_name_follows(self.pos);
        let mut name = self.expect_ident(expected)?.raw.clone();
        if imported {
            self.advance();
            name = format!("{name}.{}", self.expect_ident(expected)?.raw);
        }
        Ok(name)
    }

    fn sum_branch_schemas(&self,owner:&str,applied:Option<&TypeRef>,span:Span)
        ->Result<Vec<crate::sum_owner::ResolvedSumBranch>,ParseError> {
        if let Some(kind)=applied {
            return crate::sum_owner::resolve_applied_sum_owner(kind,span)
                .map(|resolved|resolved.branches).map_err(|message|ParseError{span,message});
        }
        self.known_sum(owner).map(|branches|branches.iter().map(|branch|
            crate::sum_owner::ResolvedSumBranch{name:branch.name.clone(),payload:branch.payload.clone()}).collect())
            .ok_or_else(||ParseError{span,message:format!("E_SUM_OWNER_UNKNOWN: `{owner}` 고름씨가 선언되지 않았습니다")})
    }

    fn parse_sum_branch_value(&mut self,owner:String,applied_owner:Option<TypeRef>,start:Span)->Result<Expr,ParseError> {
        let branch_token=self.advance();
        let TokenKind::BranchRole(branch)=branch_token.kind.clone() else {return Err(self.error("owner.$갈래"));};
        let imported=applied_owner.is_none()&&self.is_imported_owner(&owner);
        let definitions=if imported {vec![crate::sum_owner::ResolvedSumBranch{name:branch.clone(),payload:Vec::new()}]}
            else {self.sum_branch_schemas(&owner,applied_owner.as_ref(),start)?};
        let declaration=definitions.iter().find(|schema|schema.name==branch)
            .ok_or_else(||ParseError{span:self.to_ast_span(branch_token.span),message:format!("E_SUM_BRANCH_UNKNOWN: `{owner}.${branch}` 갈래가 선언되지 않았습니다")})?;
        let mut payload=Vec::new();
        if self.check(&TokenKind::LParen) {
            if !imported&&declaration.payload.is_empty() {return Err(ParseError{span:self.current_span(),
                message:format!("E_SUM_BRANCH_NULLARY_PAYLOAD: `{owner}.${branch}`{particle} 값을 받지 않는 갈래입니다",
                    particle = crate::name_particle(&branch, "는"))});}
            self.advance();
            let mut supplied=HashSet::new();
            loop {
                let pin_span=self.current_span();
                let pin=self.expect_ident("고름씨 값 이름")?.raw.clone();
                if !imported&&!declaration.payload.iter().any(|schema|schema.binder==pin) {
                    let message = if applied_owner.is_some() && branch == "안됨" && pin == "이유" {
                        "E_SUM_BRANCH_PAYLOAD_PIN: 맺음의 실패 값 이름은 `까닭`으로 바뀌었습니다".to_owned()
                    } else {
                        format!("E_SUM_BRANCH_PAYLOAD_PIN: `{owner}.${branch}`에 선언되지 않은 값 이름입니다: {pin}")
                    };
                    return Err(ParseError { span: pin_span, message });
                }
                if !supplied.insert(pin.clone()) {return Err(ParseError{span:pin_span,
                    message:format!("E_SUM_BRANCH_PAYLOAD_DUPLICATE: 값 이름이 중복되었습니다: {pin}")});}
                self.expect(&TokenKind::Equals,"=")?;
                let value=self.parse_expr()?;
                payload.push(SumPayloadArgument{pin,span:pin_span,value});
                if !self.check(&TokenKind::Comma) {break;}
                self.advance();
            }
            self.expect(&TokenKind::RParen,")")?;
        }
        if !imported&&declaration.payload.len()!=payload.len() {return Err(ParseError{span:self.to_ast_span(branch_token.span),
            message:format!("E_SUM_BRANCH_PAYLOAD_REQUIRED: `{owner}.${branch}`에는 명시적 값이 필요합니다")});}
        Ok(Expr::new(self.next_id(),start.merge(&self.previous_span()),
            ExprKind::SumBranchValue{owner,applied_owner,branch,payload}))
    }

    fn try_parse_sum_match_stmt(&mut self) -> Result<Option<Stmt>, ParseError> {
        let Some((boundary,attached))=self.sum_match_boundary() else {return Ok(None);};
        let start = self.current_span();
        let marker=std::mem::replace(&mut self.tokens[boundary].kind,TokenKind::Eof);
        let original=attached.map(|index|(index,self.tokens[index].clone()));
        if let Some(index)=attached {
            let stem=self.tokens[index].raw.strip_suffix('에').expect("attached case suffix").to_string();
            self.tokens[index].raw=stem.clone();
            self.tokens[index].kind=TokenKind::Ident(stem);
            self.tokens[index].span.end-='에'.len_utf8();
        }
        let parsed=self.parse_expr();
        self.tokens[boundary].kind=marker;
        if let Some((index,token))=original {self.tokens[index]=token;}
        let subject=parsed?;
        if self.pos!=boundary {return Err(self.error("E_SUM_MATCH_SUBJECT_EXPRESSION: `에 따라` 앞에는 하나의 식이 필요합니다"));}
        let marker = self.current();
        let japanese = matches!(&marker.kind, TokenKind::Ident(name) if name == "따라")
            && marker.raw != "따라";
        if self.j1_executable_type_roles && !japanese {
            let (current, _) = crate::dialect::changed_j1_term("따라")
                .expect("the J1 sum-match term is registered in the dialect table");
            let (marker_start, marker_end) = if let Some(index) = attached {
                (self.tokens[index].span.end - '에'.len_utf8(), marker.span.end)
            } else {
                (marker.span.start, self.tokens[self.pos + 1].span.end)
            };
            return Err(ParseError {
                span: self.to_ast_span(crate::lexer::Span::new(marker_start, marker_end)),
                message: format!("E_J1_UNREGISTERED_SURFACE: 「에 따라」は日本語の基本語として登録されていません。「{current}」を使ってください（에 따라）"),
            });
        }
        if japanese {
            let (current, retired) = crate::dialect::changed_j1_term("따라")
                .expect("the J1 sum-match term is registered in the dialect table");
            if marker.raw == retired {
                return Err(ParseError {
                    span: self.current_span(),
                    message: format!("E_J1_RETIRED_TERM: 「{retired}」は「{current}」に変わりました"),
                });
            }
        } else if attached.is_none() {
            self.advance(); // 에
        }
        self.advance(); // 따라 / に応じて
        let match_header_span = start.merge(&self.previous_span());
        self.expect(&TokenKind::LBrace, "{")?;

        let mut arms = Vec::new();
        let mut arm_names = HashSet::new();
        let mut match_owner: Option<String> = None;
        let mut match_branches=Vec::new();
        let mut default_body = None;
        // The arm markers are owned by this grammar. A Japanese arm is not
        // an ordinary conditional statement, so its marker remains an identifier
        // until the declared branch and any payload binders have been parsed.
        let j1_arm_terms = self.j1_executable_type_roles.then(|| {
            let (condition, _) = crate::dialect::j1_role_term("이면")
                .expect("the J1 conditional term is registered");
            let (default, retired_default) = crate::dialect::changed_j1_term("아니면")
                .expect("the J1 default term is registered");
            (condition, default, retired_default)
        });
        while !self.check(&TokenKind::RBrace) {
            let j1_default = j1_arm_terms.is_some_and(|(_, current, retired)| {
                matches!(self.current().kind, TokenKind::Ident(_) | TokenKind::KwAniramyeon)
                    && (self.current().raw == current || self.current().raw == retired)
            });
            if self.check(&TokenKind::KwAniramyeon) || j1_default {
                if let Some((_, current, retired)) = j1_arm_terms {
                    if self.current().raw == retired {
                        return Err(ParseError {
                            span: self.current_span(),
                            message: format!("E_J1_RETIRED_TERM: 「{retired}」は「{current}」に変わりました"),
                        });
                    }
                }
                if self.current().raw != "아니면" && !j1_default {
                    return Err(self.error("E_SUM_MATCH_DEFAULT_RAW: 고름씨 기본 갈래에는 `아니면`만 사용할 수 있습니다"));
                }
                if default_body.is_some() {
                    return Err(ParseError {
                        span: self.current_span(),
                        message: "E_SUM_MATCH_DEFAULT_DUPLICATE: `아니면`은 한 번만 허용됩니다".to_string(),
                    });
                }
                self.advance();
                let body = self.parse_body()?;
                self.consume_stmt_terminator()?;
                default_body = Some(body);
                if !self.check(&TokenKind::RBrace) {
                    return Err(ParseError {
                        span: self.current_span(),
                        message: "E_SUM_MATCH_DEFAULT_LAST: `아니면`은 마지막 갈래여야 합니다".to_string(),
                    });
                }
                break;
            }

            let arm_start = self.current_span();
            let owner_span=self.current_span();
            let (owner,applied_owner)=if self.check(&TokenKind::LParen) {
                let kind=self.parse_type_ref()?;
                let resolved=crate::sum_owner::resolve_applied_sum_owner(&kind,owner_span)
                    .map_err(|message|ParseError{span:owner_span,message})?;
                (resolved.key,Some(resolved.type_ref))
            } else {(self.expect_owner_name("고름씨 소유자")?,None)};
            self.expect_adjacent_dot(self.previous_span().end)?;
            let branch_token = match self.current().kind.clone() {
                TokenKind::BranchRole(branch) => {
                    let token = self.advance();
                    (branch, token)
                }
                _ => return Err(self.error("owner.$갈래")),
            };
            let branch = branch_token.0;
            let branch_span = self.to_ast_span(branch_token.1.span);
            let imported = applied_owner.is_none() && self.is_imported_owner(&owner);
            let recovery_pattern = self.source_epoch == SourceEpoch::V25
                && owner == "까닭" && applied_owner.is_none() && self.known_sum(&owner).is_none()
                && self.pattern_name_is_bound("까닭")
                && matches!(&subject.kind, ExprKind::Var(name) if name == "까닭");
            let definitions = if recovery_pattern {
                crate::sum_owner::recovery_cause_branches()
            } else { match self.sum_branch_schemas(&owner, applied_owner.as_ref(), owner_span) {
                Err(_) if imported => vec![crate::sum_owner::ResolvedSumBranch { name: branch.clone(), payload: Vec::new() }],
                Ok(definitions) => definitions,
                Err(error) if applied_owner.is_none() => crate::sum_owner::resolve_named_builtin_sum_owner(&owner)
                    .map(|resolved| resolved.branches).ok_or(error)?,
                Err(error) => return Err(error),
            }};
            let declaration = definitions.iter().find(|candidate| candidate.name == branch).cloned().ok_or_else(|| ParseError {
                span: branch_span,
                message: format!("E_SUM_BRANCH_UNKNOWN: `{owner}.${branch}` 갈래가 선언되지 않았습니다"),
            })?;
            if let Some(expected_owner) = &match_owner {
                if expected_owner != &owner {
                    return Err(ParseError {
                        span: owner_span,
                        message: "E_SUM_MATCH_OWNER_MISMATCH: 한 `에 따라` 문장은 하나의 정확한 고름씨 소유자만 다룰 수 있습니다".to_string(),
                    });
                }
            } else {
                match_owner = Some(owner.clone());
                match_branches=definitions.iter().map(|branch|branch.name.clone()).collect();
            }
            if !arm_names.insert(branch.clone()) {
                return Err(ParseError {
                    span: branch_span,
                    message: format!("E_SUM_MATCH_BRANCH_DUPLICATE: `{owner}.${branch}` 갈래가 중복되었습니다"),
                });
            }
            let mut binder = Vec::new();
            if self.check(&TokenKind::LParen) {
                if !imported && declaration.payload.is_empty() {
                    return Err(ParseError {
                        span: self.current_span(),
                        message: format!("E_SUM_MATCH_NULLARY_BINDER: `{owner}.${branch}`{particle} 값을 받지 않는 갈래입니다",
                            particle = crate::name_particle(&branch, "는")),
                    });
                }
                self.advance();
                if self.check(&TokenKind::RParen) {
                    return Err(self.error("E_SUM_MATCH_BINDER_EMPTY: 받는 이름 목록은 비워 둘 수 없습니다"));
                }
                let mut selected=HashSet::new();
                loop {
                let token = self.expect_ident("값 갈래 받는 이름")?;
                let pin = token.raw.clone();
                let schema_pin = if self.j1_executable_type_roles && recovery_pattern && pin == "理由" {
                    "이유"
                } else { pin.as_str() };
                if !imported && !declaration.payload.iter().any(|schema|schema.binder==schema_pin) {
                    let allowed = declaration.payload.iter()
                        .map(|schema| schema.binder.as_str()).collect::<Vec<_>>().join(", ");
                    let message = if applied_owner.is_some() && branch == "안됨" && pin == "이유" {
                        "E_SUM_MATCH_BINDER_UNKNOWN: 맺음의 실패 받는 이름은 `까닭`으로 바뀌었습니다".to_owned()
                    } else {
                        format!(
                            "E_SUM_MATCH_BINDER_UNKNOWN: `{owner}.${branch}`에서 `{pin}`{particle} 받을 수 없습니다. 받을 수 있는 이름: {allowed}",
                            particle = crate::name_particle(&pin, "을")
                        )
                    };
                    return Err(ParseError { span: self.to_ast_span(token.span), message });
                }
                if !selected.insert(pin.clone()) {
                    return Err(ParseError {span:self.to_ast_span(token.span),
                        message:format!("E_SUM_MATCH_BINDER_DUPLICATE: 받는 이름이 중복되었습니다: {pin}")});
                }
                if self.pattern_name_is_bound(&pin) {
                    // RD-613 refuses the capture. A `채비` name reaches every body, so
                    // only a rename helps there; a body above an ordinary name does not see it.
                    let way = if self.setup_names.contains(&pin) {
                        format!("`채비`의 `{pin}` 이름을 다른 이름으로 바꾸세요")
                    } else {
                        format!("바깥의 `{pin}` 이름을 다른 이름으로 바꾸거나, 이 갈래를 바깥 `{pin}`보다 위에 적은 움직씨로 빼세요")
                    };
                    return Err(ParseError {
                        span: self.to_ast_span(token.span),
                        message: format!("E_SUM_MATCH_BINDER_CAPTURE: 바깥에 이미 `{pin}` 이름이 있어 갈래에서 같은 이름으로 받을 수 없습니다. {way}"),
                    });
                }
                binder.push(SumPatternBinder {id:self.next_id(),span:self.to_ast_span(token.span),pin,registered_pin_identity:None});
                if !self.check(&TokenKind::Comma) {break;}
                self.advance();
                }
                self.expect(&TokenKind::RParen, ")")?;
            }
            let korean_condition = self.check(&TokenKind::KwMajeumyeon)
                && self.current().raw == "이면";
            let j1_condition = j1_arm_terms.is_some_and(|(condition, _, _)| {
                matches!(self.current().kind, TokenKind::Ident(_) | TokenKind::KwMajeumyeon)
                    && self.current().raw == condition
            });
            if !korean_condition && !j1_condition {
                let marker = j1_arm_terms.map_or("이면", |(condition, _, _)| condition);
                return Err(self.error(&format!("E_SUM_MATCH_ARM_CONDITION: 고름씨 갈래 조건에는 `{marker}`만 사용할 수 있습니다")));
            }
            self.advance();
            let body = self.parse_sum_match_arm_body(&binder)?;
            self.consume_stmt_terminator()?;
            arms.push(SumMatchArm {
                recovery_pattern,
                id: self.next_id(),
                span: arm_start.merge(&self.previous_span()),
                owner,
                applied_owner,
                branch,
                binder,
                body,
            });
        }
        self.expect(&TokenKind::RBrace, "}")?;
        if arms.is_empty() {
            return Err(ParseError {
                span: start,
                message: "E_SUM_MATCH_ARM_REQUIRED: `에 따라`에는 하나 이상의 갈래가 필요합니다".to_string(),
            });
        }
        if default_body.is_none() && !match_owner.as_ref().is_some_and(|owner| self.is_imported_owner(owner)) {
            if arms.len() != match_branches.len() || match_branches.iter().any(|branch| !arm_names.contains(branch)) {
                return Err(ParseError {
                    span: match_header_span,
                    message: "E_SUM_MATCH_EXHAUSTIVE_REQUIRED: `아니면`이 없으면 선언된 모든 갈래를 정확히 한 번씩 다뤄야 합니다".to_string(),
                });
            }
        }
        let mood = self.consume_stmt_terminator()?;
        Ok(Some(Stmt::SumMatch {
            id: self.next_id(),
            span: start.merge(&self.previous_span()),
            mood,
            subject,
            arms,
            default_body,
        }))
    }

    fn parse_sum_match_arm_body(&mut self, binders: &[SumPatternBinder]) -> Result<Body, ParseError> {
        let start = self.current_span();
        self.expect(&TokenKind::LBrace, "{")?;
        self.enter_scope();
        for binder in binders {
            self.declare_name(&binder.pin);
        }
        // A parenthesized value is read twice when the first reading fails. The
        // names of this arm must not outlive that failure.
        let parsed = (|| {
            let mut stmts = Vec::new();
            while !self.check(&TokenKind::RBrace) {
                stmts.push(self.parse_stmt(false)?);
            }
            self.expect(&TokenKind::RBrace, "}")?;
            Ok(stmts)
        })();
        self.exit_scope();
        let stmts = parsed?;
        Ok(Body {
            id: self.next_id(),
            span: start.merge(&self.previous_span()),
            stmts,
        })
    }

    fn expect_adjacent_dot(&mut self, expected_end: usize) -> Result<(), ParseError> {
        if !self.check(&TokenKind::Dot) || self.current().span.start != expected_end {
            return Err(self.error("owner.$갈래의 붙은 `.`"));
        }
        self.advance();
        if self.current().span.start != expected_end + 1 {
            return Err(self.error("owner.$갈래의 붙은 `$`"));
        }
        Ok(())
    }

    fn next_id(&mut self) -> NodeId {
        let id = self.nid;
        self.nid += 1;
        id
    }
    /// Preserve the exact token span supplied by parse_call_name separately
    /// from the whole call/argument syntax. Neither span selects a target.
    fn parsed_source_call(&mut self,span:Span,mut args:Vec<ArgBinding>,func:String,name_span:Span)->Result<Expr,ParseError> {
        // RD-339: a place given by position and a place given by its label are
        // two ways to call. One call uses one of them for every place it fills.
        // A basic callable with fixed labels reports the mix itself, with its own example.
        if self.source_epoch == SourceEpoch::V25 && crate::stdlib::fixed_named_builtin_pins(&func, &args).is_none() {
            let labelled = |arg: &ArgBinding| self.authored_pin_label_spans.contains_key(&arg.id);
            let by_position = |arg: &ArgBinding| arg.josa.is_none() && arg.resolved_pin.is_none()
                && matches!(arg.binding_reason, BindingReason::Positional | BindingReason::Dictionary);
            if let (Some(first), Some(bare)) = (args.iter().find(|arg| labelled(arg)), args.iter().find(|arg| by_position(arg))) {
                let label = first.resolved_pin.as_deref().unwrap_or("이름");
                return Err(ParseError {
                    span: bare.span,
                    message: format!("E_CALL_PIN_MIXED: `{func}`을(를) 부를 때 이름표를 적은 자리(`{label}=…`)와 적지 않은 자리를 섞었습니다. 모든 자리에 이름표를 적거나, 모두 빼고 차례대로 적으세요"),
                });
            }
        }
        if self.j1_executable_type_roles && args.iter().any(|arg| arg.resolved_pin.as_deref() == Some("関数"))
            && !crate::j1_basic_registration::j1_basic_callable(&func, &args)
                .is_some_and(|row| row.pins.iter().any(|(surface, _)| *surface == "関数")) {
            return Err(ParseError { span: name_span, message: "E_MULTILANG_PIN_UNREGISTERED: 関数はこの呼び出し先の登録引数名ではありません".into() });
        }
        if self.j1_executable_type_roles && crate::j1_basic_registration::has_j1_basic_callable(&func) {
            let bound = |name: &str| self.pattern_name_is_bound(name) || name.split_once('.')
                .is_some_and(|(root, _)| self.pattern_name_is_bound(root));
            let original_bound = crate::j1_basic_registration::j1_basic_callable(&func, &args).is_some_and(|row|
                bound(row.original) || bound(crate::stdlib::canonicalize_stdlib_alias(row.original)));
            // A result place inside its own definition is not a second
            // callable. Keep the existing positional overload check for a
            // registered text-producing call used as the length operand.
            let owned_length_result = self.result_place_owner.as_ref().is_some_and(|owner| {
                owner.canonical_name == func
                    && self.declared_scopes[owner.scope_depth..].iter().all(|scope| {
                        !scope.explicit.contains(&func) && !scope.ordinary.contains(&func)
                    })
                    && crate::j1_basic_registration::j1_basic_callable(&func, &args)
                        .is_some_and(|row| row.original == "길이")
                    && matches!(args.as_slice(), [arg] if arg.josa.is_none()
                        && arg.binding_reason == BindingReason::Positional
                        && !self.authored_pin_label_spans.contains_key(&arg.id)
                        && matches!(&arg.expr.kind, ExprKind::Call { func: inner, args: inputs }
                            if crate::j1_basic_registration::j1_basic_callable(inner, inputs)
                                .is_some_and(|row| row.result == "글" && !bound(inner))))
            });
            if (bound(&func) && !owned_length_result) || original_bound {
                return Err(ParseError { span: name_span, message: "E_MULTILANG_CALL_OWNER_CONFLICT: 呼び出し先が重複しています".into() });
            }
        }
        self.remember_positional_attached_names(&args);
        // These definitions own the authored 시작 pin despite general lexer normalization.
        if matches!(func.as_str(), crate::stdlib::builtin_registry::원문고정본_바이트범위
            | crate::stdlib::builtin_registry::결정난수_눈금값
            | crate::stdlib::builtin_registry::보간_선형)
        {
            for arg in &mut args {
                let authored = self.authored_pin_label_spans.get(&arg.id)
                    .and_then(|site| self.source.get(site.start..site.end));
                if authored == Some("시작") {
                    arg.resolved_pin = Some("시작".into());
                }
            }
        }
        let id=self.next_id();self.authored_call_name_spans.insert(id,name_span);
        self.authored_argument_order.insert(id,args.iter().map(|arg|arg.id).collect());
        self.remember_attached_call(id, &func, span, &args);
        self.resolve_registered_attached_arguments(&mut args, id, span, &func)?;
        Ok(Expr::new(id,span,ExprKind::Call{args,func}))
    }

    /// Test-only lesson selection. The document keeps the original source
    /// and byte ranges. Only the parser's local token view is projected.
    #[doc(hidden)]
    pub fn parse_english_show_trial(
        source: &str,
        file_path: &str,
        mode: ParseMode,
    ) -> Result<CanonProgram, ParseError> {
        let words = &crate::lexer::lesson_words::ENGLISH_SHOW_TRIAL;
        let offset = if source == "1 show." {
            // Preserve the exact first-trial input.
            0
        } else if source.lines().next() == Some(words.header) {
            source.find('\n').map_or(source.len(), |index| index + 1)
        } else {
            return Err(ParseError {
                span: Span::new(0, source.lines().next().map_or(0, str::len)),
                message: "E_EN_TRIAL_HEADER: Start the first line with #!English.".into(),
            });
        };
        let mut tokens = Lexer::new(&source[offset..]).tokenize().map_err(|error| ParseError {
            span: Span::new(offset + error.pos, offset + error.pos),
            message: "E_EN_TRIAL_TOKEN: Check the spelling or punctuation here.".into(),
        })?;
        for token in &mut tokens {
            token.span.start += offset;
            token.span.end += offset;
        }
        for index in 0..tokens.len() {
            let token = &tokens[index];
            let raw = token.raw.as_str();
            let error = |message: &str| ParseError {
                span: Span::new(token.span.start, token.span.end),
                message: message.into(),
            };
            if raw.chars().any(|ch| !ch.is_ascii()) && !raw.starts_with('"') {
                return Err(error("E_EN_TRIAL_WORD: Use the English lesson spelling here."));
            }
            if !matches!(&token.kind, TokenKind::Ident(_)) { continue; }
            let next = tokens.get(index + 1).map(|t| &t.kind);
            let previous = index.checked_sub(1).and_then(|i| tokens.get(i));
            let call = previous.is_some_and(|t| t.kind == TokenKind::RParen);
            let field = next == Some(&TokenKind::Colon);
            let label = next == Some(&TokenKind::Equals);
            let word = match raw {
                "show" => "보여주기",
                name if name == words.setup && next == Some(&TokenKind::LBrace) => "채비",
                "settings" if next == Some(&TokenKind::LBrace) => "설정",
                "step_count" if field => "마디수",
                "guide" if field => "길잡이",
                "adjust" if next == Some(&TokenKind::LBrace) => "매김",
                "range" if field => "범위",
                "interval" if field => "간격",
                "integer" if previous.is_some_and(|t| t.kind == TokenKind::Colon) => "바른수",
                "rational" if previous.is_some_and(|t| t.kind == TokenKind::Colon) => "나눔수",
                "list" if next == Some(&TokenKind::LBracket) => "차림",
                "true" => "참",
                "false" => "거짓",
                "then" if call => "이면",
                "else" => "아니면",
                "every" if call => "마다",
                "step" if next == Some(&TokenKind::RParen)
                    && tokens.get(index + 2).is_some_and(|t| t.raw == "every")
                    && previous.is_some_and(|t| t.kind == TokenKind::LParen) => "매마디",
                "step" if previous.is_some_and(|t| t.raw.bytes().all(|b| b.is_ascii_digit()))
                    && tokens.get(index + 1).is_some_and(|t| t.kind == TokenKind::RParen)
                    && tokens.get(index + 2).is_some_and(|t| t.raw == "every") => "마디",
                "step" => return Err(error("E_EN_TRIAL_STEP: Use (step) every or give a step count.")),
                "round" | "sqrt" | "abs" | "length" if call => {
                    let mut depth = 0;
                    let mut comma = false;
                    let mut named = false;
                    for item in tokens[..index].iter().rev() {
                        match item.kind {
                            TokenKind::RParen => depth += 1,
                            TokenKind::LParen => {
                                depth -= 1;
                                if depth == 0 { break; }
                            }
                            TokenKind::Comma if depth == 1 => comma = true,
                            TokenKind::Equals if depth == 1 => named = true,
                            _ => {}
                        }
                    }
                    if comma && !named || named && !comma {
                        return Err(error("E_EN_TRIAL_ARGUMENTS: Give one value by position or name each of several values."));
                    }
                    match raw {
                        "round" => "반올림",
                        "sqrt" => "제곱근",
                        "abs" => "절댓값",
                        _ => "길이",
                    }
                }
                "number" if label => "수",
                "decimals" if label => "소수아래",
                "method" if label => "방식",
                "pow" | "powi" | "distance" if call =>
                    return Err(error("E_EN_TRIAL_UNREGISTERED: This call is not registered for the lesson.")),
                _ => continue,
            };
            let kind = match word {
                "보여주기" => TokenKind::KwBoyeojugi,
                "이면" => TokenKind::KwMajeumyeon,
                "아니면" => TokenKind::KwAniramyeon,
                "마다" => TokenKind::Josa(word.into()),
                _ => TokenKind::Ident(word.into()),
            };
            tokens[index].kind = kind;
            tokens[index].raw = word.into();
        }
        let mut parser = Self::new_v25_with_mode(tokens, mode);
        parser.parse_program(source.to_owned(), file_path.to_owned()).map_err(|error| {
            let code = error.message.split_once(':').map(|(code, _)| code)
                .filter(|code| code.starts_with("E_")).unwrap_or("E_EN_TRIAL_PARSE");
            ParseError { span: error.span, message: format!("{code}: Check the statement, argument names and final period.") }
        })
    }

    pub fn parse_program(
        &mut self,
        source: String,
        file_path: String,
    ) -> Result<CanonProgram, ParseError> {
        self.parse_program_phase(source, file_path, true, &ModuleHeaders::default())
    }

    /// Declaration discovery only. Imported call targets are resolved after
    /// linking; this result must never be used as an executable program.
    pub fn parse_unlinked_module(
        &mut self,
        source: String,
        file_path: String,
    ) -> Result<CanonProgram, ParseError> {
        self.parse_program_phase(source, file_path, false, &ModuleHeaders::default())
    }

    /// Syntax-only headers from the same already selected module closure.
    /// This does not resolve or admit a constructor; the linked program must
    /// still contain its actual declaration and pass ordinary vc04 validation.
    pub fn parse_unlinked_module_with_schema_headers(&mut self,source:String,file_path:String,headers:&ModuleHeaders)
        ->Result<CanonProgram,ParseError>{self.parse_program_phase(source,file_path,false,headers)}
    /// `aliases`는 같은 모듬의 첫머리에서 읽은 별칭이다. 첫머리는 다른 파일에 있을 수 있다.
    pub fn discover_module_headers(source:&str,aliases:&HashSet<String>)->Result<ModuleHeaders,ParseError>{
        let(mut lexer,_)=Lexer::with_korean_source_header(source).map_err(|e|ParseError{span:Span::new(e.pos,e.pos+1),message:e.message})?;
        let tokens=lexer.tokenize().map_err(|e|ParseError{span:Span::new(e.pos,e.pos+1),message:e.message})?;
        let mut parser=Self::new_v25_with_mode(tokens,ParseMode::Strict);parser.source=source.into();
        parser.schema_header_names=parser.scan_schema_header_names();
        let schemas=parser.schema_header_names.clone();
        parser.schema_header_names.extend(aliases.iter().cloned());
        parser.discovering_module_declarations=true;
        let sums=parser.scan_sum_definitions();
        let setup_names=parser.scan_setup_names();
        Ok(ModuleHeaders{schemas,sums,setup_names})
    }
    /// 모듬 첫머리의 `(별칭=모듬, …) 쓰임.`에서 정한 별칭을 `별칭.` 꼴로 낸다. 첫머리가 바른지는
    /// 첫머리 검사가 본다.
    pub fn discover_import_aliases(source:&str)->Vec<String>{
        let Ok((mut lexer,_))=Lexer::with_korean_source_header(source) else {return Vec::new();};
        lexer.tokenize().map(|tokens|Self::import_aliases(&tokens)).unwrap_or_default()
    }
    fn import_aliases(tokens:&[Token])->Vec<String>{
        let mut start=0;
        while matches!(tokens.get(start).map(|token|&token.kind),Some(TokenKind::LParen)) {
            let mut depth=0usize;let mut aliases=Vec::new();let mut end=start;
            while let Some(token)=tokens.get(end) {
                match token.kind {
                    TokenKind::LParen=>depth+=1,
                    TokenKind::RParen=>{depth-=1;if depth==0 {break;}}
                    TokenKind::Ident(_)|TokenKind::Josa(_) if depth==1
                        && matches!(tokens.get(end+1).map(|next|&next.kind),Some(TokenKind::Equals))
                        => aliases.push(format!("{}.",token.raw)),
                    _=>{}
                }
                end+=1;
            }
            match tokens.get(end+1).map(|token|token.raw.as_str()) {
                Some("쓰임")=>return aliases,
                Some("드러냄")=>start=end+3,
                _=>break,
            }
        }
        Vec::new()
    }
    fn scan_schema_header_names(&self)->HashSet<String>{
        let mut names=HashSet::new();let mut depth=0usize;
        if self.source_epoch==SourceEpoch::V25{for index in 0..self.tokens.len(){
            if depth==0&&self.is_vc04_schema_header_at(index){names.insert(self.tokens[index].raw.clone());}
            match self.tokens[index].kind{TokenKind::LBrace=>depth+=1,TokenKind::RBrace=>depth=depth.saturating_sub(1),_=>{}}
        }}names
    }
    fn scan_j1_declared_type_words(&self) -> HashSet<String> {
        let mut names = HashSet::new();
        if !self.j1_executable_type_roles {
            return names;
        }
        let mut depth = 0usize;
        for (index, token) in self.tokens.iter().enumerate() {
            if depth == 0 && matches!(token.kind, TokenKind::Ident(_))
                && self.tokens.get(index..index + 5).is_some_and(|row| {
                    matches!(row[1].kind, TokenKind::Colon)
                        && (row[2].raw == "묶음씨" || matches!(row[2].kind, TokenKind::KwGallaessi))
                        && matches!(row[3].kind, TokenKind::Define)
                        && matches!(row[4].kind, TokenKind::LBrace)
                })
            {
                names.insert(token.raw.clone());
            }
            match token.kind {
                TokenKind::LBrace => depth += 1,
                TokenKind::RBrace => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        names
    }

    fn parse_program_phase(
        &mut self,
        source: String,
        file_path: String,
        resolve_calls: bool,
        module_headers:&ModuleHeaders,
    ) -> Result<CanonProgram, ParseError> {
        let previous = std::mem::replace(&mut self.discovering_module_declarations, !resolve_calls);
        let result = self.parse_program_inner(source, file_path, resolve_calls, module_headers)
            .map_err(|error| self.v1_excluded_syntax_diagnostic(error));
        self.discovering_module_declarations = previous;
        result
    }

    fn parse_program_inner(
        &mut self,
        source: String,
        file_path: String,
        resolve_calls: bool,
        module_headers: &ModuleHeaders,
    ) -> Result<CanonProgram, ParseError> {
        self.source = source.clone();
        self.help_blocks = crate::lexer::Lexer::help_blocks(&source);
        // RD-482: a lone `_` is no name. After `:` it still asks for the type to be worked out.
        if self.source_epoch == SourceEpoch::V25 {
            let lone = self.tokens.iter().enumerate().find(|(index, token)| {
                matches!(&token.kind, TokenKind::Ident(name) if name == "_")
                    && !(*index > 0 && matches!(self.tokens[*index - 1].kind, TokenKind::Colon))
            });
            if let Some((_, token)) = lone {
                return Err(ParseError {
                    span: self.to_ast_span(token.span),
                    message: "E_NAME_UNDERSCORE_ONLY: `_`만으로는 이름이 되지 않습니다. `값`처럼 뜻을 담은 이름을 적으세요. `_값`처럼 밑줄로 시작하는 이름은 됩니다".into(),
                });
            }
        }
        self.definition_help.clear();
        self.root_hide = false;
        self.beat_depth = 0;
        self.body_depth = 0;
        self.in_loop_body = false;
        self.probing_loop_head = false;
        self.power_depth = 0;
        self.chaebi_forbidden_depth = 0;
        self.declared_scopes.clear();
        self.declared_scopes.push(DeclaredNames::default());
        self.declared_type_scopes.clear();
        self.attached_names.clear();
        self.attached_types = attached_names::AttachedTypes::default();
        self.product_definitions.clear();
        self.schema_categories.clear();
        self.schema_header_names.clear();
        self.product_sequence_names.clear();
        self.schema_construction_nodes.clear();
        self.labelled_in_calls.clear();
        self.acting_callables.clear();
        // Grammar lookahead only. Actual category/owner/slot admission happens
        // after the complete program has been parsed, including forward uses.
        self.schema_header_names=self.scan_schema_header_names();
        self.j1_declared_type_words = self.scan_j1_declared_type_words();
        self.program_names = self.scan_program_names();
        self.setup_names = self.scan_setup_names();
        self.hook_depth = 0;
        if !resolve_calls{
            self.schema_header_names.extend(module_headers.schemas.iter().cloned());
            self.schema_header_names.extend(Self::import_aliases(&self.tokens));
            self.setup_names.extend(module_headers.setup_names.iter().cloned());
        }
        if self.source_epoch == SourceEpoch::V25 {
            if let Some(words) = self.tokens.windows(3).find(|words| matches!(words[0].kind, TokenKind::RParen)
                && words[1].raw == "보임" && matches!(words[2].kind, TokenKind::LBrace)) {
                return Err(ParseError {
                    span: self.to_ast_span(words[1].span),
                    message: "E_PROOF_LITERAL_UNSUPPORTED: 증명 `(세움)보임 { … }`은 아직 쓸 수 없습니다. `(근거:(세움)보임~로) 이름:(세움)보임:셈씨 := { … }.`처럼 이름 있는 셈씨로 적으세요".to_string(),
                });
            }
        }
        self.declared_sums=self.scan_sum_definitions();
        if !resolve_calls{for (name,branches) in &module_headers.sums {
            self.declared_sums.entry(name.clone()).or_insert_with(||branches.clone());
        }}
        // 가져온 씨는 원문에 없으므로 이어 붙인 원문에서만 씨 이름을 살핀다.
        self.type_reference_sites = (resolve_calls && self.source_epoch == SourceEpoch::V25
            && self.mode == ParseMode::Strict && self.first_callable_context.is_none()
            && self.public_callable_context.is_none()).then(Vec::new);
        self.sum_definitions.clear();
        self.lifecycle_named_units.clear();
        self.bytes_calls.clear();
        self.vc17_named_calls.clear();
        self.atom_value_occurrences.clear();
        self.retirement_commands.clear();
        self.subject_reference_calls.clear();
        self.manipulation_phase_calls.clear();
        self.declared_type_scopes.push(HashMap::new());
        self.seed_kind_stack.clear();
        self.result_place_owner = None;
        self.result_place_writes.clear();
        self.named_terminal_allowed = false;
        self.value_block_depth = 0;
        self.natural_foreach_ids.clear();
        self.current_item_stack.clear();
        self.registered_forms.clear();
        self.registered_form_candidates.clear();
        self.registered_call_candidates.clear();
        self.authored_call_candidates.clear();
        self.cleanup_sum_calls.clear();
        self.j1_basic_overload_targets.clear();
        self.authored_call_name_spans.clear();
        self.authored_definition_name_spans.clear();
        self.authored_argument_order.clear();
        self.authored_pin_label_spans.clear();
        self.authored_particle_spans.clear();
        self.shadowed_recovery_causes.clear();
        self.authored_advice.clear();
        self.short_promises.clear();
        self.simultaneous.clear();
        self.promise_old.clear();
        self.promise_answers.clear();
        self.after_condition = None;
        self.implicit_j1_numeric_particles.clear();
        self.piecewise_definitions.clear();
        self.static_structure_calls.clear();
        self.static_algebra_calls.clear();
        self.registered_call_spans.clear();
        self.registered_definitions.clear();
        self.rd714_niladic_calls.clear();
        self.discarded_call_candidates.clear();
        self.owner_scope_niladic_forms.clear();
        self.owner_scope_depth = 0;
        self.explicitly_registered_owners.clear();
        let mut items = Vec::new();
        let mut root_stmts = Vec::new();
        let mut top_level_decl = Vec::new();
        let mut authored_jjaim_blocks = Vec::new();
        let mut authored_metadata_blocks = Vec::new();
        let mut checked_structure_source = None;
        while !self.is_at_end() {
            if matches!(self.current().kind, TokenKind::Pragma(_)) {
                return Err(ParseError {
                    span: self.current_span(),
                    message: "길잡이말(#...)은 더 이상 허용하지 않습니다. 설정:/보개:/슬기: 블록을 사용하세요".to_string(),
                });
            }
            if matches!(self.current().kind, TokenKind::BogeaJangmyeonBlock(_)) {
                return Err(ParseError {
                    span: self.current_span(),
                    message: "`보개장면`은 더 이상 허용하지 않습니다. `보개마당`을 사용하세요"
                        .to_string(),
                });
            }
            if let Some(error) = self.legacy_decl_block_error() {
                return Err(error);
            }
            if self.source_epoch == SourceEpoch::V25 && self.peek_legacy_l11_brace_block() {
                return Err(ParseError {
                    span: self.current_span(),
                    message: "E_V25_DEFINITION_MIGRATION_REQUIRED: V25에서는 이전 brace형 L11 선언을 사용할 수 없습니다. `(<항목>=value) 쓰임.` 또는 `(<항목>=value) 드러냄.`처럼 현재 typed directive를 사용하세요".to_string(),
                });
            }
            if matches!(self.current().kind, TokenKind::BogeaMadangBlock(_)) {
                let _ = self.parse_bogae_madang_block_stmt()?;
                continue;
            }
            if self.source_epoch == SourceEpoch::V25 && self.is_profiled_structure_start() {
                if self.pos != 0 {
                    return Err(ParseError {
                        span: self.current_span(),
                        message: "E_STRUCTURE_SYNTAX: 등록 짜임은 한 원문 전체를 차지해야 합니다".into(),
                    });
                }
                let descriptor = self.parse_profiled_structure()?;
                let structure = crate::structure_grid::resolve(&source, &file_path)
                    .ok_or_else(|| ParseError {
                        span: descriptor.source_group_span.unwrap_or(descriptor.span),
                        message: "E_STRUCTURE_SYNTAX: 등록된 차림새 이름을 직접 선택해야 합니다".into(),
                    })??;
                checked_structure_source = Some(structure.canonical_source);
                for (span, text) in structure.output {
                    let expr = Expr {
                        id: self.next_id(),
                        span,
                        kind: ExprKind::Literal(Literal::String(text)),
                        numeric_literal_source: None,
                        source_unary_minus: false,
                        source_group_span: None, required_call: false,
                    };
                    root_stmts.push(Stmt::Show {
                        id: self.next_id(),
                        span,
                        mood: Mood::Imperative,
                        expr,
                    });
                }
                break;
            }
            if matches!(self.current().kind, TokenKind::JjaimBlock(_)) {
                let stmt = self.parse_jjaim_block_stmt()?;
                if let Stmt::MetaBlock { span, .. } = stmt {
                    authored_jjaim_blocks.push(span);
                }
                continue;
            }
            if self.peek_meta_block_kind().is_some() {
                let stmt = self.parse_meta_block_stmt()?;
                // Drawing is executable at the root just as it is in a body.
                // Keep configuration-only metadata out of the statement stream.
                if matches!(&stmt, Stmt::MetaBlock { kind: MetaBlockKind::Bogae, .. }) {
                    root_stmts.push(stmt);
                } else if let Stmt::MetaBlock { span, .. } = stmt {
                    authored_metadata_blocks.push(span);
                }
                continue;
            }
            if let Some(kind) = self.peek_decl_block_kind() {
                let stmt = self.parse_decl_block(kind)?;
                top_level_decl.push(stmt);
                continue;
            }
            if self.source_epoch == SourceEpoch::V25
                && self.find_matching_rparen_after_current_lparen().is_some_and(|end|
                    self.tokens.get(end + 1).is_some_and(|token| token.raw == "두고")) {
                items.push(self.parse_top_level_item().map_err(|error| self.missing_particle_diagnostic(error, &items))?);
            } else if self.is_vc04_schema_start() || self.named_schema_head() {
                items.push(TopLevelItem::SeedDef(self.parse_vc04_schema()?));
            } else if self.is_lifecycle_block_start() || self.is_sum_definition_stmt_start()
                || self.is_sum_match_stmt_start()
                || self.is_root_statement_start() {
                root_stmts.push(self.parse_stmt(false).map_err(|error| self.missing_particle_diagnostic(error, &items))?);
            } else {
                items.push(self.parse_top_level_item().map_err(|error| self.missing_particle_diagnostic(error, &items))?);
            }
        }
        if !top_level_decl.is_empty() {
            self.inject_top_level_decl_blocks(&mut items, top_level_decl)?;
        }
        if let Some(help) = self.help_blocks.iter()
            .find(|help| !self.definition_help.values().any(|owned| owned.span == help.span)) {
            return Err(ParseError { span: help.span, message: crate::help_block::PLACE.into() });
        }
        let mut program = CanonProgram {
            id: self.next_id(),
            source_epoch: self.source_epoch,
            items,
            root_stmts,
            origin: OriginMap {
                has_work_end_request: self.source_epoch == SourceEpoch::V25
                    && self.tokens.windows(2).any(|pair| Self::token_text_is(&pair[0].kind, "작품끝내기")
                        && matches!(pair[1].kind, TokenKind::Dot)),
                registered_public_sites: Vec::new(),
                lexical_names: None,
                unknown_type_name: None,
                piecewise_definitions: self.piecewise_definitions.clone(),
                file_path,
                source,
                authored_jjaim_blocks,
                authored_metadata_blocks,
                definition_help: self.definition_help.clone(),
                checked_structure_source,
                node_spans: std::collections::HashMap::new(),
                registered_sum_pin_order:None,
                registered_call_candidates: HashMap::new(),
                authored_call_candidates: HashMap::new(),
            j1_basic_overload_targets: HashMap::new(),
            authored_call_name_spans: HashMap::new(),
            authored_definition_name_spans: HashMap::new(),
            authored_argument_order: HashMap::new(),
            authored_pin_label_spans: HashMap::new(),
            authored_particle_spans: HashMap::new(),
            shadowed_recovery_causes: Vec::new(),
            authored_advice: Vec::new(),
            short_promises: std::collections::HashMap::new(),
            simultaneous: std::collections::HashSet::new(),
            promise_old: Default::default(),
            promise_answers: Default::default(),
                static_structure_calls: HashMap::new(),
                static_algebra_calls: HashMap::new(),
                bytes_calls: HashMap::new(),
            vc17_named_calls: HashMap::new(),
                atom_value_occurrences: self.atom_value_occurrences.clone(),
                logic_callable_calls:HashMap::new(),
                retirement_commands: HashMap::new(),
                subject_reference_calls: HashMap::new(),
                manipulation_phase_calls: HashMap::new(),
            },
        };
        // Registered bodies are appended below and were checked in their own source.
        let authored_item_count = program.items.len();
        if let Some(context) = &self.first_callable_context {
            crate::canonicalizer::bind_first_callable_registered_program(&mut program, context)?;
        }
        program.origin.authored_call_name_spans = self.authored_call_name_spans.clone();
        program.origin.authored_definition_name_spans = self.authored_definition_name_spans.clone();
        program.origin.authored_pin_label_spans = self.authored_pin_label_spans.clone();
        program.origin.authored_particle_spans = self.authored_particle_spans.clone();
        program.origin.shadowed_recovery_causes = self.shadowed_recovery_causes.clone();
        program.origin.authored_advice = self.authored_advice.clone();
        program.origin.short_promises = self.short_promises.clone();
        program.origin.simultaneous = self.simultaneous.clone();
        program.origin.promise_old = self.promise_old.clone();
        program.origin.promise_answers = self.promise_answers.clone();
        if let Some(context)=&self.public_callable_context {
            crate::canonicalizer::bind_public_callable_registered_program(&mut program,context,self.public_callable_module)?;
        }
        self.validate_seed_name_conflicts(&program)?;
        self.bind_registered_forms(&program)?;
        if self.j1_executable_type_roles {
            crate::canonicalizer::resolve_j1_type_roles(&mut program)?;
        }
        crate::ordinary_callable::validate_ordinary_callable_admission(&program).map_err(
            |failure| ParseError {
                span: Span::new(failure.span_start, failure.span_end),
                message: failure.diagnostic_message(),
            },
        )?;
        if resolve_calls {
            self.apply_default_args(&mut program)?;
        }
        program.origin.registered_call_candidates = self.registered_call_candidates.clone();
        program.origin.authored_call_candidates = self.authored_call_candidates.clone();
        program.origin.j1_basic_overload_targets = self.j1_basic_overload_targets.clone();
        program.origin.authored_argument_order = self.authored_argument_order.clone();
        program.origin.static_structure_calls = self.static_structure_calls.clone();
        program.origin.static_algebra_calls = self.static_algebra_calls.clone();
        program.origin.bytes_calls = self.bytes_calls.clone();
        program.origin.vc17_named_calls = self.vc17_named_calls.clone();
        program.origin.retirement_commands = self.retirement_commands.clone();
        program.origin.subject_reference_calls = self.subject_reference_calls.clone();
        program.origin.manipulation_phase_calls = self.manipulation_phase_calls.clone();
        if resolve_calls {crate::vc04_semantics::validate(&mut program)?;}
        program
            .origin
            .node_spans
            .extend(self.registered_call_spans.clone());
        self.validate_units(&program)?;
        validate_record_field_accesses(&program)?;
        if resolve_calls && program.source_epoch == SourceEpoch::V25 {
            let names=crate::name_resolution::resolve(&program,&self.tokens);
            for &(id, span) in &self.cleanup_sum_calls {
                if !names.is_builtin_sum(id) {
                    return Err(ParseError {
                        span,
                        message: "E_WORK_END_CLEANUP_ONLY: 마무리에서 합계는 기본 셈씨를 가리킬 때만 쓸 수 있습니다. 같은 이름의 정의나 지역 값을 확인하세요.".into(),
                    });
                }
            }
            if let Some((span,message))=names.first_admission_error() {
                return Err(ParseError { span,message:message.into() });
            }
            program.origin.unknown_type_name = self.type_reference_sites.take()
                .and_then(|sites| crate::type_names::first_unknown(&program, self.sum_definitions.keys(), &sites))
                .map(|(span, name)| (span, crate::type_names::unknown_message(&name, self.j1_executable_type_roles)));
            self.validate_closed_sum_results(&program)?;
            self.validate_result_terminals(&program, &names, authored_item_count)?;
            crate::recursion_contract::validate(&program)?;
            program.origin.lexical_names=Some(names);
        }
        Ok(program)
    }
    /// 방금 읽은 `}`와 다음 낱말 사이에 놓인 도움말.
    fn help_after_body(&self) -> Option<crate::help_block::HelpBlock> {
        let (from, to) = (self.previous_span().end, self.current_span().start);
        self.help_blocks.iter().find(|help| help.span.start >= from && help.span.end <= to).cloned()
    }
    fn enter_scope(&mut self) {
        self.declared_scopes.push(DeclaredNames::default());
        self.declared_type_scopes.push(HashMap::new());
    }
    fn exit_scope(&mut self) {
        self.declared_scopes.pop();
        self.declared_type_scopes.pop();
    }
    fn declare_name(&mut self, name: &str) {
        if let Some(scope) = self.declared_scopes.last_mut() {
            scope.explicit.insert(name.to_string());
        }
    }
    fn declare_typed_name(&mut self, name: &str, type_ref: &TypeRef) {
        self.declare_name(name);
        if let Some(scope) = self.declared_type_scopes.last_mut() {
            scope.insert(name.to_string(), type_ref.clone());
        }
    }
    fn declared_type(&self, name: &str) -> Option<TypeRef> {
        self.declared_type_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
    }
    fn is_declared(&self, name: &str) -> bool {
        self.declared_scopes
            .iter()
            .rev()
            .any(|scope| scope.explicit.contains(name))
    }
    fn pattern_name_is_bound(&self, name: &str) -> bool {
        self.declared_scopes.iter().rev().any(|scope|
            scope.explicit.contains(name)||scope.ordinary.contains(name))
            // 훅과 정의의 몸은 뒤에 적은 맨 바깥 `채비`의 이름도 안다.
            || (self.runs_after_reading() && self.setup_names.contains(name))
    }

    fn j1_probe_value_name<'name>(&self, name: &'name str) -> &'name str {
        let Some(start) = self.j1_probe_scope_start else { return name };
        let (pronoun, _) = crate::dialect::j1_role_term("그것")
            .expect("the J1 probe result term is registered in the dialect table");
        // A new probe shadows exterior names. An explicit binder inside that
        // probe can in turn shadow the implicit result, just as in ordinary scope.
        if name == pronoun && !self.declared_scopes[start..].iter().any(|scope|
            scope.explicit.contains(name) || scope.ordinary.contains(name)) {
            "그것"
        } else {
            name
        }
    }
    fn in_imja_seed_body(&self) -> bool {
        self.seed_kind_stack
            .last()
            .is_some_and(|kind| matches!(kind, SeedKind::Named(name) if name == "임자"))
    }
    fn ensure_root_declared_for_write(&self, target: &Expr) -> Result<(), ParseError> {
        let ExprKind::Var(name) = &target.kind else {
            return Ok(());
        };
        if self.result_place_owner.as_ref().is_some_and(|owner| owner.generated_call_forms.contains(name))
            && !self.pattern_name_is_bound(name)
        {
            return Err(ParseError {
                span: target.span,
                message: format!(
                    "E_RESULTPLACE_CALL_FORM_FORBIDDEN: 결과 자리에는 생성 호출 꼴을 쓸 수 없습니다 ('{}')",
                    name
                ),
            });
        }
        if !self.root_hide || self.is_declared(name) {
            return Ok(());
        }
        Err(ParseError {
            span: target.span,
            message: format!("채비에 선언되지 않은 전역 쓰기: {}", name),
        })
    }
    fn parse_top_level_item(&mut self) -> Result<TopLevelItem, ParseError> {
        Ok(TopLevelItem::SeedDef(self.parse_seed_def()?))
    }

    /// Keep the established callable grammar authoritative for callable
    /// headers, while admitting the current root-program statement forms.
    /// In particular, `name <- value.` and the V25 short Definition form
    /// `name := literal.` must not be reinterpreted as seed definitions merely
    /// because they appear before any callable.
    fn current(&self) -> &Token {
        &self.tokens[self.pos]
    }
    fn advance(&mut self) -> Token {
        if !self.is_at_end() {
            self.pos += 1;
        }
        self.tokens[self.pos - 1].clone()
    }
    fn is_at_end(&self) -> bool {
        matches!(self.current().kind, TokenKind::Eof)
    }
    fn check(&self, k: &TokenKind) -> bool {
        std::mem::discriminant(&self.current().kind) == std::mem::discriminant(k)
    }
    fn check_ident(&self) -> bool {
        matches!(
            self.current().kind,
            TokenKind::Ident(_) | TokenKind::Josa(_)
        )
    }
    fn peek_is_colon(&self) -> bool {
        self.tokens
            .get(self.pos + 1)
            .map(|t| matches!(t.kind, TokenKind::Colon))
            .unwrap_or(false)
    }
    fn peek_is_equals(&self) -> bool {
        self.tokens
            .get(self.pos + 1)
            .map(|t| matches!(t.kind, TokenKind::Equals))
            .unwrap_or(false)
    }
    fn peek_legacy_l11_brace_block(&self) -> bool {
        self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::LBrace))
            && ["쓰임", "드러냄", "공개"]
                .iter()
                .any(|name| Self::token_text_is(&self.current().kind, name))
    }
    fn peek_kind_n_is(&self, n: usize, f: impl FnOnce(&TokenKind) -> bool) -> bool {
        self.tokens
            .get(self.pos + n)
            .map(|token| f(&token.kind))
            .unwrap_or(false)
    }
    fn check_adjacent_kw_haeseo(&self, end: usize) -> bool {
        self.check(&TokenKind::KwHaeseo) && self.current().span.start == end
    }
    fn check_adjacent_in(&self, end: usize) -> bool {
        matches!(&self.current().kind, TokenKind::Ident(name) if name == "인")
            && self.current().span.start == end
    }

    /// With the parser on the `인` after `( … )`: is it one that marks a call
    /// with labelled arguments, `(물=3)인 두배`? A value that `채우기`, `풀기`
    /// or `살피기` takes, as in `(x=3)인 식 풀기`, is not a callable.
    fn at_labelled_call_in(&self) -> bool {
        let takes_value = |token: &Token| ["채우기", "풀기", "살피기"].iter().any(|name| Self::token_text_is(&token.kind, name));
        let mut last = self.pos + 1;
        if self.source_epoch != SourceEpoch::V25
            || !self.tokens.get(last).is_some_and(|token| matches!(token.kind, TokenKind::Ident(_)) && !takes_value(token))
        {
            return false;
        }
        while let Some([dot, field]) = self.tokens.get(last + 1..last + 3) {
            if !matches!(dot.kind, TokenKind::Dot) || dot.span.start != self.tokens[last].span.end
                || field.span.start != dot.span.end || !matches!(field.kind, TokenKind::Ident(_) | TokenKind::Josa(_))
            {
                break;
            }
            last += 2;
        }
        !self.tokens.get(last + 1).is_some_and(|next| takes_value(next)
            || (matches!(next.kind, TokenKind::LBracket) && next.span.start == self.tokens[last].span.end))
    }

    fn consume_right_arrow(&mut self) -> bool {
        if matches!(self.current().kind, TokenKind::RightArrow) {
            self.advance();
            return true;
        }
        false
    }

    fn consume_arrow(&mut self) -> bool {
        if matches!(self.current().kind, TokenKind::Arrow) {
            self.advance();
            return true;
        }
        if matches!(self.current().kind, TokenKind::Lt) {
            if let Some(next) = self.tokens.get(self.pos + 1) {
                if matches!(next.kind, TokenKind::Minus) {
                    self.advance();
                    self.advance();
                    return true;
                }
            }
        }
        false
    }

    fn indexed_root(mut expr: &Expr) -> &Expr {
        loop {
            match &expr.kind {
                ExprKind::Call {func,args} if func == "차림.값" && args.len() == 2 => expr = &args[0].expr,
                ExprKind::MultiAxisSelection(value) => expr = &value.target,
                ExprKind::FieldAccess { target, .. } | ExprKind::SelectionPlace { target, .. } => expr = target,
                _ => return expr,
            }
        }
    }

    fn build_mutate_stmt_from_assignment(
        &mut self,
        stmt_start: Span,
        target: Expr,
        value: Expr,
        mood: Mood,
        deferred: bool,
        deferred_span: Option<Span>,
        keep_on_failure: Option<Span>,
        right_arrow: bool,
    ) -> Result<Stmt, ParseError> {
        if let Some(span) = keep_on_failure {
            let valid_target = matches!(&target.kind, ExprKind::Var(name) if self.pattern_name_is_bound(name));
            if !valid_target || deferred {
                return Err(Self::conditional_rebinding_error(span));
            }
        }
        if let ExprKind::MultiAxisSelection(selection) = &target.kind {
            let root = Self::indexed_root(&selection.target);
            if !matches!(root.kind, ExprKind::Var(_)) {
                return Err(ParseError {span:root.span,message:"E_TENSOR_TEMPORARY_UPDATE: 임시 텐서에는 다시결속할 수 없습니다".into()});
            }
            self.ensure_root_declared_for_write(root)?;
            if let [TensorAxisSelector::Index(index)] = selection.selectors.as_slice() {
                return Ok(Stmt::Mutate {id:self.next_id(),span:stmt_start.merge(&self.previous_span()),mood,
                    target:Expr::new(self.next_id(),target.span,ExprKind::SelectionPlace {
                        target:selection.target.clone(),index:index.clone(),
                    }),value,deferred,deferred_span,keep_on_failure,right_arrow});
            }
            let mut selection = selection.clone();
            selection.writable = true;
            return Ok(Stmt::Mutate {id:self.next_id(),span:stmt_start.merge(&self.previous_span()),mood,
                target:Expr::new(self.next_id(),target.span,ExprKind::MultiAxisSelection(selection)),value,deferred,deferred_span,keep_on_failure,right_arrow});
        }
        if let ExprKind::Call { func, args } = &target.kind {
            if func == "차림.값" && args.len() == 2 {
                let target_expr = args[0].expr.clone();
                let index_expr = args[1].expr.clone();
                let root = Self::indexed_root(&target_expr);
                if !matches!(root.kind, ExprKind::Var(_)) {
                    return Err(ParseError {
                        span: root.span,
                        message: "차림 인덱스 대입 대상은 이름만 허용됩니다".to_string(),
                    });
                }
                self.ensure_root_declared_for_write(root)?;
                return Ok(Stmt::Mutate {
                    id: self.next_id(),
                    span: stmt_start.merge(&self.previous_span()),
                    mood,
                    target: Expr::new(
                        self.next_id(),
                        target.span,
                        ExprKind::SelectionPlace {
                            target: Box::new(target_expr),
                            index: Box::new(index_expr),
                        },
                    ),
                    value,
                    deferred,
                    deferred_span,
                    keep_on_failure,
                    right_arrow,
                });
            }
        }
        if !self.is_simple_target(&target) {
            return Err(ParseError {
                span: target.span,
                message: "E_PARSE_EXPECTED_TARGET: 대입 대상은 이름 또는 기존 허용 경로여야 합니다"
                    .to_string(),
            });
        }
        if let ExprKind::FieldAccess { target: base, .. } = &target.kind {
            if self.source_epoch != SourceEpoch::V25 || right_arrow || deferred
                || keep_on_failure.is_some() || !self.is_simple_target(base)
            {
                return Err(ParseError {
                    span: target.span,
                    message: "E_PARSE_EXPECTED_TARGET: 묶음 이름 뒤에 칸 하나만 적고 <-로 바꾸세요".into(),
                });
            }
            self.ensure_root_declared_for_write(Self::indexed_root(base))?;
        } else {
            self.ensure_root_declared_for_write(&target)?;
        }
        if !deferred && self.is_owned_result_place(&target) {
            self.result_place_writes.insert(target.id);
        }
        Ok(Stmt::Mutate {
            id: self.next_id(),
            span: stmt_start.merge(&self.previous_span()),
            mood,
            target,
            value,
            deferred,
            deferred_span,
            keep_on_failure,
            right_arrow,
        })
    }

    fn is_owned_result_place(&self, target: &Expr) -> bool {
        let ExprKind::Var(name) = &target.kind else { return false; };
        self.result_place_owner.as_ref().is_some_and(|owner| {
            &owner.canonical_name == name && self.declared_scopes[owner.scope_depth..].iter().all(|scope| {
                !scope.explicit.contains(name) && !scope.ordinary.contains(name)
            })
        })
    }

    fn build_result_flow_destination(&mut self, destination: Expr) -> Result<Expr, ParseError> {
        if self.is_owned_result_place(&destination) {
            self.result_place_writes.insert(destination.id);
            return Ok(destination);
        }
        if let ExprKind::MultiAxisSelection(selection) = &destination.kind {
            if !matches!(selection.target.kind, ExprKind::Var(_)) {
                return Err(ParseError {span:selection.target.span,message:"E_RESULT_FLOW_ROOT_REQUIRED: 결과흐름의 텐서 root는 이름이어야 합니다".into()});
            }
            self.ensure_root_declared_for_write(&selection.target)?;
            if let [TensorAxisSelector::Index(index)] = selection.selectors.as_slice() {
                return Ok(Expr::new(self.next_id(),destination.span,ExprKind::SelectionPlace {
                    target:selection.target.clone(),index:index.clone(),
                }));
            }
            let mut selection = selection.clone();
            selection.writable = true;
            return Ok(Expr::new(self.next_id(),destination.span,ExprKind::MultiAxisSelection(selection)));
        }
        if let ExprKind::Call { func, args } = &destination.kind {
            if func == "차림.값" && args.len() == 2 {
                let target = args[0].expr.clone();
                let index = args[1].expr.clone();
                if !matches!(target.kind, ExprKind::Var(_)) {
                    return Err(ParseError {
                        span: target.span,
                        message:
                            "E_RESULT_FLOW_ROOT_REQUIRED: `->` 대상 차림의 root는 이름이어야 합니다"
                                .to_string(),
                    });
                }
                self.ensure_root_declared_for_write(&target)?;
                return Ok(Expr::new(
                    self.next_id(),
                    destination.span,
                    ExprKind::SelectionPlace {
                        target: Box::new(target),
                        index: Box::new(index),
                    },
                ));
            }
        }
        Err(ParseError {
            span: destination.span,
            message: "E_RESULT_FLOW_DESTINATION_PLACE_REQUIRED: `->`의 대상은 indexed writable SelectionPlace여야 합니다".to_string(),
        })
    }

    fn inject_top_level_decl_blocks(
        &mut self,
        items: &mut Vec<TopLevelItem>,
        mut decls: Vec<Stmt>,
    ) -> Result<(), ParseError> {
        let mut target_idx: Option<usize> = None;
        for (idx, item) in items.iter_mut().enumerate() {
            let TopLevelItem::SeedDef(seed) = item;
            if matches!(seed.seed_kind, SeedKind::Umjikssi)
                && (seed.canonical_name == "매마디" || seed.canonical_name == "매틱")
            {
                target_idx = Some(idx);
                break;
            }
        }
        if let Some(idx) = target_idx {
            let TopLevelItem::SeedDef(seed) = &mut items[idx];
            if let Some(body) = seed.body.as_mut() {
                if let Some(first) = decls.first() {
                    let first_span = Self::stmt_span(first);
                    body.span = body.span.merge(&first_span);
                }
                let mut new_stmts = Vec::with_capacity(decls.len() + body.stmts.len());
                new_stmts.append(&mut decls);
                new_stmts.append(&mut body.stmts);
                body.stmts = new_stmts;
            } else {
                let span = decls
                    .first()
                    .map(|stmt| Self::stmt_span(stmt))
                    .unwrap_or_else(|| Span::new(0, 0));
                seed.body = Some(Body {
                    id: self.next_id(),
                    span,
                    stmts: decls,
                });
            }
            return Ok(());
        }

        let span = decls
            .first()
            .map(|stmt| Self::stmt_span(stmt))
            .unwrap_or_else(|| Span::new(0, 0));
        let body = Body {
            id: self.next_id(),
            span,
            stmts: decls,
        };
        let seed = SeedDef {
            type_params: Vec::new(),
            proof_header: None,
            recursion_contract: None,
            id: self.next_id(),
            span,
            canonical_name: "매마디".to_string(),
            alternate_forms: Vec::new(),
            seed_kind: SeedKind::Umjikssi,
            params: Vec::new(),
            result_type: None,
            body: Some(body),
            modifiers: Vec::new(),
        };
        items.push(TopLevelItem::SeedDef(seed));
        Ok(())
    }

    fn stmt_span(stmt: &Stmt) -> Span {
        match stmt {
            Stmt::SumDefinition { span, .. }
            | Stmt::SumMatch { span, .. }
            | Stmt::DeclBlock { span, .. }
            | Stmt::Definition { span, .. }
            | Stmt::DerivedBinding { span, .. }
            | Stmt::Mutate { span, .. }
            | Stmt::ResultFlow { span, .. }
            | Stmt::Expr { span, .. }
            | Stmt::Receive { span, .. }
            | Stmt::Send { span, .. }
            | Stmt::Show { span, .. }
            | Stmt::Inspect { span, .. }
            | Stmt::PublicObservation { span, .. }
            | Stmt::Return { span, .. }
            | Stmt::If { span, .. }
            | Stmt::Try { span, .. }
            | Stmt::Choose { span, .. }
            | Stmt::Repeat { span, .. }
            | Stmt::While { span, .. }
            | Stmt::ForEach { span, .. }
            | Stmt::Quantifier { span, .. }
            | Stmt::Finish { span, .. } | Stmt::Break { span, .. }
            | Stmt::ContinueLoop { span, .. }
            | Stmt::Contract { span, .. }
            | Stmt::Guard { span, .. }
            | Stmt::RequiredBlock { span, .. } | Stmt::BeatBlock { span, .. } | Stmt::LifecycleBlock { span, .. }
            | Stmt::Hook { span, .. }
            | Stmt::HookWhenBecomes { span, .. }
            | Stmt::HookWhile { span, .. }
            | Stmt::MetaBlock { span, .. }
            | Stmt::Pragma { span, .. } => *span,
        }
    }

    fn consume_compound_update(&mut self) -> Option<&'static str> {
        match self.current().kind {
            TokenKind::PlusArrow => {
                self.advance();
                Some("+")
            }
            TokenKind::MinusArrow => {
                self.advance();
                Some("-")
            }
            _ => None,
        }
    }

    fn is_simple_target(&self, expr: &Expr) -> bool {
        matches!(Self::indexed_root(expr).kind, ExprKind::Var(_))
    }
    fn expect(&mut self, k: &TokenKind, m: &str) -> Result<Token, ParseError> {
        if self.check(k) {
            Ok(self.advance())
        } else {
            Err(self.error(m))
        }
    }
    fn expect_ident(&mut self, m: &str) -> Result<Token, ParseError> {
        if matches!(
            self.current().kind,
            TokenKind::Ident(_) | TokenKind::Josa(_)
        ) {
            let token = self.advance();
            self.validate_ident_token(&token)?;
            Ok(token)
        } else {
            Err(self.error(m))
        }
    }

    fn validate_ident_token(&self, token: &Token) -> Result<(), ParseError> {
        self.validate_ident_token_allow_reserved(token, &[])
    }

    fn validate_call_name_segment(
        &self,
        token: &Token,
        current_name: Option<&str>,
    ) -> Result<(), ParseError> {
        let name = match &token.kind {
            TokenKind::Ident(name) | TokenKind::Josa(name) => name.as_str(),
            _ => return Ok(()),
        };
        if name == "상태" && matches!(current_name, Some("격자게임상태" | "격자게임세션")) {
            return Ok(());
        }
        if self.source_epoch == SourceEpoch::PreV25 && current_name.is_none() && name == "쓸감" {
            return self.validate_ident_token_allow_reserved(token, &["쓸감"]);
        }
        self.validate_ident_token(token)
    }

    fn validate_ident_token_allow_reserved(
        &self,
        token: &Token,
        allowed_reserved: &[&str],
    ) -> Result<(), ParseError> {
        let name = match &token.kind {
            TokenKind::Ident(name) | TokenKind::Josa(name) => name.as_str(),
            _ => return Ok(()),
        };
        // V25 has no global ban on ordinary words such as `상태` or `입력`
        // (SSOT v25.169.0 15.5). Only a word that owns a role in the grammar is
        // refused, by the productions and the reserved list below.
        let retired_word = (self.source_epoch != SourceEpoch::V25)
            .then(|| term_map::find_fatal_term(name))
            .flatten();
        if let Some(entry) = retired_word {
            return Err(ParseError {
                span: self.to_ast_span(token.span),
                message: format!(
                    "TERM-LINT-01: 치명 금지어 '{}'({})는 사용할 수 없습니다. 정본 '{}'{particle} 사용하세요",
                    entry.input, entry.code, entry.canonical,
                    particle = crate::name_particle(&entry.canonical, "를")
                ),
            });
        }
        if term_map::is_josa_only(name) {
            return Err(ParseError {
                span: self.to_ast_span(token.span),
                message: format!(
                    "NAME-LINT-01: '{}' 같은 조사는 낱말 뒤에 붙이는 말이라 혼자서는 이름이 되지 않습니다. 다른 이름을 쓰세요.",
                    name
                ),
            });
        }
        let reserved = if self.source_epoch == SourceEpoch::V25 {
            term_map::is_v25_reserved_word(name)
        } else {
            term_map::is_reserved_word(name)
        };
        if reserved && !allowed_reserved.iter().any(|allowed| *allowed == name)
        {
            return Err(ParseError {
                span: self.to_ast_span(token.span),
                message: {
                    let span = self.to_ast_span(token.span);
                    let spelling = self.source.get(span.start..span.end).unwrap_or(name);
                    let dialect = crate::dialect::DialectConfig::from_source(&self.source);
                    if spelling != name && dialect.canonicalize_keyword(spelling) == Some(name) {
                        format!("NAME-LINT-01: '{}' 표기는 예약어 '{}'의 별칭입니다. 식별자로 사용할 수 없습니다", spelling, name)
                    } else {
                        format!("NAME-LINT-01: 예약어 '{}'{particle} 식별자로 사용할 수 없습니다", name,
                            particle = crate::name_particle(&name, "는"))
                    }
                },
            });
        }
        if !is_valid_prime_derivative_ident(name) {
            return Err(ParseError {
                span: self.to_ast_span(token.span),
                message: format!(
                    "NAME-LINT-02: prime 미분 표기는 식별자 끝의 1~2개 `'`만 허용합니다: {}",
                    name
                ),
            });
        }
        Ok(())
    }

    fn require_historical_regex_mode(&self, span: Span) -> Result<(), ParseError> {
        if self.source_epoch == SourceEpoch::V25 && self.mode != ParseMode::HistoricalMigrationEvidence {
            return Err(ParseError {
                span,
                message: "E_REGEX_MIGRATION_REQUIRED: 이 정규식 표기는 판본을 지정한 이관 원문에서만 쓸 수 있습니다".into(),
            });
        }
        Ok(())
    }

    fn parse_call_name(&mut self) -> Result<Option<(String, Span)>, ParseError> {
        // RD-542/543 exact source phrases share the registered definitions.
        if self.source_epoch == SourceEpoch::V25 {
            let at = self.pos;
            let mut matches = crate::stdlib::vc17::COURSE_CALL_TAILS.iter().filter_map(|(phrase, _)| {
                let (first, second) = phrase.split_once(' ')?;
                let head = self.tokens.get(at)?;
                let next = self.tokens.get(at + 1)?;
                if head.raw == first && next.raw == second {
                    return Some((*phrase, 2));
                }
                // A lexer-split particle is part of the exact first word only
                // when both tokens are adjacent in the authored source.
                let tail = self.tokens.get(at + 2)?;
                (head.span.end == next.span.start && !head.raw.is_empty()
                    && first.strip_prefix(head.raw.as_str()) == Some(next.raw.as_str())
                    && tail.raw == second).then_some((*phrase, 3))
            });
            if let Some((phrase, count)) = matches.next() {
                if matches.next().is_some() {
                    return Err(self.error("E_VC17_ADMISSION: 문장형 호출이 하나로 해소되지 않았습니다"));
                }
                let start = self.to_ast_span(self.tokens[at].span);
                let end = self.to_ast_span(self.tokens[at + count - 1].span);
                self.pos += count;
                return Ok(Some((phrase.into(), start.merge(&end))));
            }
        }
        if self.mathematical_condition && self.current().raw == "이고" {
            return Ok(None);
        }
        // A particle following a grouped value belongs to the argument,
        // not to a callable-name segment. A J1 particle candidate is still
        // an identifier here, before the suffix parser binds its owner.
        if matches!(self.current().kind, TokenKind::Josa(_))
            || (self.pos > 0 && matches!(self.tokens[self.pos - 1].kind, TokenKind::RParen)
                && self.implicit_j1_numeric_particle())
        {
            return Ok(None);
        }
        if !self.check_ident() {
            return Ok(None);
        }
        // A parenthesized receiver followed by the default operator is
        // grouping, even where an identifier could otherwise name a call.
        if self.at_absence_default() {
            return Ok(None);
        }
        if self.should_skip_logical_call_name() {
            return Ok(None);
        }
        if self.should_skip_decl_control_call_name() {
            return Ok(None);
        }
        let first = if self.check_ident() {
            let token = self.advance();
            self.validate_call_name_segment(&token, None)?;
            token
        } else {
            return Err(self.error("함수"));
        };
        let mut name = first.name().to_owned();
        let mut authored = first.raw.clone();
        let mut span = self.to_ast_span(first.span);
        let mut end = first.span.end;
        while self.check(&TokenKind::Dot) {
            let dot = self.current();
            if dot.span.start != end {
                break;
            }
            let next = match self.tokens.get(self.pos + 1) {
                Some(token) if matches!(token.kind, TokenKind::Ident(_) | TokenKind::Josa(_)) => {
                    token
                }
                _ => break,
            };
            if next.span.start != dot.span.end {
                break;
            }
            self.advance();
            let next = if matches!(
                self.current().kind,
                TokenKind::Ident(_) | TokenKind::Josa(_)
            ) {
                let token = self.advance();
                self.validate_call_name_segment(&token, Some(&name))?;
                token
            } else {
                return Err(self.error("함수"));
            };
            name.push('.');
            name.push_str(next.name());
            authored.push('.');
            authored.push_str(&next.raw);
            span = span.merge(&self.to_ast_span(next.span));
            end = next.span.end;
        }
        if name != authored
            && (self.registered_forms.contains_key(&name)
                || self.registered_form_candidates.contains_key(&name))
        {
            return Err(ParseError {
                span,
                message: "E_REGISTERED_FORM_REQUIRED: 등록된 호출 표면의 정확한 철자가 필요합니다".into(),
            });
        }
        if matches!(
            name.as_str(),
            crate::stdlib::builtin_registry::정규맞추기
                | crate::stdlib::builtin_registry::정규찾기
                | crate::stdlib::builtin_registry::정규바꾸기
                | crate::stdlib::builtin_registry::정규나누기
                | crate::stdlib::builtin_registry::정규캡처하기
                | crate::stdlib::builtin_registry::정규이름캡처하기
        ) {
            self.require_historical_regex_mode(span)?;
        }
        if self.source_epoch == SourceEpoch::V25
            && self.mode != ParseMode::HistoricalMigrationEvidence
            // A qualified spelling in an unlinked module may belong to a
            // declared import. The linked executable is parsed again.
            && !self.discovering_module_declarations
            && crate::stdlib::is_deferred_v1_solver(&name)
        {
            return Err(ParseError {
                span,
                message: format!(
                    "{}: {}",
                    crate::stdlib::V1_SOLVER_UNSUPPORTED_CODE,
                    crate::stdlib::V1_SOLVER_UNSUPPORTED_MESSAGE,
                ),
            });
        }
        if self.source_epoch == SourceEpoch::V25 && self.mode != ParseMode::HistoricalMigrationEvidence
            && name == "모음"
        {
            return Err(ParseError {
                span,
                message: "E_SET_LITERAL_SURFACE: 모음은 이름에 먼저 담으세요. 예: `수들 := 모음{3, 1}.` 되풀이에는 `(값) 수들에 대해 { 값 보여주기. }.`처럼 이름을 쓰세요.".to_owned(),
            });
        }
        if self.source_epoch == SourceEpoch::V25 && self.mode != ParseMode::HistoricalMigrationEvidence
            && name == "찾기?"
        {
            return Err(ParseError {
                span,
                message: "E_LOOKUP_MIGRATION_REQUIRED: 현행 안전 조회에는 찾기를 사용하세요. 찾기?는 판본을 지정한 이관 원문에서만 씁니다".into(),
            });
        }
        Ok(Some((name, span)))
    }
    fn is_j1_term_at_cursor(&self, role: &str) -> bool {
        self.j1_executable_type_roles && matches!(self.current().kind, TokenKind::Ident(_))
            && crate::dialect::j1_role_term(role).is_some_and(|(surface, _)| self.current().raw == surface)
    }

    fn should_skip_logical_call_name(&self) -> bool {
        let (TokenKind::Ident(name) | TokenKind::Josa(name)) = &self.current().kind else {
            return false;
        };
        if name != "그리고" && name != "또는"
            && !self.is_j1_term_at_cursor("그리고") && !self.is_j1_term_at_cursor("또는")
        {
            return false;
        }
        self.peek_starts_expr()
    }

    fn should_skip_decl_control_call_name(&self) -> bool {
        let (TokenKind::Ident(name) | TokenKind::Josa(name)) = &self.current().kind else {
            return false;
        };
        if name != "매김" && name != "조건" {
            return false;
        }
        if self
            .tokens
            .get(self.pos + 1)
            .map(|token| matches!(token.kind, TokenKind::LBrace))
            .unwrap_or(false)
        {
            return true;
        }
        self.tokens
            .get(self.pos + 1)
            .map(|token| matches!(token.kind, TokenKind::Colon))
            .unwrap_or(false)
            && self
                .tokens
                .get(self.pos + 2)
                .map(|token| matches!(token.kind, TokenKind::LBrace))
                .unwrap_or(false)
    }
    fn peek_starts_expr(&self) -> bool {
        self.tokens
            .get(self.pos + 1)
            .map(|token| self.token_starts_expr(&token.kind))
            .unwrap_or(false)
    }
    fn token_starts_expr(&self, kind: &TokenKind) -> bool {
        matches!(
            kind,
            TokenKind::Integer(_)
                | TokenKind::Float(_)
                | TokenKind::StringLit(_)
                | TokenKind::BytesLit(_)
                | TokenKind::Atom(_)
                | TokenKind::Variable(_)
                | TokenKind::Nuance(_)
                | TokenKind::BranchRole(_)
                | TokenKind::TemplateBlock(_)
                | TokenKind::FormulaBlock(_)
                | TokenKind::Ident(_)
                | TokenKind::Josa(_)
                | TokenKind::At
                | TokenKind::Plus
                | TokenKind::Minus
                | TokenKind::ExactSqrt
                | TokenKind::LParen
                | TokenKind::LBrace
                | TokenKind::LBracket
        )
    }
    fn current_span(&self) -> Span {
        Span {
            start: self.current().span.start,
            end: self.current().span.end,
        }
    }
    fn previous_span(&self) -> Span {
        let s = self.tokens[self.pos - 1].span;
        Span {
            start: s.start,
            end: s.end,
        }
    }
    fn to_ast_span(&self, s: crate::lexer::Span) -> Span {
        Span {
            start: s.start,
            end: s.end,
        }
    }
    fn error(&self, m: &str) -> ParseError {
        let message = if self.source_epoch == SourceEpoch::V25 && m == ")"
            && self.check(&TokenKind::TypeArrow)
            && self.pos >= 4 && self.tokens[self.pos-4].kind == TokenKind::LParen
            && self.tokens[self.pos-2].kind == TokenKind::Colon
            && self.tokens.get(self.pos+1..self.pos+5).is_some_and(|tail|
                matches!(tail[0].kind, TokenKind::Ident(_)) && tail[1].kind == TokenKind::RParen
                && matches!(tail[2].kind, TokenKind::Ident(_)) && tail[3].kind == TokenKind::Define)
        {
            "한 줄 셈씨는 이름부터 적으세요. 예: `둘배 (ㄱ:바른수 --> 바른수) := ㄱ * 2.`"
        } else if !self.j1_executable_type_roles && m == "문장 종결"
            && self.current().raw == JA.show {
            "문장 종결: 일본어 표시 명령을 쓰려면 원문 첫 줄에 #!日本語를 넣고 일본어 글판으로 실행하세요"
        } else if !self.j1_executable_type_roles && m == ")" && self.check_ident()
            && self.pos > 0 && self.tokens[self.pos - 1].raw.ends_with('의')
            && self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::RParen))
        {
            "안쪽 부르기를 괄호로 싸세요. 예: `((3의 둘배)의 둘배)`"
        } else if m == ")" && self.current().raw == "/"
            && self.pos >= 2 && self.tokens[self.pos - 2].raw == "~"
            && self.tokens[self.pos - 1].raw == "을"
            && self.tokens.get(self.pos + 1).is_some_and(|next| next.raw == "를")
        {
            "조사를 둘 다 받으려면 빗금 대신 물결표를 쓰세요. 예: `~을~를`"
        } else { m };
        let mut message = message.to_string();
        if self.source_epoch == SourceEpoch::V25 && message == ")" && self.current().raw == "x" {
            if let Some(hint) = self.spacing_or_multiply_hint() {
                message.push('\n');
                message.push_str(&hint);
            }
        }
        ParseError { span: self.current_span(), message }
    }

    /// A same-line list of bound names followed by a declared callable may
    /// reach the terminator check after the first bare name. Retain the parse
    /// rejection, but explain the missing argument roles using authored pins.
    fn missing_particle_diagnostic(&self, error: ParseError, items: &[TopLevelItem]) -> ParseError {
        if self.source_epoch != SourceEpoch::V25 || error.message != "문장 종결" {
            return error;
        }
        let index = self.tokens.partition_point(|token| token.span.end <= error.span.start);
        let Some(start) = index.checked_sub(1) else { return error; };
        let Some(first) = self.tokens.get(start) else { return error; };
        if start > 0 && !matches!(self.tokens[start - 1].kind, TokenKind::Dot | TokenKind::LBrace | TokenKind::RBrace) {
            return error;
        }
        let names = self.tokens[start..].iter().take_while(|token| matches!(token.kind, TokenKind::Ident(_) | TokenKind::Josa(_))).collect::<Vec<_>>();
        let [arguments @ .., callable] = names.as_slice() else { return error; };
        if arguments.len() < 2 || !arguments.iter().all(|token| self.pattern_name_is_bound(token.name())) {
            return error;
        }
        let Some(terminator) = self.tokens.get(start + names.len()) else { return error; };
        if !matches!(terminator.kind, TokenKind::Dot | TokenKind::Question | TokenKind::Bang)
            || self.source.get(first.span.start..terminator.span.end).is_none_or(|line| line.contains(['\r', '\n']))
        {
            return error;
        }
        let mut candidates = items.iter().filter_map(|TopLevelItem::SeedDef(seed)| {
            (crate::ordinary_callable::is_v1_ordinary_callable(seed)
                && seed.callable_surface_names().iter().any(|name| name == callable.name())).then_some(seed)
        });
        let Some(seed) = candidates.next() else { return error; };
        let mut message = format!("조사 누락: '{}' 호출에 이름만 나열되어 있습니다. 각 인자에 선언된 조사나 명시 핀을 붙여 주세요.", callable.raw);
        if candidates.next().is_none() && seed.params.len() == arguments.len()
            && seed.params.iter().all(|pin| pin.josa_list.first().is_some_and(|particle| {
                seed.params.iter().filter(|other| other.josa_list.contains(particle)).count() == 1
            }))
        {
            let example = arguments.iter().zip(&seed.params).map(|(argument, pin)| {
                format!("{}~{}", argument.raw, pin.josa_list[0])
            }).collect::<Vec<_>>().join(" ");
            message.push_str(&format!(" 예: {example} {}.", callable.raw));
        }
        ParseError { span: error.span, message }
    }
    fn v1_excluded_syntax_diagnostic(&self, error: ParseError) -> ParseError {
        if self.source_epoch != SourceEpoch::V25 {
            return error;
        }
        let index = self.tokens.partition_point(|token| token.span.end <= error.span.start);
        if error.message == ")" && self.adjacent_spelling_at(index, &["=", "p", "="]) {
            return ParseError {
                span: Span::new(error.span.start, self.tokens[index + 2].span.end),
                message: "E_V1_HOTT_SYNTAX_UNSUPPORTED: 경로 등식(=p=)은 V1에서는 지원 안 함".into(),
            };
        }
        if error.message == "표현식"
            && index > 0
            && self.adjacent_spelling_at(index - 1, &["|", ":"])
        {
            return ParseError {
                span: Span::new(self.tokens[index - 1].span.start, self.tokens[index].span.end),
                message: "E_V1_HOTT_SYNTAX_UNSUPPORTED: 절단(|:…:|)은 V1에서는 지원 안 함".into(),
            };
        }
        if (error.message.starts_with("조사 ") && error.message.ends_with("에 해당하는 핀이 없습니다"))
            || error.message.contains("로 받는 자리가 없습니다. ") || error.message.contains("조사로 부를 수 없습니다. ")
        {
            let remainder = self.tokens[index..].iter().take_while(|token| {
                !matches!(token.kind, TokenKind::Dot | TokenKind::RBrace | TokenKind::Eof)
            }).collect::<Vec<_>>();
            if let Some(boundary) = remainder.windows(3).find(|tokens| {
                tokens[0].kind == TokenKind::Tilde
                    && matches!(tokens[1].raw.as_str(), "로" | "으로")
                    && matches!(&tokens[2].kind, TokenKind::Ident(name) if name.ends_with('기'))
            }) {
                return ParseError {
                    span: Span::new(boundary[0].span.start, boundary[1].span.end),
                    message: "E_V1_NESTED_CALL_BOUNDARY_UNSUPPORTED: 중첩 호출의 ~조사 경계는 V1에서는 지원 안 함".into(),
                };
            }
        }
        self.beginner_hint(error)
    }

    fn adjacent_spelling_at(&self, index: usize, spellings: &[&str]) -> bool {
        self.tokens.get(index..index + spellings.len()).is_some_and(|tokens| {
            tokens.iter().zip(spellings).all(|(token, spelling)| token.raw == *spelling)
                && tokens.windows(2).all(|pair| pair[0].span.end == pair[1].span.start)
        })
    }

    // Only the failed statement is inspected. Never repair or reparse the input.
    fn spacing_or_multiply_hint(&self) -> Option<String> {
        let current = self.current();
        let previous = self.tokens.get(self.pos.checked_sub(1)?)?;
        let before = self.source.get(..current.span.start)?;
        let start = before.rfind('\n').map_or(0, |pos| pos + 1);
        let line = self.source.get(start..)?.lines().next()?.trim();
        let words: Vec<_> = line.split_whitespace().collect();
        let number = |word: &str| !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_digit());
        let japanese = self.j1_executable_type_roles;
        let name = |word: &str| !word.is_empty() && word.chars().all(|c| c.is_alphabetic());
        if let [left, right, ":=", value] = words.as_slice() {
            if *left == previous.raw && *right == current.raw && name(left) && name(right)
                && matches!(previous.kind, TokenKind::Ident(_)) && matches!(current.kind, TokenKind::Ident(_))
                && value.strip_suffix('.').is_some_and(number)
            {
                let joined = format!("{left}{right}");
                if self.pattern_name_is_bound(left) || self.pattern_name_is_bound(right)
                    || self.pattern_name_is_bound(&joined)
                    || self.tokens[..self.pos-1].iter().any(|t| t.raw == joined)
                    || self.registered_forms.contains_key(&joined)
                    || self.registered_form_candidates.contains_key(&joined)
                {
                    return None;
                }
                return Some(if line.contains('\u{3000}') {
                    format!("이름 안의 전각 빈칸을 지우고 {joined}처럼 붙여 쓰세요.")
                } else if japanese {
                    format!("名前に空白は入れられません。{joined} のように続けて書いてください。")
                } else {
                    format!("이름에는 빈칸을 넣지 않습니다. {joined}처럼 붙여 쓰세요.")
                });
            }
        }
        if current.raw != "x" || self.pattern_name_is_bound("x")
            || self.registered_forms.contains_key("x") || self.registered_form_candidates.contains_key("x")
            || self.tokens.iter().enumerate().any(|(i,t)| i != self.pos && t.raw == "x")
        {
            return None;
        }
        let (left, right) = match words.as_slice() {
            [a, "x", b, show] if *show == if japanese { "表示." } else { "보여주기." } => {
                if let Some(left) = a.strip_prefix('(') { (left, b.strip_suffix(')')?) }
                else { (*a, *b) }
            }
            [id, ":=", a, "x", b] if name(id) => (*a, b.strip_suffix('.')?),
            [a, "x", b, "+", last, show]
                if *show == if japanese { "表示." } else { "보여주기." }
                    && last.strip_suffix(')').is_some_and(name) => (a.strip_prefix('(')?, *b),
            _ => return None,
        };
        if previous.raw != left || !number(left) || !number(right) { return None; }
        Some(if japanese {
            format!("掛け算には x ではなく * を使います。例 {left} * {right}")
        } else {
            if let [id, ":=", _, "x", _] = words.as_slice() {
                format!("곱하려면 x 대신 *를 쓰세요. {id} := {left} * {right}.")
            } else {
                format!("곱하려면 x 대신 *를 쓰세요. {left} * {right} 보여주기.")
            }
        })
    }

    fn consume_stmt_terminator(&mut self) -> Result<Mood, ParseError> {
        if self.check(&TokenKind::Dot) {
            let mood = self.infer_mood_from_suffix();
            self.advance();
            return Ok(mood);
        }
        if self.check(&TokenKind::Question) {
            self.advance();
            return Ok(Mood::Interrogative);
        }
        if self.check(&TokenKind::Bang) {
            self.advance();
            return Ok(Mood::Exclamative);
        }
        let mut error = self.error("문장 종결");
        if self.source_epoch == SourceEpoch::V25 && error.message == "문장 종결" {
            if let Some(hint) = self.spacing_or_multiply_hint() {
                error.message.push('\n');
                error.message.push_str(&hint);
                return Err(error);
            }
        }
        // RD-357: a joined field has consumed the point. Explain the boundary
        // only when the following output word would otherwise give a bare error.
        if error.message == "문장 종결" && self.source_epoch == SourceEpoch::V25
            && self.current().raw == "보여주기"
        {
            if let Some(index) = self.pos.checked_sub(3) {
                let tail = &self.tokens[index..self.pos];
                if matches!(tail[0].kind, TokenKind::RParen | TokenKind::RBracket)
                    && matches!(tail[1].kind, TokenKind::Dot)
                    && matches!(tail[2].kind, TokenKind::Ident(_) | TokenKind::Josa(_))
                    && tail[0].span.end == tail[1].span.start
                    && tail[1].span.end == tail[2].span.start
                {
                    error.message = "문장 종결: 온점에 붙은 이름은 칸으로 읽습니다. 다른 문장이면 온점 뒤를 띄어 쓰세요".into();
                    return Err(error);
                }
            }
        }
        if error.message == "문장 종결" {
            if self.source_epoch == SourceEpoch::V25 {
                if let Some(hint) = show_statement_hint(&self.current().raw) {
                    error.message = if self.j1_executable_type_roles {
                        "値を表示するには「表示」を使います。例: 1 表示.".into()
                    } else { format!("문장 종결: {hint}") };
                    return Err(error);
                }
            }
            // J1 recognizes 表示 as the output role only with its terminator.
            // Diagnose the missing terminator without changing that recognition.
            if self.j1_executable_type_roles && self.current().raw == JA.show {
                if let Some(next) = self.tokens.get(self.pos + 1) {
                    if let Some(hint) = self.missing_period_after(self.current().span.end, next) {
                        return Err(hint);
                    }
                }
            }
            if let Some(previous) = self.pos.checked_sub(1).and_then(|index| self.tokens.get(index)) {
                if let Some(hint) = self.missing_period_after(previous.span.end, self.current()) {
                    return Err(hint);
                }
                if self.j1_executable_type_roles && self.current().raw == "の"
                    && matches!(previous.kind, TokenKind::RParen)
                    && previous.span.end == self.current().span.start
                    && self.tokens.get(self.pos + 1).is_some_and(|next| matches!(next.kind, TokenKind::LParen))
                {
                    error.message = "送り手を示すときは「の」ではなく「의」を使ってください。例: (扉)의 (() 開扉) ~> 店.".into();
                }
            }
        }
        Err(error)
    }

    fn missing_period_after(&self, end: usize, next: &Token) -> Option<ParseError> {
        if self.source_epoch != SourceEpoch::V25 {
            return None;
        }
        let gap = self.source.get(end..next.span.start)?;
        if !matches!(next.kind, TokenKind::Eof | TokenKind::RBrace)
            && !gap.contains(['\r', '\n'])
        {
            return None;
        }
        Some(ParseError {
            span: Span::new(end, end),
            message: if self.j1_executable_type_roles {
                "文の最後に半角のピリオドを付けてください。例: 1 表示.".into()
            } else { MISSING_STMT_PERIOD_MESSAGE.into() },
        })
    }

    fn consume_optional_terminator(&mut self) -> Result<Mood, ParseError> {
        if self.check(&TokenKind::Dot)
            || self.check(&TokenKind::Question)
            || self.check(&TokenKind::Bang)
        {
            return self.consume_stmt_terminator();
        }
        Ok(Mood::Declarative)
    }

    /// RD-357 joins `.field` and `[index]` left to right. A point that touches
    /// both the selected value and a name is a field, not the end of a sentence.
    fn joined_field_follows(&self, end: usize) -> bool {
        self.source_epoch == SourceEpoch::V25
            && self.check(&TokenKind::Dot)
            && self.current().span.start == end
            && self.tokens.get(self.pos + 1).is_some_and(|name| {
                matches!(name.kind, TokenKind::Ident(_) | TokenKind::Josa(_))
                    && name.span.start == self.current().span.end
            })
    }

    /// `장터[0] .떡`: the point is apart from the value but touches the name. As
    /// two sentences it would silently read or write another `떡`.
    fn detached_field_follows(&self, end: usize) -> bool {
        self.source_epoch == SourceEpoch::V25
            && self.check(&TokenKind::Dot)
            && self.current().span.start > end
            && self.tokens.get(self.pos + 1).is_some_and(|name| {
                matches!(name.kind, TokenKind::Ident(_) | TokenKind::Josa(_))
                    && name.span.start == self.current().span.end
            })
    }

    fn parse_index_suffix(&mut self, mut expr: Expr) -> Result<Expr, ParseError> {
        // A number, a truth value, an operation or a positional tuple never has
        // a named field, so the point after it still ends the sentence.
        let fieldless = matches!(&expr.kind, ExprKind::Literal(_) | ExprKind::Infix { .. } | ExprKind::TupleConstructor { .. })
            || matches!(&expr.kind, ExprKind::Var(name) if matches!(name.as_str(), "참" | "거짓"));
        let mut selected = !fieldless
            && self.pos.checked_sub(1).and_then(|index| self.tokens.get(index))
            .is_some_and(|token| matches!(token.kind, TokenKind::RParen));
        let mut joined_field = false;
        loop {
            let end = expr.source_group_span.unwrap_or(expr.span).end;
            if selected && self.joined_field_follows(end) {
                self.advance();
                let token = self.expect_ident("필드")?;
                let field_span = self.to_ast_span(token.span);
                let span = expr.span.merge(&field_span);
                expr = Expr::new(self.next_id(), span, ExprKind::FieldAccess {
                    target: Box::new(expr), field: token.name().to_owned(), field_span,
                });
                joined_field = true;
                continue;
            }
            if (selected || matches!(&expr.kind, ExprKind::Var(_) | ExprKind::FieldAccess { .. }) && !fieldless)
                && self.detached_field_follows(end) {
                return Err(ParseError {
                    span: self.to_ast_span(self.current().span),
                    message: "E_PARSE_UNEXPECTED_TOKEN: 칸을 읽으려면 온점을 앞의 값에 붙여 쓰세요. 다른 문장이면 온점을 앞 문장에 붙이고 그 뒤를 띄어 쓰세요".into(),
                });
            }
            if !self.check(&TokenKind::LBracket) {
                if joined_field && matches!(self.current().kind,
                    TokenKind::PlusArrow | TokenKind::MinusArrow | TokenKind::Define) {
                    return Err(ParseError {
                        span: expr.span,
                        message: "E_PARSE_EXPECTED_TARGET: 칸 하나만 바꾸는 꼴은 아직 없습니다. 칸을 모두 적어 다시 담으세요. 다른 문장이면 온점 뒤를 띄어 쓰세요".into(),
                    });
                }
                break;
            }
            let open = self.advance();
            if matches!(&expr.kind, ExprKind::Var(name) if name == "차림") {
                let mut elements = Vec::new();
                if self.check(&TokenKind::RBracket) {
                    return Err(ParseError {
                        span: expr.span.merge(&self.current_span()),
                        message: if self.j1_executable_type_roles {
                            // In this profile the type is spelled 配列 and the value 列[].
                            "E_COLLECTION_CONSTRUCTOR_ELEMENT_TYPE_REQUIRED: 빈 `列[]`을 첫 값으로 쓸 때는 무엇을 담을지 이름 뒤에 적으세요. 예: `点数:(整数)配列 := 列[].` 또는 `言葉:(文字列)配列 := 列[].`"
                        } else {
                            "E_COLLECTION_CONSTRUCTOR_ELEMENT_TYPE_REQUIRED: 빈 `차림[]`을 첫 값으로 쓸 때는 무엇을 담을지 이름 뒤에 적으세요. 예: `점수들:(바른수)차림 := 차림[].` 또는 `낱말들:(글)차림 := 차림[].`"
                        }.to_string(),
                    });
                }
                loop {
                    elements.push(self.parse_expr()?);
                    if self.check(&TokenKind::Comma) {
                        self.advance();
                        if self.check(&TokenKind::RBracket) {
                            return Err(self.error("차림 원소"));
                        }
                        continue;
                    }
                    break;
                }
                let close = self.expect(&TokenKind::RBracket, "]")?;
                let span = expr.span.merge(&self.to_ast_span(close.span));
                expr = Expr::new(
                    self.next_id(),
                    span,
                    ExprKind::CollectionConstructor { elements },
                );
                continue;
            }
            if self.check(&TokenKind::RBracket) {
                return Err(self.error("E_TENSOR_SELECTION: 비어 있는 축 선택은 허용되지 않습니다"));
            }
            let mut selectors = Vec::new();
            loop {
                if self.check(&TokenKind::Colon) {
                    self.advance();
                    selectors.push(TensorAxisSelector::Full);
                } else {
                    let index = self.parse_expr()?;
                    if matches!(&index.kind, ExprKind::Call { func, .. } if func == crate::ast::PROGRESSION_RANGE_FORM) {
                        return Err(ParseError {
                            span: index.span,
                            message: "E_SELECTION_PROGRESSION_RANGE: 값 범위를 대상의 자리 선택에 넣을 수 없습니다".into(),
                        });
                    }
                    let range = match &index.kind {
                        ExprKind::Call {func,args} if func == "표준.범위" && args.len() == 3 => Some(args),
                        _ => None,
                    };
                    if let Some(args) = range {
                        let static_integer = |expr: &Expr| -> Option<u64> {
                            match &expr.kind {
                                ExprKind::Literal(Literal::Int(n)) => u64::try_from(*n).ok(),
                                ExprKind::Literal(Literal::Fixed64(n)) if n.raw_i64() >= 0 && n.frac_part() == 0 => u64::try_from(n.int_part()).ok(),
                                _ => None,
                            }
                        };
                        if static_integer(&args[2].expr) != Some(0) {
                            return Err(ParseError {span:index.span,message:"E_SELECTION_HALF_OPEN_RANGE: 선택 범위는 반열림 범위여야 합니다".into()});
                        }
                        match (static_integer(&args[0].expr),static_integer(&args[1].expr)) {
                            (Some(start),Some(end)) => {
                                if start > end { return Err(ParseError {span:index.span,message:"E_TENSOR_STATIC_RANGE: 범위 시작은 끝을 넘을 수 없습니다".into()}); }
                                selectors.push(TensorAxisSelector::Range {start,end});
                            }
                            _ if matches!(args[0].expr.kind,ExprKind::Literal(_))
                                && matches!(args[1].expr.kind,ExprKind::Literal(_)) => {
                                return Err(ParseError {span:index.span,message:"E_TENSOR_STATIC_RANGE: 범위는 0 이상의 정수여야 합니다".into()});
                            }
                            // RD-352 permits runtime list bounds. Preserve the
                            // authored range expression; Tensor still requires
                            // static bounds at its shared target-owned boundary.
                            _ => selectors.push(TensorAxisSelector::Index(Box::new(index))),
                        }
                    } else { selectors.push(TensorAxisSelector::Index(Box::new(index))); }
                }
                if !self.check(&TokenKind::Comma) { break; }
                self.advance();
                if self.check(&TokenKind::RBracket) { return Err(self.error("축 선택")); }
            }
            let close = self.expect(&TokenKind::RBracket, "]")?;
            let span = expr.span.merge(&self.to_ast_span(close.span));
            if selectors.len()>1 && selectors.iter().any(|selector| matches!(selector,
                TensorAxisSelector::Index(index) if matches!(&index.kind,
                    ExprKind::Call {func,..} if func=="표준.범위"))) {
                return Err(ParseError {span,message:"E_TENSOR_STATIC_RANGE: 다축 범위는 정적이어야 합니다".into()});
            }
            // RD-351/357: postfix selection retains its AST category. It must
            // not become an explicit list-provider call before target typing.
            expr = Expr::new(self.next_id(), span, ExprKind::MultiAxisSelection(MultiAxisSelection {
                target: Box::new(expr), selectors, writable: false,
            }));
            selected = true;
        }
        Ok(expr)
    }

    fn parse_at_suffix(&mut self, mut expr: Expr) -> Result<Expr, ParseError> {
        let mut seen = false;
        loop {
            if !self.check(&TokenKind::At) {
                break;
            }
            let at = self.current().clone();
            let grouped_unit = self.source_epoch == SourceEpoch::V25
                && self.tokens.get(self.pos + 1).is_some_and(|next|
                    matches!(next.kind, TokenKind::Ident(_) | TokenKind::LParen) || next.raw == "도");
            let base_span = if grouped_unit { expr.source_group_span.unwrap_or(expr.span) } else { expr.span };
            if self.to_ast_span(at.span).start != base_span.end {
                break;
            }
            if seen {
                return Err(self.error("접미 기호(@)는 1회만 허용됩니다"));
            }
            seen = true;
            self.advance();
            let suffix = self.parse_at_payload(at.span.end)?;
            let span = base_span.merge(&self.previous_span());
            if self.source_epoch == SourceEpoch::V25 && matches!(suffix, AtSuffix::Unit(_))
                && matches!(expr.kind, ExprKind::Suffix { at: AtSuffix::Unit(_), .. })
            {
                return Err(ParseError { span, message: "E_UNIT_ALREADY_ATTACHED: 이미 단위가 있는 값에는 단위를 다시 붙일 수 없습니다".into() });
            }
            if matches!(suffix, AtSuffix::Unit(_))
                && matches!(expr.kind, ExprKind::Literal(Literal::Fixed64(value)) if value == Fixed64::ZERO)
                && expr.numeric_literal_source.as_ref().is_some_and(|literal|
                    literal.raw().bytes().any(|byte| matches!(byte, b'1'..=b'9')))
            {
                return Err(ParseError {
                    span,
                    message: ddonirang_core::units::UNIT_VALUE_TOO_SMALL.into(),
                });
            }
            expr = Expr::new(
                self.next_id(),
                span,
                ExprKind::Suffix {
                    value: Box::new(expr),
                    at: suffix,
                },
            );
        }
        Ok(expr)
    }

    fn parse_not_suffix(&mut self, expr: Expr) -> Result<Expr, ParseError> {
        if matches!(&self.current().kind, TokenKind::Ident(name) if name == "아님")
            || self.is_j1_term_at_cursor("아님")
        {
            let token = self.advance();
            let span = expr.span.merge(&self.to_ast_span(token.span));
            let arg = self.new_arg_binding(expr);
            return Ok(Expr::new(
                self.next_id(),
                span,
                ExprKind::Call {
                    args: vec![arg],
                    func: "아님".to_string(),
                },
            ));
        }
        Ok(expr)
    }

    fn consume_eval_marker(
        &mut self,
        close_end: usize,
    ) -> Result<Option<ThunkEvalMode>, ParseError> {
        if self.current().span.start != close_end {
            return Ok(None);
        }
        let mode = match &self.current().kind {
            TokenKind::Ident(name) => match name.as_str() {
                "한것" => Some(ThunkEvalMode::Value),
                "인것" | "is" => Some(ThunkEvalMode::Bool),
                "아닌것" | "not" => Some(ThunkEvalMode::Not),
                "하고" => Some(ThunkEvalMode::Do),
                "것" => {
                    return Err(ParseError {
                        span: self.current_span(),
                        message: "Gate0: }것은 }한것으로 바꿔주세요".to_string(),
                    })
                }
                name if self.j1_executable_type_roles => [
                    ("}한것", ThunkEvalMode::Value),
                    ("}인것", ThunkEvalMode::Bool),
                    ("}아닌것", ThunkEvalMode::Not),
                ].into_iter().find_map(|(role, mode)| {
                    let term = crate::dialect::j1_role_term(role)
                        .and_then(|(term, _)| term.strip_prefix('}'));
                    (term == Some(name)).then_some(mode)
                }),
                _ => None,
            },
            TokenKind::EqEq => Some(ThunkEvalMode::Bool),
            TokenKind::NotEq => Some(ThunkEvalMode::Not),
            _ => None,
        };
        if mode.is_some() {
            self.advance();
        }
        Ok(mode)
    }

    fn ensure_eval_condition(&self, expr: &Expr, label: &str) -> Result<(), ParseError> {
        match &expr.kind {
            ExprKind::Eval {
                mode: ThunkEvalMode::Bool,
                ..
            } => Ok(()),
            _ => Err(ParseError {
                span: expr.span,
                message: format!("{}{particle} {{...}}인것 형태여야 합니다", label, particle = crate::name_particle(&label, "은")),
            }),
        }
    }

    fn parse_contract_mode(&mut self) -> Result<ContractMode, ParseError> {
        if !self.check(&TokenKind::LParen) {
            return Ok(ContractMode::Abort);
        }
        self.advance();
        let token = self.expect_ident("계약 모드")?;
        let name = match &token.kind {
            TokenKind::Ident(name) | TokenKind::Josa(name) => name.as_str(),
            _ => return Err(self.error("계약 모드")),
        };
        let mode = match name {
            "알림" => ContractMode::Alert,
            "물림" => ContractMode::Abort,
            _ => {
                return Err(ParseError {
                    span: self.to_ast_span(token.span),
                    message: "계약 모드는 알림/물림만 허용됩니다".to_string(),
                });
            }
        };
        self.expect(&TokenKind::RParen, ")")?;
        Ok(mode)
    }

    fn new_arg_binding(&mut self, expr: Expr) -> ArgBinding {
        ArgBinding {
            id: self.next_id(),
            span: expr.span,
            expr,
            josa: None,
            resolved_pin: None,
            binding_reason: BindingReason::Positional,
        }
    }
}

#[doc(hidden)]
pub fn parse_symbolic_equivalence_assertion(raw: &str) -> Option<(String, String)> {
    let (lhs, rest) = parse_ascii_formula_prefix(raw)?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let (rhs, rest) = parse_ascii_formula_prefix(rest)?;
    let rest = rest.trim();
    if !rest.is_empty() && rest != "." {
        return None;
    }
    Some((lhs, rhs))
}

fn is_valid_prime_derivative_ident(name: &str) -> bool {
    let mut trailing_primes = 0usize;
    let mut seen_non_prime = false;
    for ch in name.chars().rev() {
        if ch == '\'' && !seen_non_prime {
            trailing_primes += 1;
            continue;
        }
        if ch == '\'' {
            return false;
        }
        seen_non_prime = true;
    }
    trailing_primes <= 2
}

#[doc(hidden)]
pub fn parse_symbolic_relation_assertion(raw: &str) -> Option<(String, String)> {
    let (lhs, rest) = parse_ascii_formula_prefix(raw)?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix("=:=")?.trim_start();
    let (rhs, rest) = parse_ascii_formula_prefix(rest)?;
    let rest = rest.trim();
    if !rest.is_empty() && rest != "." {
        return None;
    }
    Some((lhs, rhs))
}

fn parse_ascii_formula_prefix(raw: &str) -> Option<(String, &str)> {
    let mut rest = raw.trim_start();
    rest = rest.strip_prefix('(')?.trim_start();
    rest = rest.strip_prefix("#ascii")?.trim_start();
    rest = rest.strip_prefix(')')?.trim_start();
    rest = rest.strip_prefix("수식")?.trim_start();
    rest = rest.strip_prefix('{')?;
    let mut depth = 1usize;
    for (idx, ch) in rest.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let body = rest[..idx].trim().to_string();
                    let tail = &rest[idx + ch.len_utf8()..];
                    return Some((body, tail));
                }
            }
            _ => {}
        }
    }
    None
}

fn normalize_regex_flags(raw: &str) -> String {
    let mut seen_i = false;
    let mut seen_m = false;
    let mut seen_s = false;
    for ch in raw.chars() {
        match ch {
            'i' if !seen_i => seen_i = true,
            'm' if !seen_m => seen_m = true,
            's' if !seen_s => seen_s = true,
            _ => return raw.to_string(),
        }
    }
    let mut out = String::new();
    if seen_i {
        out.push('i');
    }
    if seen_m {
        out.push('m');
    }
    if seen_s {
        out.push('s');
    }
    out
}

fn is_random_func(name: &str) -> bool {
    matches!(name, "무작위" | "무작위정수" | "무작위선택")
}

fn legacy_seed_kind_replacement(name: &str) -> Option<&'static str> {
    match name {
        "값함수" => Some("셈씨"),
        "일묶음씨" => Some("갈래씨"),
        _ => None,
    }
}

fn append_meta_entry_token(out: &mut String, token: &Token) {
    if token.raw.is_empty() {
        return;
    }
    let no_space_before = matches!(
        token.kind,
        TokenKind::Colon
            | TokenKind::Comma
            | TokenKind::RParen
            | TokenKind::RBracket
            | TokenKind::RBrace
            | TokenKind::Dot
            | TokenKind::DotDot
            | TokenKind::DotDotEq
    );
    let no_space_after_prev =
        out.ends_with('(') || out.ends_with('[') || out.ends_with('{') || out.ends_with(':');
    if !out.is_empty() && !no_space_before && !no_space_after_prev {
        out.push(' ');
    }
    out.push_str(&token.raw);
}

fn formula_body_is_ascii(body: &str) -> bool {
    body.chars().all(|ch| match ch {
        '\n' | '\t' => true,
        _ => matches!(ch as u32, 0x20..=0x7E),
    })
}

fn chars_match_at(chars: &[char], idx: usize, surface: &str) -> bool {
    let surface_chars: Vec<char> = surface.chars().collect();
    if idx + surface_chars.len() > chars.len() {
        return false;
    }
    chars[idx..idx + surface_chars.len()] == surface_chars[..]
}

fn split_state_machine_clauses(raw: &str) -> Vec<String> {
    let mut clauses = Vec::new();
    let mut start = 0usize;
    let chars: Vec<char> = raw.chars().collect();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if let Some(active) = quote {
            if ch == active && (i == 0 || chars[i - 1] != '\\') {
                quote = None;
            }
            i += 1;
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '.' if depth == 0 => {
                let clause: String = chars[start..i].iter().collect();
                let trimmed = clause.trim();
                if !trimmed.is_empty() {
                    clauses.push(trimmed.to_string());
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let tail: String = chars[start..].iter().collect();
    let trimmed = tail.trim();
    if !trimmed.is_empty() {
        clauses.push(trimmed.to_string());
    }
    clauses
}

fn parse_state_machine_transition_clause(
    raw: &str,
) -> Option<(String, Option<String>, Option<String>)> {
    let (to, rest) = raw.split_once(" 으로")?;
    let to = to.trim().to_string();
    if to.is_empty() {
        return None;
    }
    let mut rest = rest.trim();
    let mut guard_name = None;
    let mut action_name = None;

    if let Some(tail) = rest.strip_prefix("걸러서 ") {
        let tail = tail.trim();
        if let Some((guard, next)) = tail.split_once(" 하고 ") {
            let guard = guard.trim();
            let action = next.trim();
            if guard.is_empty() || action.is_empty() {
                return None;
            }
            guard_name = Some(guard.to_string());
            action_name = Some(action.to_string());
            rest = "";
        } else {
            if tail.is_empty() {
                return None;
            }
            guard_name = Some(tail.to_string());
            rest = "";
        }
    } else if let Some(tail) = rest.strip_prefix("하고 ") {
        let action = tail.trim();
        if action.is_empty() {
            return None;
        }
        action_name = Some(action.to_string());
        rest = "";
    }

    if !rest.is_empty() {
        return None;
    }
    Some((to, guard_name, action_name))
}

pub fn resolve_known_call_target(
    func: &str,
    known_seeds: &HashSet<String>,
    span: Span,
) -> Result<(String, String), ParseError> {
    if known_seeds.contains(func) || func.contains('.') {
        return Ok((func.to_string(), func.to_string()));
    }
    if func.ends_with("서") && !func.ends_with("면서") && !func.ends_with("하면서") {
        return Err(ParseError {
            span,
            message:
                "Gate0: '-서' 꼬리는 문법 오류입니다. '~기 해서' 또는 '~하기 해서'를 사용하세요"
                    .to_string(),
        });
    }
    // 연구82 §3: one list of registered endings, kept beside the forms it generates.
    let tail_pairs = SeedDef::CALL_TAILS.map(|tail| (tail, format!("하{tail}")));
    for (short_tail, long_tail) in &tail_pairs {
        if func.ends_with(long_tail.as_str()) {
            return resolve_call_tail_candidates(
                func,
                short_tail,
                Some(long_tail.as_str()),
                known_seeds,
                span,
            );
        }
    }
    for (short_tail, _) in &tail_pairs {
        if func.ends_with(short_tail) {
            return resolve_call_tail_candidates(func, short_tail, None, known_seeds, span);
        }
    }
    Ok((func.to_string(), func.to_string()))
}

fn resolve_call_tail_candidates(
    func: &str,
    short_tail: &str,
    long_tail: Option<&str>,
    known_seeds: &HashSet<String>,
    span: Span,
) -> Result<(String, String), ParseError> {
    let mut candidates = Vec::new();
    if let Some(long_tail) = long_tail {
        if let Some(stem) = func.strip_suffix(long_tail) {
            if !stem.is_empty() {
                candidates.push(stem);
            }
        }
    }
    if let Some(stem) = func.strip_suffix(short_tail) {
        if !stem.is_empty() {
            candidates.push(stem);
        }
    }
    candidates.sort();
    candidates.dedup();
    let mut matches: Vec<&str> = candidates
        .into_iter()
        .filter(|stem| known_seeds.contains(*stem))
        .collect();
    if matches.is_empty() {
        return Err(ParseError {
            span,
            message: format!("E_CALL_TAIL_NO_SEED: 셈씨나 움직씨의 이름을 찾지 못했습니다: '{}'. 이름과 쓰임을 확인하세요", func),
        });
    }
    if matches.len() > 1 {
        matches.sort();
        return Err(ParseError {
            span,
            message: format!(
                "E_CALL_TAIL_AMBIGUOUS: '{}'{particle} 다음 씨앗 중 모호합니다: {}",
                func,
                matches.join(", "),
                particle = crate::name_particle(&func, "는")
            ),
        });
    }
    let stem = matches[0];
    let canonical_call = format!("{}{}", stem, short_tail);
    Ok((stem.to_string(), canonical_call))
}

#[derive(Clone, Debug, PartialEq)]
enum FieldShape {
    Unknown,
    Scalar,
    Record(HashMap<String, FieldShape>),
}

fn validate_record_field_accesses(program: &CanonProgram) -> Result<(), ParseError> {
    let root = Body { id: program.id, span: Span::new(0, program.origin.source.len()),
        stmts: program.root_stmts.clone() };
    validate_field_body(&root, &mut HashMap::new())?;
    for item in &program.items {
        let TopLevelItem::SeedDef(seed) = item;
        let mut env = HashMap::new();
        for param in &seed.params {
            env.insert(param.pin_name.clone(), FieldShape::Unknown);
            if let Some(default) = &param.default_value {
                validate_field_expr(default, &env)?;
            }
        }
        if let Some(body) = &seed.body {
            validate_field_body(body, &mut env)?;
        }
    }
    Ok(())
}

fn validate_field_body(
    body: &Body,
    env: &mut HashMap<String, FieldShape>,
) -> Result<(), ParseError> {
    for stmt in &body.stmts {
        match stmt {
            Stmt::SumDefinition { .. } => {}
            Stmt::SumMatch { subject, arms, default_body, .. } => {
                validate_field_expr(subject, env)?;
                for arm in arms {
                    let mut nested = env.clone();
                    for binder in &arm.binder { nested.insert(binder.pin.clone(), FieldShape::Unknown); }
                    validate_field_body(&arm.body, &mut nested)?;
                }
                if let Some(body) = default_body { validate_field_body(body, &mut env.clone())?; }
            }
            Stmt::DeclBlock { items, .. } => {
                for item in items {
                    let shape = match &item.value {
                        Some(value) => validate_field_expr(value, env)?,
                        None => FieldShape::Unknown,
                    };
                    env.insert(item.name.clone(), shape);
                }
            }
            Stmt::Definition { name, value, .. } | Stmt::DerivedBinding {name,value,..} => {
                let shape = validate_field_expr(value, env)?;
                env.insert(name.clone(), shape);
            }
            Stmt::Mutate { target, value, .. } => {
                let shape = validate_field_expr(value, env)?;
                validate_field_expr(target, env)?;
                if let ExprKind::Var(name) = &target.kind {
                    env.insert(name.clone(), shape);
                }
            }
            Stmt::ResultFlow {
                producer,
                destination,
                ..
            } => {
                validate_field_expr(producer, env)?;
                validate_field_expr(destination, env)?;
            }
            Stmt::Expr { expr, .. } | Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => {
                validate_field_expr(expr, env)?;
            }
            Stmt::PublicObservation { fields, .. } => {
                for field in fields {
                    validate_field_expr(&field.value, env)?;
                }
            }
            Stmt::Receive {
                condition, body, ..
            } => {
                if let Some(condition) = condition {
                    validate_field_expr(condition, env)?;
                }
                validate_field_body(body, &mut env.clone())?;
            }
            Stmt::Send {
                sender,
                payload,
                receiver,
                ..
            } => {
                if let Some(sender) = sender {
                    validate_field_expr(sender, env)?;
                }
                validate_field_expr(payload, env)?;
                validate_field_expr(receiver, env)?;
            }
            Stmt::Return { value, .. } => {
                validate_field_expr(value, env)?;
            }
            Stmt::If {
                condition,
                then_body,
                else_body,
                ..
            } => {
                validate_field_expr(condition, env)?;
                let mut then_env = env.clone();
                validate_field_body(then_body, &mut then_env)?;
                let mut else_env = env.clone();
                if let Some(else_body) = else_body {
                    validate_field_body(else_body, &mut else_env)?;
                }
                for (name, shape) in env.iter_mut() {
                    if then_env.get(name) != Some(shape) || else_env.get(name) != Some(shape) {
                        *shape = FieldShape::Unknown;
                    }
                }
            }
            Stmt::Try { action, body, .. } => {
                validate_field_expr(action, env)?;
                validate_field_body(body, &mut env.clone())?;
            }
            Stmt::Choose {
                branches,
                else_body,
                ..
            } => {
                for branch in branches {
                    validate_field_expr(&branch.condition, env)?;
                    validate_field_body(&branch.body, &mut env.clone())?;
                }
                validate_field_body(else_body, &mut env.clone())?;
            }
            Stmt::Repeat { body, .. } | Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. } | Stmt::Hook { body, .. } => {
                validate_field_body(body, &mut env.clone())?
            }
            Stmt::While {
                condition, body, ..
            }
            | Stmt::Guard {
                condition, body, ..
            }
            | Stmt::HookWhenBecomes {
                condition, body, ..
            }
            | Stmt::HookWhile {
                condition, body, ..
            } => {
                validate_field_expr(condition, env)?;
                let mut nested = env.clone();
                validate_field_body(body, &mut nested)?;
                for (name, shape) in env.iter_mut() {
                    if nested.get(name) != Some(shape) {
                        *shape = FieldShape::Unknown;
                    }
                }
            }
            Stmt::ForEach {
                item,
                iterable,
                body,
                ..
            } => {
                validate_field_expr(iterable, env)?;
                let mut nested = env.clone();
                nested.insert(item.clone(), FieldShape::Unknown);
                validate_field_body(body, &mut nested)?;
                for (name, shape) in env.iter_mut() {
                    if name != item && nested.get(name) != Some(shape) {
                        *shape = FieldShape::Unknown;
                    }
                }
            }
            Stmt::Quantifier { variable, body, .. } => {
                let mut nested = env.clone();
                nested.insert(variable.clone(), FieldShape::Unknown);
                validate_field_body(body, &mut nested)?;
            }
            Stmt::Contract {
                condition,
                then_body,
                else_body,
                ..
            } => {
                validate_field_expr(condition, env)?;
                if let Some(then_body) = then_body {
                    validate_field_body(then_body, &mut env.clone())?;
                }
                validate_field_body(else_body, &mut env.clone())?;
            }
            Stmt::Finish { .. } | Stmt::Break { .. }
            | Stmt::ContinueLoop { .. }
            | Stmt::MetaBlock { .. }
            | Stmt::Pragma { .. } => {}
        }
    }
    Ok(())
}

fn validate_field_expr(
    expr: &Expr,
    env: &HashMap<String, FieldShape>,
) -> Result<FieldShape, ParseError> {
    match &expr.kind {
        ExprKind::MathematicalSet(_) => Ok(FieldShape::Unknown),
        ExprKind::SumBranchValue { payload, .. } => {
            for payload in payload { validate_field_expr(&payload.value, env)?; }
            Ok(FieldShape::Unknown)
        }
        ExprKind::ProductConstruction { fields, .. } => {
            let mut shape = HashMap::new();
            for field in fields {
                let name = field.resolved_pin.as_ref().ok_or_else(|| ParseError {
                    span: field.span, message: "E_PRODUCT_NAMED_FIELD_REQUIRED: 구성 필드 이름이 없습니다".into()
                })?;
                shape.insert(name.clone(), validate_field_expr(&field.expr, env)?);
            }
            Ok(FieldShape::Record(shape))
        }
        ExprKind::Tensor(value) => {
            validate_field_expr(value.input(), env)?;
            Ok(FieldShape::Unknown)
        }
        ExprKind::MultiAxisSelection(value) => {
            for child in value.children() { validate_field_expr(child, env)?; }
            Ok(FieldShape::Unknown)
        }
        ExprKind::Literal(_) | ExprKind::Formula(_) | ExprKind::Template(_) => Ok(FieldShape::Scalar),
        ExprKind::Var(name) => Ok(env.get(name).cloned().unwrap_or(FieldShape::Unknown)),
        ExprKind::FieldAccess { target, field, field_span } => match validate_field_expr(target, env)? {
            FieldShape::Record(fields) => fields.get(field).cloned().ok_or_else(|| ParseError {
                span: *field_span,
                message: format!("E_FIELD_MISSING: 묶음에 `{field}` 필드가 없습니다; `A.B`의 B 이름을 확인하세요"),
            }),
            FieldShape::Scalar => Err(ParseError {
                span: *field_span,
                message: format!("E_FIELD_TARGET_TYPE: `{field}` 앞의 값은 이름형 값꾸러미가 아닙니다"),
            }),
            FieldShape::Unknown => Ok(FieldShape::Unknown),
        },
        ExprKind::Pack { fields } => {
            let mut shape = HashMap::new();
            for (name, value) in fields {
                shape.insert(name.clone(), validate_field_expr(value, env)?);
            }
            Ok(FieldShape::Record(shape))
        }
        ExprKind::SeedLiteral { body, .. }
        | ExprKind::Nuance { expr: body, .. }
        | ExprKind::Suffix { value: body, .. } => {
            validate_field_expr(body, env)?;
            Ok(FieldShape::Unknown)
        }
        ExprKind::Call { args, .. } => {
            for arg in args {
                validate_field_expr(&arg.expr, env)?;
            }
            Ok(FieldShape::Unknown)
        }
        ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements } => {
            for element in elements {
                validate_field_expr(element, env)?;
            }
            Ok(FieldShape::Unknown)
        }
        ExprKind::SelectionPlace { target, index } => {
            validate_field_expr(target, env)?;
            validate_field_expr(index, env)?;
            Ok(FieldShape::Unknown)
        }
        ExprKind::Choice { condition, then_value, else_value } => { validate_field_expr(condition, env)?; validate_field_expr(then_value, env)?; validate_field_expr(else_value, env)?; Ok(FieldShape::Unknown) }
        ExprKind::Infix { left, right, .. } => {
            validate_field_expr(left, env)?;
            validate_field_expr(right, env)?;
            Ok(FieldShape::Unknown)
        }
        ExprKind::FunctionBlock{statements,result}=>{let mut nested=env.clone();validate_field_body(statements,&mut nested)?;validate_field_expr(result,&mut nested)},
        ExprKind::Thunk(body) => {
            validate_field_body(body, &mut env.clone())?;
            Ok(FieldShape::Unknown)
        }
        ExprKind::Eval { thunk, .. } => {
            validate_field_expr(thunk, env)?;
            Ok(FieldShape::Unknown)
        }
        ExprKind::Pipe { stages } => {
            for stage in stages {
                validate_field_expr(stage, env)?;
            }
            Ok(FieldShape::Unknown)
        }
        ExprKind::TemplateRender { inject, .. } | ExprKind::FormulaEval { inject, .. } => {
            for (_, value) in inject {
                validate_field_expr(value, env)?;
            }
            Ok(FieldShape::Unknown)
        }
        ExprKind::FlowValue | ExprKind::Assertion(_) | ExprKind::StateMachineSpec(_) | ExprKind::StateMachine(_) => Ok(FieldShape::Unknown),
    }
}

#[derive(Debug, Clone)]
pub struct ParseError {
    pub span: Span,
    pub message: String,
}

pub const STRUCTURE_PROFILE_REGISTRY_UNAVAILABLE: &str = "E_STRUCTURE_PROFILE_REGISTRY_UNAVAILABLE";

impl ParseError {
    /// Additional source-pack diagnostics are selected only by the J1 producer;
    /// the existing code() projection stays unchanged for every old profile.
    pub fn j1_source_code(&self)->&'static str{
        for code in ["E_MULTILANG_FULLWIDTH_SYNTAX","E_MULTILANG_UNREGISTERED_SURFACE",
            "E_J1_HEADER_PROFILE_MISMATCH","E_J1_PROFILE_UNSUPPORTED","E_J1_ROLE_AMBIGUOUS",
            "E_J1_UNREGISTERED_SURFACE","E_J1_DUPLICATE_HEADER","E_FIXED64_LITERAL_RANGE",
            // Tags emitted by the same checked J1/B1 source producer. Consumers
            // use this error directly, never reverse-parse a formatted report.
            "E_DDL_ACTIVATION_REQUIRED","E_DDL_ACTIVATION_OWNER_OR_PROFILE","E_DDL_PUBLIC_PIN_OWNER",
            "E_DDL_PUBLIC_PROJECTION","E_DDL_PUBLIC_RESULT_TYPE",
            "E_LOGIC_SOURCE_LIMIT","E_LOGIC_SOURCE_CALL_NAME_REQUIRED","E_LOGIC_ALIAS_SHADOWED",
            "E_LOGIC_CALL_UNREGISTERED","E_LOGIC_CALL_ARITY","E_LOGIC_CALL_EXPLICIT_PIN_REQUIRED",
            "E_LOGIC_CALL_PIN_OWNER","E_LOGIC_QUALIFIED_CALL_REQUIRED"]{
            if self.message==code || self.message.starts_with(&format!("{code}:")){return code;}
        }
        self.code()
    }
    pub fn code(&self) -> &'static str {
        if let Some(code) = crate::structure_grid::diagnostic_code(&self.message) {
            return code;
        }

        // Preserve producer-owned machine codes before presentation. UTF-8 spans
        // remain the actual ParseError span; no rendered-message position parsing.
        for code in [
            "E_PARSE_LIFECYCLE_NAME_DUPLICATE",
            "E_CHECK_UNKNOWN_NAME",
            "E_EXACT_DECIMAL_SYNTAX",
            "E_BINARY64_CONVERSION_ZERO",
            "E_BINARY64_CONVERSION_RANGE",
            "E_EXACT_DECIMAL_RESOURCE_LIMIT",
            "E_EXACT_POWER_RESOURCE_LIMIT",
            "E_EXACT_RATIONAL_VALUE_LIMIT",
            "E_UNIT_UNKNOWN",
            "E_UNIT_MISMATCH",
            "E_UNIT_VALUE_TOO_SMALL",
            "E_UNIT_VALUE_TOO_LARGE",
            "E_RESULTPLACE_TERMINAL_SCOPE",
            "E_RESULTPLACE_TERMINAL_UNASSIGNED",
            "E_RESULTPLACE_DEFINITE_ASSIGNMENT_REQUIRED",
            "E_RESULT_FLOW_DESTINATION_PLACE_REQUIRED",
            "E_REQUIRED_CALL_SHAPE",
            "E_REQUIRED_CALL_RECOVERY_CONFLICT",
            "E_RESULTPLACE_CALL_FORM_FORBIDDEN",
            "E_PARTICLE_NAME_AMBIGUOUS",
            "E_PARTICLE_NEGATIVE_AMBIGUOUS",
            "E_CONDITIONAL_REBINDING_UNASSIGNED",
            "E_RECURSION_DECREASE_VIOLATION",
            "E_RECURSION_DECREASE_UNPROVED",
            "E_RECURSION_RELATION_PIN_TYPE",
            "E_REGEX_PROFILE_UNSUPPORTED",
            "E_REGEX_PATTERN_INVALID",
            "E_REGEX_MIGRATION_REQUIRED",
            "E_V1_NESTED_CALL_BOUNDARY_UNSUPPORTED",
            "E_V1_REGISTERED_FORM_EXPANSION_UNSUPPORTED",
            "E_V1_HOTT_SYNTAX_UNSUPPORTED",
            "E_V1_MOOD_UNSUPPORTED",
            "E_EXEC_POLICY_MIGRATION_REQUIRED",
            "E_V1_RESERVED_BLOCK_UNSUPPORTED",
            "E_V1_GUSEIL_UNSUPPORTED",
            "E_CALL_IN_LABELS",
            "E_CALL_IN_ACTION",
            "E_V25_CHOOSE_REMOVED",
            "E_V25_HOOK_WHILE_REMOVED",
            "E_V25_DO_BLOCK_REMOVED",
            "E_V25_BARE_BLOCK",
            "E_V25_RETURN_REMOVED",
            "E_V25_END_HOOK_NOT_READY",
            "E_LOOKUP_MIGRATION_REQUIRED",
            "E_INTEGER_MIGRATION_REQUIRED",
            crate::stdlib::V1_SOLVER_UNSUPPORTED_CODE,
            "E_SET_LITERAL_SURFACE",
            "E_SUM_MATCH_BINDER_DUPLICATE",
            "E_SUM_MATCH_BINDER_UNKNOWN",
            "E_SUM_BRANCH_PAYLOAD_PIN",
            "E_SUM_MATCH_BINDER_CAPTURE",
            "E_SUM_MATCH_BRANCH_DUPLICATE",
            "E_SUM_MATCH_OWNER_MISMATCH",
            "E_SUM_MATCH_EXHAUSTIVE_REQUIRED",
            "E_PARSE_HOOK_EVERY_N_MADI_INTERVAL_INVALID",
            "E_PARSE_HOOK_EVERY_N_MADI_UNIT_UNSUPPORTED",
            "E_PARSE_HOOK_EVERY_N_MADI_SUFFIX_UNSUPPORTED",
            STRUCTURE_PROFILE_REGISTRY_UNAVAILABLE,
            "E_PROOF_ARGUMENT_BINDING",
            "E_PROOF_ARGUMENT_COUNT",
            "E_PROOF_ASSUMPTION",
            "E_PROOF_BINDER_DUPLICATE",
            "E_PROOF_BUDGET",
            "E_PROOF_CALL_AMBIGUOUS",
            "E_PROOF_CALL_SHADOWED",
            "E_PROOF_CALL_UNRESOLVED",
            "E_PROOF_CALL_UNSUPPORTED",
            "E_PROOF_CONTEXT_MISMATCH",
            "E_PROOF_COORDINATE_ADMISSION",
            "E_PROOF_COORDINATE_ASSUMPTIONS",
            "E_PROOF_COORDINATE_DEFINITION",
            "E_PROOF_COORDINATE_LITERAL",
            "E_PROOF_COORDINATE_TYPE",
            "E_PROOF_COORDINATE_UNSUPPORTED",
            "E_PROOF_DEFINITION",
            "E_PROOF_EVIDENCE",
            "E_PROOF_GOAL",
            "E_PROOF_IDENTITY_DEFINITION",
            "E_PROOF_INFERENCE_UNRESOLVED",
            "E_PROOF_NUMERIC_CONTEXT",
            "E_PROOF_NUMERIC_CONTRACT",
            "E_PROOF_NUMERIC_SUPPLY_REQUIRED",
            "E_PROOF_NUMERIC_TYPE",
            "E_PROOF_PROJECTION",
            "E_PROOF_RESULT",
            "E_PROOF_ROOT_UNSUPPORTED",
            "E_PROOF_RULE_UNSUPPORTED",
            "E_PROOF_STALE_SOURCE",
            "E_PROOF_STRUCTURE_ADMISSION",
            "E_PROOF_STRUCTURE_CONSUMPTION",
            "E_PROOF_STRUCTURE_DESCRIPTOR",
            "E_PROOF_STRUCTURE_EXECUTION",
            "E_PROOF_STRUCTURE_MEMBER",
            "E_PROOF_STRUCTURE_POLICY",
            "E_PROOF_STRUCTURE_TYPE",
            "E_PROOF_SUBSTITUTION",
            "E_PROOF_TYPE",
        ] {
            if self.message==code || self.message.strip_prefix(code).is_some_and(|rest|rest.starts_with(':')) {
                return code;
            }
        }

        for code in ["E_VC04_RETIRE_AMBIGUOUS", "E_VC04_RETIRE_BINDING", "E_VC04_RETIRE_PIN", "E_VC04_RETIRE_TARGET", "E_VC04_COMMAND_VALUE", "E_VC04_PURE_WORLD_WRITE", "E_SEMSSI_OUTPUT_EFFECT", "E_SCHEMA_CONSTRUCTION_SURFACE",
            "E_PRODUCT_DEFINITION_DUPLICATE", "E_PRODUCT_SCHEMA_BODY", "E_PRODUCT_FIELD_SCHEMA", "E_PRODUCT_FIELD_DUPLICATE",
            "E_PRODUCT_NAMED_FIELD_REQUIRED", "E_PRODUCT_FIELD_UNKNOWN", "E_PRODUCT_FIELD_MISSING",
            "E_RUNTIME_TYPE_MISMATCH", "E_BYTES_ARGUMENT_BINDING", "E_BYTES_LITERAL_INVALID",
            "E_TYPE_MISMATCH", "E_CALL_POSITIONAL_ARGUMENT_EXCESS"] {
            if self.message.starts_with(code) { return code; }
        }
        if self.message.starts_with("E_V25_IF_SURFACE:") {
            return "E_V25_IF_SURFACE";
        }
        if self
            .message
            .starts_with("E_V25_DEFINITION_MIGRATION_REQUIRED:")
        {
            return "E_V25_DEFINITION_MIGRATION_REQUIRED";
        }
        if self.message.starts_with("E_PARSE_UNEXPECTED_TOKEN:") {
            return "E_PARSE_UNEXPECTED_TOKEN";
        }
        if self.message.starts_with("E_PARSE_EXPECTED_TARGET:") {
            return "E_PARSE_EXPECTED_TARGET";
        }
        if self.message.starts_with("E_CHAEBI_IN_LOOP:") {
            return "E_CHAEBI_IN_LOOP";
        }
        if self.message.starts_with("E_BOIM_LEGACY_REMOVED:") {
            return "E_BOIM_LEGACY_REMOVED";
        }
        if self.message.starts_with("E_BOIM_EMPTY_PACK:") {
            return "E_BOIM_EMPTY_PACK";
        }
        if self.message.starts_with("E_BOIM_DUPLICATE_FIELD:") {
            return "E_BOIM_DUPLICATE_FIELD";
        }
        if self.message.starts_with("E_BOIM_FIXED_BINDING_FORBIDDEN:") {
            return "E_BOIM_FIXED_BINDING_FORBIDDEN";
        }
        if self.message.starts_with("E_BOIM_FIELD_NAME_REQUIRED:") {
            return "E_BOIM_FIELD_NAME_REQUIRED";
        }
        if self.message.starts_with("E_SEED_NAME_CONFLICT_HA:") {
            return "E_SEED_NAME_CONFLICT_HA";
        }
        if self.message.starts_with("PIPE-FLOW-INJECT-AMBIGUOUS:") {
            return "PIPE-FLOW-INJECT-AMBIGUOUS";
        }
        if self.message.starts_with("E_CALL_TAIL_AMBIGUOUS:") {
            return "E_CALL_TAIL_AMBIGUOUS";
        }
        if self.message.starts_with("E_CURRENT_ITEM_AMBIGUOUS:") {
            return "E_CURRENT_ITEM_AMBIGUOUS";
        }
        if self.message.starts_with("E_CURRENT_ITEM_NO_REQUIRED_PIN:") {
            return "E_CURRENT_ITEM_NO_REQUIRED_PIN";
        }
        if self.message.starts_with("E_CURRENT_ITEM_TYPE_MISMATCH:") {
            return "E_CURRENT_ITEM_TYPE_MISMATCH";
        }
        if self.message.starts_with("E_CURRENT_ITEM_OWNERSHIP_UNSAFE:") {
            return "E_CURRENT_ITEM_OWNERSHIP_UNSAFE";
        }
        if self.message.starts_with("E_CALL_REQUIRED_PIN_MISSING:") {
            return "E_CALL_REQUIRED_PIN_MISSING";
        }
        if self
            .message
            .starts_with("E_FIELD_POSSESSIVE_SURFACE_FORBIDDEN:")
        {
            return "E_FIELD_POSSESSIVE_SURFACE_FORBIDDEN";
        }
        if self.message.starts_with("E_FIELD_MISSING:") {
            return "E_FIELD_MISSING";
        }
        if self.message.starts_with("E_FIELD_TARGET_TYPE:") {
            return "E_FIELD_TARGET_TYPE";
        }
        if self
            .message
            .starts_with("E_NATURAL_FOREACH_BINDER_NAME_REQUIRED:")
        {
            return "E_NATURAL_FOREACH_BINDER_NAME_REQUIRED";
        }
        if self
            .message
            .starts_with("E_NATURAL_FOREACH_COLON_FORBIDDEN:")
        {
            return "E_NATURAL_FOREACH_COLON_FORBIDDEN";
        }
        if self.message.starts_with("E_PARSE_CALL_JOSA_AMBIGUOUS:") {
            return "E_PARSE_CALL_JOSA_AMBIGUOUS";
        }
        if self.message.starts_with("E_PARSE_CALL_PIN_DUPLICATE:") {
            return "E_PARSE_CALL_PIN_DUPLICATE";
        }
        if self.message.contains("조사 '")
            && self.message.contains("모호합니다")
            && self.message.contains("값:핀")
        {
            return "E_PARSE_CALL_JOSA_AMBIGUOUS";
        }
        if self.message.contains("핀 '") && self.message.contains("인자가 중복되었습니다")
        {
            return "E_PARSE_CALL_PIN_DUPLICATE";
        }
        if self
            .message
            .contains("`미루기` 대입은 `덩이 {}` 안에서만 사용할 수 있습니다")
        {
            return "E_PARSE_DEFERRED_ASSIGN_OUTSIDE_BEAT";
        }
        "E_PARSE"
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "파서 오류: {}", self.message)
    }
}

impl std::error::Error for ParseError {}

#[cfg(test)]
mod message_sender_depth_tests {
    use super::*;

    #[test]
    fn nested_possessives_are_payload_not_sender_in_both_directions() {
        for payload in [
            r#"((양=((차림["첫글"])의 첫번째)) 배달요청)"#,
            r#"((양=((((차림["의"])의 첫번째)))) 배달요청)"#,
            r#"((양="의") 배달요청)"#,
        ] {
            for prefix in ["", "(문)의 "] {
                for text in [
                    format!("솔 <~ {prefix}{payload}."),
                    format!("{prefix}{payload} ~> 솔."),
                ] {
                    let mut parser = Parser::new_v25_with_mode(
                        Lexer::new(&text).tokenize().unwrap(), ParseMode::Strict,
                    );
                    parser.source = text.clone();
                    let stmt = parser.parse_stmt(false).unwrap_or_else(|error| panic!("{text}: {error}"));
                    let Stmt::Send { sender, payload: value, receiver, .. } = stmt else {
                        panic!("{text}");
                    };
                    assert_eq!(sender.is_some(), !prefix.is_empty(), "{text}");
                    if let Some(sender) = sender {
                        assert!(matches!(sender.kind, ExprKind::Var(ref name) if name == "문"), "{text}");
                    }
                    assert!(matches!(receiver.kind, ExprKind::Var(ref name) if name == "솔"), "{text}");
                    let span = value.source_group_span.unwrap_or(value.span);
                    assert_eq!(&text[span.start..span.end], payload, "{text}");
                }
            }
        }
    }

    #[test]
    fn quoted_korean_particle_in_japanese_and_english_messages_is_text() {
        for text in [
            r#"#!日本語
店 <~ ((量=((列["의"]) 先頭)) 配達)."#,
            r#"#!日本語
((量="의") 配達) ~> 店."#,
        ] {
            let syntax = crate::ddl::CheckedJ1Profile::resolve(crate::ddl::J1_SOURCE_PROFILE).unwrap();
            let program = Parser::parse_j1_v25_with_mode(text, "sender.ddn", syntax, ParseMode::Strict)
                .unwrap_or_else(|error| panic!("{text}: {error}"));
            assert!(matches!(&program.root_stmts[..], [Stmt::Send { sender: None, .. }]), "{text}");
        }
        for text in [
            r#"#!English
store <~ ((amount="의") delivery)."#,
            r#"#!English
((amount="의") delivery) ~> store."#,
        ] {
            let program = Parser::parse_english_show_trial(text, "sender.ddn", ParseMode::Strict)
                .unwrap_or_else(|error| panic!("{text}: {error}"));
            assert!(matches!(&program.root_stmts[..], [Stmt::Send { sender: None, .. }]), "{text}");
        }
    }
}

#[cfg(test)]
mod wo09_signed_min_tests {
    use super::*;
    use crate::lexer::Lexer;

    fn expression(source: &str) -> Expr {
        let mut parser = Parser::new(Lexer::new(source).tokenize().unwrap());
        let result = parser.parse_unary().unwrap();
        assert!(matches!(parser.current().kind, TokenKind::Eof));
        result
    }

    #[test]
    fn wo09_signed_min_keeps_ordinary_negative_ast_and_primary_tail() {
        let ordinary = expression("-0.5");
        let ExprKind::Infix { left, op, right } = ordinary.kind else { panic!("ordinary negative AST changed") };
        assert_eq!(op, "-");
        assert!(matches!(left.kind, ExprKind::Literal(Literal::Fixed64(v)) if v.raw_i64() == 0));
        assert!(matches!(right.kind, ExprKind::Literal(Literal::Fixed64(v)) if v.raw_i64() == 1i64 << 31));
        for source in ["-2147483648", "(-2147483648)"] {
            assert!(matches!(expression(source).kind, ExprKind::Literal(Literal::Fixed64(v)) if v.raw_i64() == i64::MIN));
        }
        let ExprKind::Suffix { value, at } = expression("-2147483648@m").kind else { panic!("unit suffix lost") };
        assert!(matches!(value.kind, ExprKind::Literal(Literal::Fixed64(v)) if v.raw_i64() == i64::MIN));
        assert!(matches!(at, AtSuffix::Unit(ref unit) if unit == "m"));
        assert!(matches!(expression("-2147483648 아님").kind, ExprKind::Call { ref func, .. } if func == "아님"));
        let ExprKind::Infix { left, op, right } = expression("- -2147483648").kind else { panic!("outer negation lost") };
        assert_eq!(op, "-");
        assert!(matches!(left.kind, ExprKind::Literal(Literal::Fixed64(v)) if v.raw_i64() == 0));
        assert!(matches!(right.kind, ExprKind::Literal(Literal::Fixed64(v)) if v.raw_i64() == i64::MIN));
    }
}

#[cfg(test)]
mod wo24_incomplete_expression_tests {
    #[test]
    fn wo24_incomplete_expression_eof_rejects_without_recursing() {
        for raw in ["x <- (", "값 <- (", "값 := (", "값 <- ((", "값 <- [", "값 <- {"] {
            for suffix in ["", "\n"] {
                let source = format!("{raw}{suffix}");
                let error = crate::parse_v25(&source, "incomplete.ddn").unwrap_err();
                assert_eq!(error.code(), "E_PARSE", "{source:?}: {error:?}");
                assert!(error.span.start <= error.span.end && error.span.end <= source.len());
                assert!(source.is_char_boundary(error.span.start) && source.is_char_boundary(error.span.end));
            }
        }
    }

    #[test]
    fn wo24_existing_incomplete_errors_and_complete_expressions_remain_supported() {
        for source in ["(", "(1", "값 <- (1", "\"가\" 보여주기("] {
            assert_eq!(crate::parse_v25(source, "existing.ddn").unwrap_err().code(), "E_PARSE");
        }
        for source in ["값 <- (1 + 2).", "값 <- ((1 + 2))."] {
            crate::parse_v25(source, "complete.ddn").unwrap();
        }
    }
}

mod statements;

mod elaboration;

mod contracts_literals;

mod expressions;
mod progression_particles;
mod attached_names;

mod callables;
mod piecewise;
mod closed_sum_results;
mod retired_forms;
#[cfg(test)]
mod sam_name_tests;

#[cfg(test)]
mod required_call_tests;
mod beginner_hints;
mod particle_hints;
pub(crate) mod logic_callable;
pub use logic_callable::{RegisteredLogicCallableContext,ResolvedLogicCall};

#[cfg(test)]
mod multilang_first_tests {
    use super::*;
    use std::sync::Arc;
    pub const ORIGINAL: &str = "(총액합하다=총액합하다) 드러냄.\n(금액:나눔수~에, 세액:나눔수~을~를) 총액합하다{총액합하기}:나눔수:셈씨 := { 총액합하다 <- 금액 + 세액. }.\n";
    pub const DDL: &str = "#!日本語\n(金額:有理数~に, 税額:有理数~を) 合計する:有理数:関数 :={...}.\n";
    const CALL: &str = "#!日本語\n金額:有理数 := (金額=(100,1) 有理数, 税額=(10,1) 有理数) 合計する.\n";

    fn context(ddl: &str) -> Result<Arc<RegisteredFirstCallableContext>, ParseError> {
        let public = crate::parse_module_directive_frontdoor_with_mode(ORIGINAL, "세금.ddn", ParseMode::Strict,
            &crate::ModuleDirectiveContext::default().with_public_definitions(["총액합하다"])).unwrap();
        RegisteredFirstCallableContext::from_public_and_ddl(public, ddl, "세금.일본어.ddl", "language-profile:ja", 1).map(Arc::new)
    }

    #[test]
    fn multilang_first_common_ddl_parser_preserves_source_and_has_no_executable_projection_body() {
        let context = context(DDL).unwrap();
        assert!(context.projection.body.is_none());
        assert!(context.original.declaration_program.as_ref().unwrap().items.iter().all(|TopLevelItem::SeedDef(seed)| seed.body.is_some()));
        let binding = crate::ddl::bind_first_callable_ja_declaration(&context.original, "language-profile:ja", 1).unwrap();
        let tokens = Lexer::with_first_callable_registration(DDL, &binding).unwrap().tokenize().unwrap();
        for token in tokens.iter().filter(|token| !matches!(token.kind, TokenKind::Eof)) {
            assert_eq!(&DDL[token.span.start..token.span.end], token.raw);
        }
        assert_eq!(context.ddl_source(), DDL);
        assert_eq!(context.projection.params[0].josa_list, ["に"]);
    }

    #[test]
    fn multilang_first_scoped_binding_keeps_local_names_and_original_definition_candidates() {
        let context = context(DDL).unwrap();
        let program = Parser::parse_with_first_callable_context(CALL, "利用.ddn", context.clone()).unwrap();
        assert_eq!(program.origin.source, CALL);
        let TopLevelItem::SeedDef(original) = &context.original.declaration_program.as_ref().unwrap().items[0];
        let TopLevelItem::SeedDef(actual) = &program.items[0];
        assert_eq!(actual.id, original.id);
        assert_eq!(actual.params[0].id, original.params[0].id);
        assert_eq!(actual.params[1].id, original.params[1].id);
        let Stmt::Definition { name, value, type_ref, .. } = &program.root_stmts[0] else { panic!("definition"); };
        assert_eq!(name, "金額"); // a local binder is not the public pin
        assert_eq!(*type_ref, TypeRef::Named("나눔수".into()));
        let ExprKind::Call { func, args } = &value.kind else { panic!("call"); };
        assert_eq!(func, &original.canonical_name);
        assert_eq!(args[0].resolved_pin.as_deref(), Some("금액"));
        assert_eq!(args[1].resolved_pin.as_deref(), Some("세액"));
        assert_eq!(program.origin.authored_call_candidates.get(&value.id), Some(&vec![original.id]));
    }

    #[test]
    fn multilang_first_ddl_refuses_partial_projection_actual_body_and_unsupported_forms() {
        for ddl in [DDL.replace(", 税額:有理数~を", ""), DDL.replace("{...}", "{ 合計する. }"),
            DDL.replace("金額:有理数", "金額:関数"), DDL.replace("合計する:", "合計する{合計する}:"),
            format!("{DDL}{DDL}"), DDL.replace("#!日本語", "#!ja")] {
            assert!(context(&ddl).is_err(), "{ddl}");
        }
    }

    #[test]
    fn multilang_first_refuses_unknown_fullwidth_and_language_fallback_with_utf8_spans() {
        let context = context(DDL).unwrap();
        for source in [CALL.replace("100", "１００"), CALL.replace("合計する", "合計する余"),
            CALL.replace("有理数", "rational"), CALL.replace("税額", "세액"), format!("{CALL}#!日本語\n")] {
            assert!(Parser::parse_with_first_callable_context(&source, "利用.ddn", context.clone()).is_err(), "{source}");
        }
        let source = CALL.replace("\n金額", "\r\n// 😀\r\n余金額");
        let failure = Parser::parse_with_first_callable_context(&source, "利用.ddn", context).unwrap_err();
        assert_eq!(failure.span.start, source.find('余').unwrap());
        assert_eq!(&source[failure.span.start..failure.span.end], "余");
    }

    #[test]
    fn multilang_first_common_required_pin_and_unknown_pin_rejections() {
        let context = context(DDL).unwrap();
        for source in [CALL.replace(", 税額=(10,1) 有理数", ""),
            CALL.replace("税額=(10,1)", "有理数=(10,1)"),
            CALL.replace("税額=(10,1)", "金額=(10,1)")] {
            assert!(Parser::parse_with_first_callable_context(&source, "利用.ddn", context.clone()).is_err(), "{source}");
        }
        for (source, path) in [(DDL, "세금.ddl"), (CALL, "利用.ddn")] {
            let unregistered = crate::parse_v25(source, path).unwrap_err();
            assert!(unregistered.message.contains("E_MULTILANG_HEADER_UNSUPPORTED"));
        }
    }
}

#[cfg(test)]
mod r14_closed_profile_activation_tests {
use super::*;
const ORIGINAL:&str="(총액합하다=총액합하다) 드러냄.\n(금액:나눔수~에, 세액:나눔수~을~를)\n총액합하다{총액합하기}:나눔수:셈씨 := {\n    총액합하다 <- 금액 + 세액.\n}.\n";
const DDL:&str="#!日本語\n(金額:有理数~に, 税額:有理数~を)\n合計する:有理数:関数 :={...}.\n";

 fn context()->std::sync::Arc<RegisteredFirstCallableContext>{
  let public=crate::parse_module_directive_frontdoor_with_mode(ORIGINAL,"세금.ddn",ParseMode::Strict,&crate::ModuleDirectiveContext::default().with_public_definitions(["총액합하다"])).unwrap();
  let base=RegisteredFirstCallableContext::from_public_and_ddl(public,DDL,"세금.ddl","language-profile:ja",1).unwrap();
  std::sync::Arc::new(base.with_module_activation(crate::ddl::issued_first_callable_profile().unwrap(),crate::module_directive::ModuleDirectiveEntry{local_name:"세금".into(),target:"./세금".into()}).unwrap())
 }
 fn source()->String{format!("#!日本語\n(세금=\"./세금\", 옮김=(대상말씨=\"日本語\", 대상판본=\"{}\")) 쓰임.\n金額 <- (金額=(100,1) 有理数, 税額=(10,1) 有理数) 合計する.\n",crate::ddl::issued_first_callable_profile().unwrap().version())}
 #[test]fn r14_real_registry_exact_and_legacy_labels_refuse(){
  let p=crate::ddl::issued_first_callable_profile().unwrap();assert!(p.identity().starts_with("language-profile:"));assert_ne!(p.identity(),"language-profile:ja");
  crate::ddl::lookup_first_callable_profile(p.identity(),p.version(),p.content_sha256(),p.registration_revision()).unwrap();
  for (id,v,h,rev) in [("language-profile:ja",p.version(),p.content_sha256(),1),(p.identity(),"first-callable-ja-r1",p.content_sha256(),1),(p.identity(),p.version(),"0000000000000000000000000000000000000000000000000000000000000000",1),(p.identity(),p.version(),p.content_sha256(),0)]{
   assert!(crate::ddl::lookup_first_callable_profile(id,v,h,rev).is_err());
  }
  for name in ["ja","日本語 ","日本","English"]{assert!(crate::ddl::resolve_first_callable_profile_name(name,p.version()).is_err());}
 }
 #[test]fn r14_module_activation_uses_common_body_and_canon(){
  let ctx=context();let raw=source();let program=Parser::parse_with_first_callable_context(&raw,"利用.ddn",ctx.clone()).unwrap();assert_eq!(program.origin.source,raw);assert_eq!(program.root_stmts.len(),1);assert_eq!(program.items.len(),1);
  let canon=crate::canonicalizer::canonicalize_first_callable_registered_source(&program,&ctx).unwrap();assert!(canon.contains("옮김="));assert!(canon.starts_with("#!日本語\n"));Parser::parse_with_first_callable_context(&canon,"正本.ddn",ctx).unwrap();
 }

 #[test]fn r14_korean_entry_japanese_call_preserves_raw_and_rejects_unregistered_surface(){
  let ctx=context();let prefix=source().lines().nth(1).unwrap().to_string();
  let raw=format!("{prefix}\n실행:움직씨 := {{ ((金額=(100,1) 有理数, 税額=(10,1) 有理数) 合計する) 보여주기. }}.\n");
  let program=Parser::parse_with_first_callable_context(&raw,"main.ddn",ctx.clone()).unwrap();
  assert_eq!(program.origin.source,raw);assert!(program.root_stmts.is_empty());assert_eq!(program.items.len(),2);
  let entry=program.items.iter().find_map(|TopLevelItem::SeedDef(seed)|(seed.canonical_name=="실행").then_some(seed)).unwrap();
  assert_eq!(&raw[entry.span.start..entry.span.end],"실행:움직씨 := { ((金額=(100,1) 有理数, 税額=(10,1) 有理数) 合計する) 보여주기. }.");
  let canon=crate::canonicalizer::canonicalize_first_callable_registered_source(&program,&ctx).unwrap();
  assert!(canon.contains("움직씨"));assert!(canon.contains("合計する"));assert!(!canon.contains("총액합하다"));assert!(!canon.starts_with("#!日本語"));
  Parser::parse_with_first_callable_context(&canon,"main.ddn",ctx.clone()).unwrap();
  assert!(crate::parse_v25_with_mode(&raw,"main.ddn",ParseMode::Strict).is_err());
  for bad in [raw.replace("合計する","未登録"),raw.replace("(100,1)","（100,1）"),raw.replace("税額=","余分="),raw.replace("실행:움직씨","실행:셈씨"),raw.replace("움직씨 := {","움직씨 := { 0 보여주기."),raw.replace("대상판본=\"1\"","대상판본=\"latest\"")]{
   assert!(Parser::parse_with_first_callable_context(&bad,"main.ddn",ctx.clone()).is_err(),"{bad}");
  }
 }
 #[test]fn r14_missing_duplicate_wrong_profile_module_and_bad_pin_refuse(){
  let ctx=context();let raw=source();let prefix=raw.lines().nth(1).unwrap();for bad in [raw.replace(prefix,""),raw.replace("./세금","./다른모듈"),raw.replace("대상판본=\"1\"","대상판본=\"latest\""),raw.replace(", 税額=(10,1) 有理数",""),raw.replace(prefix,&format!("{prefix}\n{prefix}"))]{assert!(Parser::parse_with_first_callable_context(&bad,"利用.ddn",ctx.clone()).is_err(),"{bad}");}
 }
}


/// A 고름씨 branch without values may be written with its arm condition
/// attached, as in `$빔なら {`. Only a branch directly before the arm body is
/// split, so a branch whose own name ends the same way keeps its name.
fn split_attached_j1_arm_conditions(tokens: &mut Vec<Token>, condition: &str) {
    let mut index = 0;
    while index + 1 < tokens.len() {
        let before_body = matches!(tokens[index + 1].kind, TokenKind::LBrace);
        let token = &mut tokens[index];
        index += 1;
        let TokenKind::BranchRole(name) = &mut token.kind else { continue; };
        if !before_body || !token.raw.ends_with(condition) { continue; }
        let Some(kept) = name.strip_suffix(condition).filter(|kept| !kept.is_empty()).map(str::to_owned) else { continue; };
        *name = kept;
        token.raw.truncate(token.raw.len() - condition.len());
        let end = token.span.end;
        token.span.end = end - condition.len();
        let marker = Token {
            kind: TokenKind::Ident(condition.to_owned()),
            span: crate::lexer::Span::new(end - condition.len(), end),
            raw: condition.to_owned(),
        };
        tokens.insert(index, marker);
        index += 1;
    }
}

/// J1 role resolution operates on shared tokens, never translated source text.
// Trial 2252. Resolve only the eight J1 structural positions, never user
// strings or a name merely because its spelling matches an instruction.
fn bind_j1_trial_structure(tokens: &mut [Token]) {
    let mut blocks: Vec<Option<&str>> = Vec::new();
    let mut head = None;
    for i in 0..tokens.len() {
        match tokens[i].kind {
            TokenKind::LBrace => {
                blocks.push(head.take());
                continue;
            }
            TokenKind::RBrace => {
                blocks.pop();
                continue;
            }
            TokenKind::Ident(_) | TokenKind::Josa(_) => {}
            _ => continue,
        }
        let next = tokens.get(i + 1).map(|t| &t.kind);
        let previous = i.checked_sub(1).and_then(|p| tokens.get(p)).map(|t| &t.kind);
        let initial = i == 0 || matches!(previous, Some(TokenKind::Dot));
        let field = matches!(previous, Some(TokenKind::LBrace | TokenKind::Dot))
            && matches!(next, Some(TokenKind::Colon | TokenKind::Equals));
        let key = match tokens[i].raw.as_str() {
            word if word == JA.setting && blocks.is_empty() && initial && matches!(next, Some(TokenKind::LBrace)) => {
                head = Some(KO.setting);
                KO.setting
            }
            word if word == JA.setup && blocks.is_empty() && initial && matches!(next, Some(TokenKind::LBrace)) => {
                head = Some(KO.setup);
                KO.setup
            },
            word if word == JA.guide && field && blocks.last() == Some(&Some(KO.setting)) => KO.guide,
            word if word == JA.step_count && field && blocks.last() == Some(&Some(KO.setting)) => KO.step_count,
            word if word == JA.step && blocks.is_empty() && matches!(previous, Some(TokenKind::LParen))
                && matches!(next, Some(TokenKind::RParen))
                && tokens.get(i + 2).is_some_and(|t| t.raw == JA.each)
                && tokens.get(i + 3).is_some_and(|t| matches!(t.kind, TokenKind::LBrace)) => KO.step,
            word if word == JA.adjust && (matches!(previous, Some(TokenKind::RParen))
                || (blocks.last() == Some(&Some(KO.setup))
                    && matches!(previous, Some(TokenKind::Integer(_) | TokenKind::Float(_)))
                    && i >= 2 && matches!(tokens[i-2].kind, TokenKind::Define)))
                && matches!(next, Some(TokenKind::LBrace)) => {
                head = Some(KO.adjust);
                KO.adjust
            }
            word if word == JA.range && field && blocks.last() == Some(&Some(KO.adjust)) => KO.range,
            word if word == JA.stride && field && blocks.last() == Some(&Some(KO.adjust)) => KO.stride,
            _ => continue,
        };
        tokens[i].kind = TokenKind::Ident(key.into());
        tokens[i].raw = key.into();
    }
}

pub(crate) fn j1_role_tokens(source:&str,profile:crate::ddl::CheckedJ1Profile)->Result<Vec<Token>,ParseError>{
    let mut tokens = Lexer::tokenize_j1_source(source, profile)
        .map_err(|(error, span)| ParseError { span: Span::new(span.start, span.end), message: error.message })?;
    bind_j1_trial_structure(&mut tokens);
    let (procedure, retired_procedure) = crate::dialect::changed_j1_term("움직씨")
        .expect("the J1 procedure term is registered in the dialect table");
    let (then, _) = crate::dialect::j1_role_term("이면")
        .expect("the J1 conditional term is registered in the dialect table");
    let (otherwise, retired_otherwise) = crate::dialect::changed_j1_term("아니면")
        .expect("the J1 otherwise term is registered in the dialect table");
    let (stop, retired_stop) = crate::dialect::changed_j1_term("멈추기")
        .expect("the J1 break term is registered in the dialect table");
    let (repeat, retired_repeat) = crate::dialect::changed_j1_term("되풀이")
        .expect("the J1 repeat term is registered in the dialect table");
    let heading = |role| {
        crate::dialect::j1_role_term(role)
            .and_then(|(term, _)| term.strip_suffix(':'))
            .expect("the J1 block heading is registered with a colon")
    };
    let repeat_head = heading("되풀이:");
    let foreach_head = heading("대해:");
    let choose_head = heading("고르기:");
    let try_head = heading("해보고:");

    let (sum, retired_sum) = crate::dialect::changed_j1_term("고름씨")
        .expect("the J1 sum declaration term is registered in the dialect table");
    let (delay, retired_delay) = crate::dialect::changed_j1_term("갈래씨")
        .expect("the J1 delayed declaration term is registered in the dialect table");
    let (sum_match, retired_sum_match) = crate::dialect::changed_j1_term("따라")
        .expect("the J1 sum-match term is registered in the dialect table");
    split_attached_j1_arm_conditions(&mut tokens, then);
    for index in 0..tokens.len(){
        let token = &tokens[index];
        let authored = source.get(token.span.start..token.span.end).unwrap_or("");
        let role = match token.kind {
            TokenKind::KwBoyeojugi => Some((KO.show, JA.show)),
            TokenKind::KwSemssi => Some((KO.function, JA.function)),
            TokenKind::KwUmjikssi => Some(("움직씨", procedure)),
            TokenKind::KwMajeumyeon => Some(("이면", then)),
            TokenKind::KwAniramyeon => Some(("아니면", otherwise)),
            TokenKind::KwMeomchugi => Some(("멈추기", stop)),
            TokenKind::KwBanbok => Some(("되풀이", repeat)),
            TokenKind::KwGallaessi if token.raw == "고름씨" => Some(("고름씨", sum)),
            TokenKind::KwGallaessi => Some(("갈래씨", delay)),
            TokenKind::KwDaehae => Some(("대해", foreach_head)),
            TokenKind::KwGoreugi => Some(("고르기", choose_head)),
            TokenKind::KwHaebogo => Some(("해보고", try_head)),
            TokenKind::KwNeuljikeobogo => crate::dialect::j1_role_term("늘지켜보고").map(|(term, _)| ("늘지켜보고", term)),
            TokenKind::KwJeonjehae => crate::dialect::j1_role_term("바탕으로").map(|(term, _)| ("바탕으로", term)),
            TokenKind::KwBojanghago => crate::dialect::j1_role_term("다짐하고").map(|(term, _)| ("다짐하고", term)),
            _ => None,
        };
        if let Some((original, replacement)) = role {
            if authored.chars().any(|ch| matches!(ch, '가'..='힣')) {
                return Err(ParseError {
                    span: Span::new(token.span.start, token.span.end),
                    message: format!("E_J1_UNREGISTERED_SURFACE: 「{authored}」は日本語の基本語として登録されていません。「{replacement}」を使ってください（{original}）"),
                });
            }
        }
        let TokenKind::Ident(_)=&tokens[index].kind else{continue};
        let colon=index>0&&matches!(tokens[index-1].kind,TokenKind::Colon);
        if colon && tokens[index].raw == retired_procedure {
            return Err(ParseError {
                span: Span::new(tokens[index].span.start, tokens[index].span.end),
                message: format!("E_J1_RETIRED_TERM: 「{retired_procedure}」は「{procedure}」に変わりました"),
            });
        }
        let after_value=index>0&&matches!(tokens[index-1].kind,TokenKind::RParen|TokenKind::RBracket);
        let expression_end=index>0&&matches!(tokens[index-1].kind,TokenKind::RParen|TokenKind::RBracket|TokenKind::Ident(_)|TokenKind::Josa(_)|TokenKind::Integer(_)|TokenKind::Float(_)|TokenKind::StringLit(_));
        let next=tokens.get(index+1).map(|t|&t.kind);
        let word = tokens[index].raw.as_str();
        let in_then_slot = word == then && index > 0
            && matches!(tokens[index - 1].kind, TokenKind::RParen | TokenKind::RBrace)
            && matches!(next, Some(TokenKind::LBrace));
        let in_else_slot = matches!(word, w if w == otherwise || w == retired_otherwise)
            && matches!(next, Some(TokenKind::LBrace | TokenKind::LParen))
            && j1_follows_then_body(&tokens[..index]);
        if in_else_slot && word == retired_otherwise {
            return Err(ParseError {
                span: Span::new(tokens[index].span.start, tokens[index].span.end),
                message: format!("E_J1_RETIRED_TERM: 「{retired_otherwise}」は「{otherwise}」に変わりました"),
            });
        }
        let statement_start = index == 0
            || matches!(tokens[index - 1].kind, TokenKind::LBrace | TokenKind::Dot);
        let in_stop_slot = statement_start && matches!(next, Some(TokenKind::Dot))
            && (word == stop || word == retired_stop);
        let in_repeat_slot = statement_start && matches!(next, Some(TokenKind::LBrace))
            && (word == repeat || word == retired_repeat);
        let colon_body = matches!(next, Some(TokenKind::Colon))
            && tokens.get(index + 2).is_some_and(|token| matches!(token.kind, TokenKind::LBrace));
        let repeat_heading = statement_start && word == repeat_head && colon_body;
        let foreach_heading = !statement_start && word == foreach_head && colon_body;
        let choose_heading = statement_start && word == choose_head
            && matches!(next, Some(TokenKind::Colon))
            && (colon_body || tokens.get(index + 2..index + 5).is_some_and(|tail| {
                matches!(tail[0].raw.as_str(), word if word == otherwise || word == retired_otherwise || word == "아니면")
                    && matches!(tail[1].kind, TokenKind::Colon)
                    && matches!(tail[2].kind, TokenKind::LBrace)
            }));
        let try_heading = !statement_start && word == try_head && colon_body;
        let in_sum_match_slot = (word == sum_match || word == retired_sum_match)
            && matches!(next, Some(TokenKind::LBrace))
            && (expression_end || (index > 0
                && matches!(tokens[index - 1].kind, TokenKind::BranchRole(_))));
        let old_sum = retired_sum.split('/').any(|spelling| spelling == word);
        let in_sum_slot = colon && (word == sum || old_sum)
            && matches!(next, Some(TokenKind::Define))
            && matches!(tokens.get(index + 2).map(|t| &t.kind), Some(TokenKind::LBrace));
        let old_delay = retired_delay.split('/').any(|spelling| spelling == word);
        let in_delay_slot = colon && (word == delay || old_delay)
            && matches!(next, Some(TokenKind::Define))
            && matches!(tokens.get(index + 2).map(|t| &t.kind), Some(TokenKind::LBrace));
        let replacement = if in_sum_slot && old_sum {
            Some(sum)
        } else if in_delay_slot && old_delay {
            Some(delay)
        } else if in_stop_slot && word == retired_stop {
            Some(stop)
        } else if in_repeat_slot && word == retired_repeat {
            Some(repeat)
        } else {
            None
        };
        if let Some(replacement) = replacement {
            return Err(ParseError {
                span: Span::new(tokens[index].span.start, tokens[index].span.end),
                message: format!("E_J1_RETIRED_TERM: 「{word}」は「{replacement}」に変わりました"),
            });
        }
        let kind=match word {
            _ if in_stop_slot => Some(TokenKind::KwMeomchugi),
            _ if in_repeat_slot || repeat_heading => Some(TokenKind::KwBanbok),
            _ if foreach_heading => Some(TokenKind::KwDaehae),
            _ if choose_heading => Some(TokenKind::KwGoreugi),
            _ if try_heading => Some(TokenKind::KwHaebogo),
            _ if in_sum_slot || in_delay_slot => Some(TokenKind::KwGallaessi),
            _ if in_sum_match_slot => Some(TokenKind::Ident("따라".into())),
            _ if in_else_slot => Some(TokenKind::KwAniramyeon),
            _ if in_then_slot => Some(TokenKind::KwMajeumyeon),
            word if colon && word == procedure => Some(TokenKind::KwUmjikssi),
            word if word == JA.function && colon=>Some(TokenKind::KwSemssi),
            word if word == JA.rational && (colon || after_value)=>Some(TokenKind::Ident(KO.rational.into())),
            word if word == JA.boolean && colon=>Some(TokenKind::Ident(KO.boolean.into())),
            word if word == JA.integer && colon=>Some(TokenKind::Ident(KO.integer.into())),
            word if word == JA.list && matches!(next,Some(TokenKind::LBracket))=>{
                Some(TokenKind::Ident(KO.list.into()))
            },
            word if word == JA.show && expression_end&&matches!(next,Some(TokenKind::Dot))=>{
                Some(TokenKind::KwBoyeojugi)
            },
            _=>None,
        };
        if let Some(kind) = kind {
            tokens[index].kind = kind;
            if in_else_slot {
                tokens[index].raw = "아니면".into();
            } else if in_then_slot {
                tokens[index].raw = "이면".into();
            } else if in_sum_slot {
                tokens[index].raw = "고름씨".into();
            } else if in_delay_slot {
                // The Korean parser rejects the old 갈래씨 declaration in this
                // position. Retain that decision rather than treating it as 고름씨.
                tokens[index].raw = "갈래씨".into();
            }
        }
    }Ok(tokens)
}
fn j1_follows_then_body(prefix: &[Token]) -> bool {
    if !matches!(prefix.last().map(|token| &token.kind), Some(TokenKind::RBrace)) {
        return false;
    }
    let mut depth = 0usize;
    for (index, token) in prefix.iter().enumerate().rev() {
        match token.kind {
            TokenKind::RBrace => depth += 1,
            TokenKind::LBrace => {
                depth -= 1;
                if depth == 0 {
                    return index > 0 && matches!(prefix[index - 1].kind, TokenKind::KwMajeumyeon);
                }
            }
            _ => {}
        }
    }
    false
}

impl Parser {
    /// Shared declaration-only grammar for a producer-selected J1 DDL text.
    /// Parsing returns syntax, never an exported library or activation authority.
    /// The owner must still validate the complete Definition/Pin/type denominator.
    pub fn parse_j1_ddl_declarations(source:&str,path:&str,profile:crate::ddl::CheckedJ1Profile)
        ->Result<Vec<SeedDef>,ParseError>{
        if source.len()>16384||!(path.ends_with(".ddl")||path.ends_with(".옮김")){
            return Err(ParseError{span:Span::new(0,0),message:"E_DDL_DECLARATION_INPUT".into()});
        }
        let tokens=j1_role_tokens(source,profile)?;
        // A DDL issues no new spelling for an existing registration.
        if let Some(token) = tokens.iter().find(|token| matches!(token.kind, TokenKind::Ident(_))
            && !unicode_normalization::is_nfc(&token.raw)) {
            return Err(ParseError {
                span: Span::new(token.span.start, token.span.end),
                message: "E_DDL_DECLARATION_INPUT: 등록 선언의 정확한 철자가 필요합니다".into(),
            });
        }
        let mut parser=Self::new_v25_with_mode(tokens,ParseMode::Strict);
        parser.source=source.into();parser.first_callable_ddl=true;
        let mut declarations=Vec::new();
        while !parser.is_at_end(){
            declarations.push(parser.parse_seed_def()?);
            if declarations.len()>128{return Err(ParseError{span:parser.current_span(),message:"E_DDL_PUBLIC_LIMIT".into()});}
        }
        Ok(declarations)
    }
    /// Declaration discovery only. Candidate spellings allow prefix syntax
    /// inspection; real graph/public owners must validate targets afterwards.
    pub fn parse_unlinked_j1_module(source:&str,path:&str,profile:crate::ddl::CheckedJ1Profile)->Result<CanonProgram,ParseError>{
        Self::parse_j1_public_original(source,path,1,profile).map(|(program,_)|program)
    }
    pub fn parse_j1_public_original(source:&str,path:&str,next_node:u64,profile:crate::ddl::CheckedJ1Profile)->Result<(CanonProgram,u64),ParseError>{
        Self::parse_j1_module_source(source,path,next_node,profile,false)
    }

    fn parse_j1_module_source(
        source:&str,path:&str,next_node:u64,profile:crate::ddl::CheckedJ1Profile,resolve_calls:bool,
    )->Result<(CanonProgram,u64),ParseError>{
        let tokens=j1_role_tokens(source,profile)?;
        let candidates=tokens.iter().filter_map(|token|match &token.kind{
            TokenKind::Ident(name)|TokenKind::Josa(name)|TokenKind::StringLit(name)=>Some(name.clone()),_=>None,
        }).collect::<Vec<_>>();
        let context=crate::module_directive::ModuleDirectiveContext::default().with_known_imports(candidates.clone()).with_public_definitions(candidates);
        let (document,tokens)=crate::module_directive::j1_module_tokens(source,path,&context,profile)?;
        let start=source.len()-document.declaration_source.len();
        let tokens=tokens.into_iter().filter(|token|token.span.start>=start).collect::<Vec<_>>();
        let shows=tokens.iter().filter(|token|matches!(token.kind,TokenKind::KwBoyeojugi)&&token.raw==JA.show).map(|token|token.span.start).collect::<Vec<_>>();
        let mut parser=Self::new_v25_with_mode(tokens,ParseMode::Strict);parser.nid=next_node;
        parser.j1_executable_type_roles = true;
        let mut program=parser.parse_program_phase(source.into(),path.into(),resolve_calls,&ModuleHeaders::default())?;
        resolve_j1_expression_roles(&mut program,&shows)?;Ok((program,parser.nid))
    }
    pub fn parse_j1_v25_with_mode(source:&str,path:&str,profile:crate::ddl::CheckedJ1Profile,mode:ParseMode)->Result<CanonProgram,ParseError>{
        let tokens=j1_role_tokens(source,profile)?;
        Self::parse_j1_tokens(source,path,tokens,mode,profile)
    }

    /// Compiler-only input. Ranges are the product-owned Korean modules
    /// already checked by the linker. Keep the consumer's original byte offsets.
    #[doc(hidden)]
    pub fn parse_j1_with_embedded_modules(
        source: &str, path: &str, profile: crate::ddl::CheckedJ1Profile, mode: ParseMode,
        ranges: &[std::ops::Range<usize>],
    ) -> Result<CanonProgram, ParseError> {
        let mut masked = source.as_bytes().to_vec();
        let mut supplied = Vec::new();
        for range in ranges {
            let text = source.get(range.clone()).ok_or_else(|| ParseError {
                span: Span::new(0, 0), message: "E_PROJECT_NAMESPACE_SPAN".into(),
            })?;
            let tokens = Lexer::new(text).tokenize().map_err(|error| ParseError {
                span: Span::new(range.start + error.pos, range.start + error.pos),
                message: error.message,
            })?;
            for mut token in tokens {
                if matches!(token.kind, TokenKind::Eof) { continue; }
                token.span.start += range.start;
                token.span.end += range.start;
                supplied.push(token);
            }
            for byte in &mut masked[range.clone()] {
                if !matches!(*byte, b'\r' | b'\n') { *byte = b' '; }
            }
        }
        let consumer = std::str::from_utf8(&masked).expect("whole source ranges replaced by ASCII");
        let mut tokens = j1_role_tokens(consumer, profile)?;
        tokens.extend(supplied);
        tokens.sort_by_key(|token| token.span.start);
        Self::parse_j1_tokens_from(source, path, tokens, mode, profile, 1, true, ranges)
    }

    /// Read standalone J1 syntax for link discovery. Module metadata and
    /// callable resolution belong to their separate admission paths.
    pub fn parse_unlinked_j1_source(
        source: &str, path: &str, profile: crate::ddl::CheckedJ1Profile,
    ) -> Result<CanonProgram, ParseError> {
        let tokens = j1_role_tokens(source, profile)?;
        Self::parse_j1_tokens_from(source, path, tokens, ParseMode::Strict, profile, 1, false, &[])
    }

    /// Imported checked definitions reserve their existing node range.
    pub fn parse_j1_linked_public_consumer(
        source: &str, path: &str, profile: crate::ddl::CheckedJ1Profile,
        context: &RegisteredPublicCallableContext,
    ) -> Result<CanonProgram, ParseError> {
        let tokens = j1_role_tokens(source, profile)?;
        Self::parse_j1_tokens_from(source, path, tokens, ParseMode::Strict, profile, context.next_node, true, &[])
    }

    pub(crate) fn parse_j1_tokens(source:&str,path:&str,tokens:Vec<Token>,mode:ParseMode,profile:crate::ddl::CheckedJ1Profile)->Result<CanonProgram,ParseError>{
        Self::parse_j1_tokens_from(source, path, tokens, mode, profile, 1, true, &[])
    }

    fn parse_j1_tokens_from(
        source: &str, path: &str, tokens: Vec<Token>, mode: ParseMode,
        profile: crate::ddl::CheckedJ1Profile, next_node: NodeId, resolve_calls: bool,
        embedded_korean_ranges: &[std::ops::Range<usize>],
    ) -> Result<CanonProgram, ParseError> {
        let show_roles=tokens.iter().filter(|t|matches!(t.kind,TokenKind::KwBoyeojugi)&&t.raw==JA.show).map(|t|t.span.start).collect::<Vec<_>>();
        let mut parser=Self::new_v25_with_mode(tokens,mode);
        parser.j1_executable_type_roles = true;
        parser.j1_embedded_korean_ranges = embedded_korean_ranges.to_vec();
        parser.nid = next_node;
        let mut program = parser.parse_program_phase(source.into(), path.into(), resolve_calls, &ModuleHeaders::default())?;
        resolve_j1_expression_roles(&mut program,&show_roles)?;Ok(program)
    }
}
#[cfg(test)]
mod public_callable_projection_tests {
    use super::*;

    #[test]
    fn r2_registered_projection_keeps_nested_source_types() {
        let source = concat!(
            "(표본:(셈수)차림, 격자:((나눔수,바른수),(나눔수,바른수)), 함수:셈수 --> 셈수) ",
            r#"F:(묶음,글)맺음:셈씨 := { F <- (묶음,글)맺음.$안됨(까닭="실패"). }."#, "\n",
        );
        let (program, next_node) = Parser::parse_public_original_tail(source, "공급.ddn", 1).unwrap();
        let TopLevelItem::SeedDef(original) = &program.items[0];
        let definition = "01".repeat(32);
        let pin_names = ["標本", "格子", "写像"];
        let pin_ids = ["02".repeat(32), "03".repeat(32), "04".repeat(32)];
        let surface = crate::ddl::SuccessorCallableSurface {
            identity: definition.clone(),
            surface: "試験供給".into(),
            pins: pin_names.iter().zip(&pin_ids).map(|(name, identity)| crate::ddl::SuccessorPinSurface {
                identity: identity.clone(), surface: (*name).into(), particle: "を".into(),
            }).collect(),
        };
        let profile = crate::ddl::SuccessorRegistryOwner::default().issue(vec![surface], &mut |bytes| {
            bytes.fill(7);
            Ok(())
        }).unwrap();
        let binding = PublicCallableBinding {
            definition, pin_identities: pin_ids.to_vec(), original: original.clone(),
            source_path: "공급.ddn".into(), source_text: source.into(),
        };
        let ddl = concat!(
            "#!日本語\n",
            "(標本:(셈수)차림~を, 格子:((나눔수,바른수),(나눔수,바른수))~を, 写像:셈수 --> 셈수~を) ",
            "試験供給:(묶음,글)맺음:関数 :={...}.\n",
        );
        let check = |text: &str| RegisteredPublicCallableContext::from_public_and_ddl(
            profile.clone(), vec![binding.clone()], text, "供給.ddl", next_node,
        );
        assert!(check(ddl).is_ok());
        for change in [
            ddl.replacen("(셈수)차림", "(바른수)차림", 1),
            ddl.replacen("나눔수,바른수", "바른수,나눔수", 1),
            ddl.replacen(" --> 셈수", " --> 수", 1),
        ] {
            assert_eq!(check(&change).unwrap_err().message, "E_DDL_PUBLIC_PIN_OWNER");
        }
        let wrong_result = ddl.replace("(묶음,글)맺음", "(글,묶음)맺음");
        assert_eq!(check(&wrong_result).unwrap_err().message, "E_DDL_PUBLIC_RESULT_TYPE");
    }
}

#[cfg(test)]
mod r31_j1_parser_tests {
    use super::*;
    fn checked_j1_mix_context(surface: &str, original_name: &str) -> std::sync::Arc<RegisteredPublicCallableContext> {
        let source = format!("(값:나눔수) {original_name}:나눔수:셈씨 := {{ {original_name} <- 값. }}.");
        let (parsed, next_node) = Parser::parse_public_original_tail(&source, "supply.ddn", 1).unwrap();
        let TopLevelItem::SeedDef(original) = &parsed.items[0];
        let definition = "01".repeat(32);
        let pin = "02".repeat(32);
        let profile = crate::ddl::SuccessorRegistryOwner::default().issue(vec![
            crate::ddl::SuccessorCallableSurface {
                identity: definition.clone(),
                surface: surface.into(),
                pins: vec![crate::ddl::SuccessorPinSurface {
                    identity: pin.clone(), surface: "値".into(), particle: "を".into(),
                }],
            },
        ], &mut |bytes| { bytes.fill(7); Ok(()) }).unwrap();
        let ddl = format!("#!日本語\n(値:有理数~を) {surface}:有理数:関数 :={{...}}.");
        let binding = PublicCallableBinding {
            definition, pin_identities: vec![pin], original: original.clone(),
            source_path: "supply.ddn".into(), source_text: source,
        };
        std::sync::Arc::new(RegisteredPublicCallableContext::from_public_and_ddl(
            profile, vec![binding], &ddl, "supply.ddl", next_node,
        ).unwrap().with_module_activation(crate::ModuleDirectiveEntry {
            local_name: "공급".into(), target: "공급".into(),
        }).unwrap().with_consumer_j1(Some(crate::ddl::CheckedJ1Profile::resolve(
            crate::ddl::J1_SOURCE_PROFILE,
        ).unwrap())))
    }

    #[test]
    fn j1_activated_ddl_preserves_the_ordinary_builtin_owner() {
        let parse = |source: &str, context: std::sync::Arc<RegisteredPublicCallableContext>| {
            let source = format!(
                "#!日本語\n(공급=공급, 옮김=(대상말씨=\"日本語\", 대상판본=\"{}\")) 쓰임.\n실행:手続き := {{ {source} }}.",
                context.profile().version(),
            );
            Parser::parse_with_public_callable_context(&source, "consumer.ddn", context)
        };
        let context = checked_j1_mix_context("試験供給", "공급계산");
        let program = parse(
            "((\"abc\") 길이) 表示. ((値=(1,1) 有理数) 공급.試験供給) 表示.",
            context.clone(),
        ).unwrap();
        assert_eq!(program.origin.registered_public_sites.len(), 2);
        let error = parse("((\"abc\") 다른공급.길이) 表示.", context.clone()).unwrap_err();
        assert_eq!(error.message, "E_MULTILANG_CALL_UNREGISTERED");
        let injected = checked_j1_mix_context("試験供給", "길이");
        let error = parse("((\"abc\") 길이) 表示.", injected.clone()).unwrap_err();
        assert!(error.message.contains("E_MULTILANG_CALL_OWNER_CONFLICT"));
        parse("((値=(1,1) 有理数) 공급.試験供給) 表示.", injected).unwrap();
    }

    #[test]
    fn j1_installed_bundle_keeps_local_callback_and_formula_literal() {
        let context = checked_j1_mix_context("試験供給", "공급계산");
        let prefix = format!("#!日本語\n(공급=공급, 옮김=(대상말씨=\"日本語\", 대상판본=\"{}\")) 쓰임.\n", context.profile().version());
        let source = format!("{prefix}(값:바른수) 정렬기준:바른수:関数 := {{ 정렬기준 <- 0 - 값. }}.\n실행:手続き := {{ (配列=차림[5,3,9], 並べ替え基準=\"정렬기준\") 並べ替える 表示. (数式=((#ascii) 수식{{x^3}}), 変数=\"x\", 点=1, 間隔=1) 中心差分 表示. ((値=(1,1) 有理数) 공급.試験供給) 表示. }}.");
        let mut program = Parser::parse_with_public_callable_context(&source, "consumer.ddn", context.clone()).unwrap();
        crate::canonicalizer::canonicalize(&mut program).unwrap();
        assert_eq!(program.origin.registered_public_sites.len(), 2);
        assert_eq!(crate::canonicalizer::canonicalize_public_callable_registered_source(&program, &context).unwrap(), source);
        for invalid in [
            format!("{prefix}다른실행:手続き := {{ 1 表示. }}. 실행:手続き := {{ 2 表示. }}."),
            format!("{prefix}(값:바른수) 정렬기준:바른수:関数 := {{ 정렬기준 <- 값. 정렬기준 <- 0. }}. 실행:手続き := {{ 1 表示. }}."),
            format!("{prefix}(값:바른수) 공급계산:바른수:関数 := {{ 공급계산 <- 값. }}. 실행:手続き := {{ 1 表示. }}."),
        ] {
            assert!(Parser::parse_with_public_callable_context(&invalid, "consumer.ddn", context.clone()).is_err());
        }
    }

    #[test]
    fn j1_length_call_in_own_result_place_keeps_registered_overload() {
        let syntax = crate::ddl::CheckedJ1Profile::resolve(crate::ddl::J1_SOURCE_PROFILE).unwrap();
        let source = concat!(
            "#!日本語\n",
            "(数:整数) 長さ:整数:関数 := {\n",
            "    長さ <- ((数) 文字列にする) 長さ.\n",
            "}.\n",
            "((1200) 長さ) 表示.\n",
            "((\"ノート\") 長さ) 表示.\n",
            "((列[500, 1200, 800]) 長さ) 表示.\n",
        );
        let program = Parser::parse_j1_v25_with_mode(source, "length.ddn", syntax, ParseMode::Strict).unwrap();
        assert!(program.origin.j1_basic_overload_targets.values().any(|name| *name == "길이"));
    }

    #[test]
    fn j1_sender_particle_hint_keeps_the_error_at_no() {
        let syntax = crate::ddl::CheckedJ1Profile::resolve(crate::ddl::J1_SOURCE_PROFILE).unwrap();
        let text = "#!日本語\n(扉)の (() 開扉) ~> 店.";
        let error = Parser::parse_j1_v25_with_mode(text, "sender.ddn", syntax, ParseMode::Strict)
            .err().expect("the sender particle must still be rejected");
        assert!(error.message.contains("「の」ではなく「의」"), "{}", error.message);
        assert_eq!(&text[error.span.start..error.span.end], "の");
    }

    #[test]
    fn j1_basic_registration_stage_one_preserves_builtin_owner() {
        assert!(crate::j1_basic_registration::j1_basic_registry_valid());
        let syntax = crate::ddl::CheckedJ1Profile::resolve(crate::ddl::J1_SOURCE_PROFILE).unwrap();
        let parse = |source: &str| Parser::parse_j1_v25_with_mode(source, "basic.ddn", syntax, ParseMode::Strict);
        let program = parse("#!日本語\n(文字列=\"ab\") 文字数 表示.").unwrap();
        let Stmt::Show { expr, .. } = &program.root_stmts[0] else { panic!("output expected") };
        let ExprKind::Call { func, args } = &expr.kind else { panic!("call expected") };
        assert_eq!(func, "글자수");
        assert_eq!(args[0].resolved_pin.as_deref(), Some("글"));
        let error = parse("#!日本語\n(余分=\"ab\") 文字数 表示.").unwrap_err();
        assert!(error.message.contains("E_MULTILANG_PIN_UNREGISTERED"));
        let authored = parse("#!日本語\n(文字列:글~を) 文字数:수:関数 := { 文字数 <- 9. }.\n(文字列=\"ab\") 文字数 表示.").unwrap();
        let Stmt::Show { expr, .. } = &authored.root_stmts[0] else { panic!("output expected") };
        let ExprKind::Call { func, .. } = &expr.kind else { panic!("call expected") };
        assert_eq!(func, "文字数");
        let error = parse("#!日本語\n(글:글~을) 글자수:수:関数 := { 글자수 <- 9. }.\n(文字列=\"ab\") 文字数 表示.").unwrap_err();
        assert!(error.message.contains("E_MULTILANG_CALL_OWNER_CONFLICT"));
        for name in ["文字数", "글자수"] {
            let source = format!("#!日本語\n{name} <- x |-> 9.\n(\"ab\") 文字数 表示.");
            assert!(parse(&source).unwrap_err().message.contains("E_MULTILANG_CALL_OWNER_CONFLICT"));
        }
        parse("#!日本語\n別の名前 <- 9.\n(\"ab\") 文字数 表示.").unwrap();
        let reversed = parse("#!日本語\n(回数=2, 文字列=\"ab\") 繰り返す 表示.").unwrap();
        let Stmt::Show { expr, .. } = &reversed.root_stmts[0] else { panic!("output expected") };
        let ExprKind::Call { func, args } = &expr.kind else { panic!("call expected") };
        assert_eq!(func, "되풀이하기");
        assert_eq!(args[0].resolved_pin.as_deref(), Some("글"));
        assert_eq!(args[1].resolved_pin.as_deref(), Some("횟수"));
        assert_eq!(reversed.origin.argument_evaluation_order(expr.id, args).unwrap(), [1, 0]);
        assert!(parse("#!日本語\n(文字列=\"ab\", 文字列=\"x\") 繰り返す 表示.")
            .unwrap_err().message.contains("E_MULTILANG_PIN_UNREGISTERED"));
        parse("#!日本語\n(対象=차림[1,2], i=1) 配列.値 表示.").unwrap();
        for name in ["配列", "차림"] {
            let source = format!("#!日本語\n{name} <- 9.\n(対象=차림[1,2], i=1) 配列.値 表示.");
            assert!(parse(&source).unwrap_err().message.contains("E_MULTILANG_CALL_OWNER_CONFLICT"));
        }
        let joined = parse("#!日本語\n(차림[\"a\",\"b\"], \",\") 区切ってつなぐ 表示.").unwrap();
        let Stmt::Show { expr, .. } = &joined.root_stmts[0] else { panic!("output expected") };
        assert_eq!(joined.origin.vc17_named_calls.get(&expr.id), Some(&crate::stdlib::vc17::Definition::TextJoin));
        let overloaded = parse("#!日本語\n(前=\"a\", 後=\"b\") 連結する 表示.\n(左=차림[1], 右=차림[2]) 連結する 表示.").unwrap();
        let Stmt::Show { expr: text, .. } = &overloaded.root_stmts[0] else { panic!("output expected") };
        let Stmt::Show { expr: sequence, .. } = &overloaded.root_stmts[1] else { panic!("output expected") };
        assert!(matches!(&text.kind, ExprKind::Call { func, .. } if func == "합치기"));
        assert_eq!(overloaded.origin.vc17_named_calls.get(&sequence.id), Some(&crate::stdlib::vc17::Definition::SequenceConcat));
        for source in ["#!日本語\n(\"a\", \"b\") 連結する 表示.", "#!日本語\n(前=\"a\", 右=\"b\") 連結する 表示."] {
            assert!(parse(source).unwrap_err().message.contains("E_MULTILANG_CALL_OWNER_CONFLICT"));
        }

        let context = checked_j1_mix_context("試験供給", "공급계산");
        let source = format!("#!日本語\n(공급=공급, 옮김=(대상말씨=\"日本語\", 대상판본=\"{}\")) 쓰임.\n실행:手続き := {{ (文字列=\"ab\") 文字数 表示. ((値=(1,1) 有理数) 공급.試験供給) 表示. }}.", context.profile().version());
        Parser::parse_with_public_callable_context(&source, "consumer.ddn", context.clone()).unwrap();
        let namespace = std::sync::Arc::new((*context).clone().with_module_activation(crate::ModuleDirectiveEntry {
            local_name: "配列".into(), target: "공급".into(),
        }).unwrap());
        let source = format!("#!日本語\n(配列=공급, 옮김=(대상말씨=\"日本語\", 대상판본=\"{}\")) 쓰임.\n실행:手続き := {{ (対象=차림[1,2], i=1) 配列.値 表示. }}.", namespace.profile().version());
        let error = Parser::parse_with_public_callable_context(&source, "consumer.ddn", namespace).unwrap_err();
        assert!(error.message.contains("E_MULTILANG_CALL_UNREGISTERED"));
    }

    #[test]
    fn j1_scene_registration_keeps_owner_pins_and_optional_time() {
        assert!(crate::j1_basic_registration::j1_basic_registry_valid());
        let syntax = crate::ddl::CheckedJ1Profile::resolve(crate::ddl::J1_SOURCE_PROFILE).unwrap();
        let parse = |source: &str| Parser::parse_j1_v25_with_mode(source, "scene.ddn", syntax, ParseMode::Strict);
        for (source, owner, pins) in [
            ("(半径=0.2, 中心=列[2, 3]) 標準場面.円", "표준장면.원", &["중심", "반지름"][..]),
            ("(縦範囲=列[0, 6], 横範囲=列[0, 10], 要素=列[1]) 標準場面.平面", "표준장면.평면", &["요소들", "가로범위", "세로범위"][..]),
            ("(場面=1) 標準ビュー.場面", "표준보기.장면", &["장면"][..]),
            ("(時間=2, 場面=1) 標準ビュー.場面", "표준보기.장면", &["장면", "시간"][..]),
            ("(ビュー=1) 標準画面.メイン", "표준보개.으뜸", &["보기"][..]),
            ("(関係=列[1]) 標準画面.構成", "표준보개.짜임", &["관계들"][..]),
        ] {
            let program = parse(&format!("#!日本語\n({source}) 表示.")).unwrap();
            let Stmt::Show { expr, .. } = &program.root_stmts[0] else { panic!("output expected") };
            let ExprKind::Call { func, args } = &expr.kind else { panic!("call expected") };
            assert_eq!(func, owner);
            assert_eq!(args.iter().map(|arg| arg.resolved_pin.as_deref().unwrap()).collect::<Vec<_>>(), pins);
        }
        for source in ["(中心=列[2, 3]) 標準場面.円", "(中心=列[2, 3], 直径=1) 標準場面.円",
            "(場面=1, 余分=2) 標準ビュー.場面", "(関係=列[1], 時間=1) 標準画面.構成"] {
            assert!(parse(&format!("#!日本語\n({source}) 表示.")).unwrap_err().message
                .contains("E_MULTILANG_PIN_UNREGISTERED"), "{source}");
        }
        assert!(parse("#!日本語\n((時間=1) 標準ビュー.場面) 表示.").unwrap_err().message
            .contains("E_CALL_REQUIRED_PIN_MISSING: 場面の引数が必要です"));
        assert!(parse("#!日本語\n((小数以下=1) 丸める) 表示.").unwrap_err().message
            .contains("E_CALL_REQUIRED_PIN_MISSING: 数の引数が必要です"));
    }

    #[test]
    fn j1_bh_trial_retains_physical_owner_and_authored_evaluation_order() {
        use crate::stdlib::bh_trial_registration as registry;
        assert!(registry::valid());
        assert_eq!(registry::CONTRACTS.len(), 20);
        let min = registry::contract("최솟값").unwrap();
        let max = registry::contract("최댓값").unwrap();
        assert_ne!(min.definition, max.definition);
        assert_ne!(min.pin_ids[0], max.pin_ids[0]);
        let syntax = crate::ddl::CheckedJ1Profile::resolve(crate::ddl::J1_SOURCE_PROFILE).unwrap();
        let parse = |source: &str| Parser::parse_j1_v25_with_mode(source, "bh-trial.ddn", syntax, ParseMode::Strict);
        for (source, owner, first, second) in [
            ("#!日本語\n(右の値=2, 左の値=5) 最小値 表示.", "최솟값", "왼값", "오른값"),
            ("#!日本語\n(横=2, 縦=5) atan2 表示.", "방향각", "세로", "가로"),
            ("#!日本語\n(分母=2, 分子=7) 有理数 表示.", "나눔수", "분자", "분모"),
        ] {
            let program = parse(source).unwrap();
            let Stmt::Show { expr, .. } = &program.root_stmts[0] else { panic!("expected output") };
            let ExprKind::Call { func, args } = &expr.kind else { panic!("expected call") };
            assert_eq!(func, owner);
            assert_eq!(args[0].resolved_pin.as_deref(), Some(first));
            assert_eq!(args[1].resolved_pin.as_deref(), Some(second));
            assert_eq!(program.origin.argument_evaluation_order(expr.id, args).unwrap(), [1, 0]);
        }
        for source in ["#!日本語\n(x=2,y=5) atan2 表示.", "#!日本語\n(余分=3) 配列 表示.",
            "#!日本語\n(配列=차림[1]) 長さ 表示.", "#!日本語\n(関数=(x|-> x)) 文字数 表示."] {
            assert!(parse(source).unwrap_err().message.contains("E_MULTILANG_PIN_UNREGISTERED"));
        }
    }

    #[test] fn r31_j1_actual_definition_and_output_use_existing_ast(){
        let raw="#!日本語\n(金額:有理数~に, 税額:有理数~を) 合計:有理数:関数 := { 合計 <- 金額 + 税額. }.\n";
        let p=Parser::parse_j1_v25_with_mode(raw,"calc.ddn",crate::ddl::CheckedJ1Profile::resolve(crate::ddl::J1_SOURCE_PROFILE).unwrap(),ParseMode::Strict).unwrap();
        assert_eq!(p.origin.source,raw);let TopLevelItem::SeedDef(seed)=&p.items[0];
        assert_eq!(seed.canonical_name,"合計");assert_eq!(seed.seed_kind,SeedKind::Semssi);
        assert_eq!(seed.params[0].type_ref,TypeRef::Named("나눔수".into()));assert_eq!(seed.params[0].pin_name,"金額");
        let raw="#!日本語\n実行:手続き := { ((3,1) 有理数) 表示. }.";
        let p=Parser::parse_j1_v25_with_mode(raw,"main.ddn",crate::ddl::CheckedJ1Profile::resolve(crate::ddl::J1_SOURCE_PROFILE).unwrap(),ParseMode::Strict).unwrap();
        let TopLevelItem::SeedDef(seed)=&p.items[0];assert_eq!(seed.seed_kind,SeedKind::Umjikssi);
        assert!(matches!(seed.body.as_ref().unwrap().stmts[0],Stmt::Show{..}));
    }
}

fn j1_base_type_owner(name:&str)->Option<&'static str>{
    match name{
        word if word == JA.integer =>Some(KO.integer),word if word == JA.rational =>Some(KO.rational),word if word == JA.boolean =>Some(KO.boolean),
        _=>["글","수"].into_iter().find(|role|crate::dialect::j1_role_term(role).is_some_and(|(term,_)|term==name)),
    }
}
fn resolve_j1_expression_roles(program:&mut CanonProgram,show_roles:&[usize])->Result<(),ParseError>{
    fn expr(e:&mut Expr,bound:&HashSet<String>,other_roles:Option<&[usize]>)->Result<(),ParseError>{
        match &mut e.kind{
            ExprKind::Var(name) if [JA.yes, JA.no].contains(&name.as_str())&&!bound.contains(name)=>e.kind=ExprKind::Literal(Literal::Bool(name==JA.yes)),
            ExprKind::Call{func,args}=>{
                if other_roles.is_some() && func==JA.rational{
                    if bound.contains(func){return Err(ParseError{span:e.span,message:"E_J1_ROLE_AMBIGUOUS: 나눔수 생성 역할과 사용자 함수가 충돌합니다".into()});}
                    *func="나눔수".into();
                }
                if crate::stdlib::canonicalize_stdlib_alias(func)==crate::stdlib::builtin_registry::제이슨_읽기{
                    // The requested type is a value here, so no type slot has resolved its spelling.
                    for arg in args.iter_mut(){if let ExprKind::Var(name)=&mut arg.expr.kind{
                        if !bound.contains(name){if let Some(owner)=j1_base_type_owner(name){*name=owner.into();}}
                    }}
                }
                for arg in args{expr(&mut arg.expr,bound,other_roles)?;}
            },
            ExprKind::Choice { condition, then_value, else_value } => { expr(condition,bound,other_roles)?; expr(then_value,bound,other_roles)?; expr(else_value,bound,other_roles)?; }
            ExprKind::Infix{left,right,..}=>{expr(left,bound,other_roles)?;expr(right,bound,other_roles)?;},
            ExprKind::CollectionConstructor{elements}=>{
                if other_roles.is_some() && bound.contains(JA.list){return Err(ParseError{span:e.span,message:"E_J1_ROLE_AMBIGUOUS: 목록 역할과 사용자 이름이 충돌합니다".into()});}
                for element in elements{expr(element,bound,other_roles)?;}
            },
            ExprKind::TupleConstructor { elements } => {
                for element in elements {
                    expr(element, bound, other_roles)?;
                }
            }
            ExprKind::Pack { fields } => {
                for (_, value) in fields {
                    expr(value, bound, other_roles)?;
                }
            }
            ExprKind::Eval { thunk, .. } => expr(thunk, bound, other_roles)?,
            ExprKind::Thunk(body) => stmts(&mut body.stmts, &mut bound.clone(), other_roles)?,
            // The remaining forms take only the boolean role. Their calls and
            // displays keep the spelling that their own parser accepted.
            ExprKind::FieldAccess { target: value, .. } | ExprKind::Suffix { value, .. }
                | ExprKind::Nuance { expr: value, .. } => expr(value, bound, None)?,
            ExprKind::SelectionPlace { target, index } => {
                expr(target, bound, None)?;
                expr(index, bound, None)?;
            }
            ExprKind::MultiAxisSelection(selection) => {
                expr(&mut selection.target, bound, None)?;
                for selector in &mut selection.selectors {
                    if let crate::ast::TensorAxisSelector::Index(index) = selector { expr(index, bound, None)?; }
                }
            }
            ExprKind::FunctionBlock { statements, result } => {
                let mut local = bound.clone();
                stmts(&mut statements.stmts, &mut local, None)?;
                expr(result, &local, None)?;
            }
            ExprKind::SeedLiteral { param, body } => {
                let mut local = bound.clone();
                local.insert(param.clone());
                expr(body, &local, None)?;
            }
            ExprKind::SumBranchValue { payload, .. } => {
                for argument in payload { expr(&mut argument.value, bound, None)?; }
            }
            ExprKind::ProductConstruction { fields, .. } => {
                for field in fields { expr(&mut field.expr, bound, None)?; }
            }
            ExprKind::Pipe { stages } => {
                for stage in stages { expr(stage, bound, None)?; }
            }
            ExprKind::TemplateRender { inject, .. } | ExprKind::FormulaEval { inject, .. } => {
                for (_, value) in inject { expr(value, bound, None)?; }
            }
            _=>{},
        }Ok(())
    }
    fn stmts(statements:&mut [Stmt],bound:&mut HashSet<String>,other_roles:Option<&[usize]>)->Result<(),ParseError>{
        for stmt in statements{match stmt{
            Stmt::Show{expr:e,span,..}=>{
                if bound.contains(JA.show)&&other_roles.is_some_and(|roles| roles.iter().any(|at|span.start<=*at&&*at<span.end)){return Err(ParseError{span:*span,message:"E_J1_ROLE_AMBIGUOUS: 값을 보이는 말과 같은 이름을 쓰고 있습니다. 직접 지은 이름을 바꾸세요".into()});}
                expr(e,bound,other_roles)?;
            },
            Stmt::Expr{expr:e,..}|Stmt::Return{value:e,..}=>expr(e,bound,other_roles)?,
            Stmt::Definition{name,value,..}=>{expr(value,bound,other_roles)?;bound.insert(name.clone());},
            Stmt::Mutate{target,value,..}=>{expr(value,bound,other_roles)?;if let ExprKind::Var(name)=&target.kind{bound.insert(name.clone());}},
            Stmt::If { condition, then_body, else_body, .. } => {
                expr(condition, bound, other_roles)?;
                stmts(&mut then_body.stmts, &mut bound.clone(), other_roles)?;
                if let Some(body) = else_body {
                    stmts(&mut body.stmts, &mut bound.clone(), other_roles)?;
                }
            }
            Stmt::Choose { branches, else_body, .. } => {
                for branch in branches {
                    expr(&mut branch.condition, bound, None)?;
                    stmts(&mut branch.body.stmts, &mut bound.clone(), None)?;
                }
                stmts(&mut else_body.stmts, &mut bound.clone(), None)?;
            }
            Stmt::Try { action, body, .. } => {
                expr(action, bound, None)?;
                stmts(&mut body.stmts, &mut bound.clone(), None)?;
            }
            // Loop bodies already own their display and call spellings.
            // Apply only the boolean role here, keeping existing calls intact.
            Stmt::Repeat { body, .. } => stmts(&mut body.stmts, &mut bound.clone(), None)?,
            Stmt::While { condition, body, .. } => {
                expr(condition, bound, None)?;
                stmts(&mut body.stmts, &mut bound.clone(), None)?;
            }
            Stmt::ForEach { item, iterable, body, .. } => {
                expr(iterable, bound, None)?;
                let mut loop_names = bound.clone();
                loop_names.insert(item.clone());
                stmts(&mut body.stmts, &mut loop_names, None)?;
            }
            Stmt::DeclBlock { items, .. } => {
                for item in items {
                    if let Some(value) = &mut item.value { expr(value, bound, None)?; }
                    bound.insert(item.name.clone());
                }
            }
            Stmt::DerivedBinding { name, value, .. } => {
                expr(value, bound, None)?;
                bound.insert(name.clone());
            }
            Stmt::SumMatch { subject, arms, default_body, .. } => {
                expr(subject, bound, None)?;
                for arm in arms {
                    let mut local = bound.clone();
                    local.extend(arm.binder.iter().map(|binder| binder.pin.clone()));
                    stmts(&mut arm.body.stmts, &mut local, None)?;
                }
                if let Some(body) = default_body { stmts(&mut body.stmts, &mut bound.clone(), None)?; }
            }
            Stmt::Inspect { expr: value, .. } => expr(value, bound, None)?,
            Stmt::ResultFlow { producer, destination, .. } => {
                expr(producer, bound, None)?;
                expr(destination, bound, None)?;
            }
            Stmt::PublicObservation { fields, .. } => {
                for field in fields { expr(&mut field.value, bound, None)?; }
            }
            Stmt::Send { sender, payload, receiver, .. } => {
                if let Some(sender) = sender { expr(sender, bound, None)?; }
                expr(payload, bound, None)?;
                expr(receiver, bound, None)?;
            }
            Stmt::Receive { sender, binding, condition, body, .. } => {
                if let Some(sender) = sender { expr(sender, bound, None)?; }
                let mut local = bound.clone();
                local.extend(binding.clone());
                if let Some(condition) = condition { expr(condition, &local, None)?; }
                stmts(&mut body.stmts, &mut local, None)?;
            }
            Stmt::Quantifier { variable, body, .. } => {
                let mut local = bound.clone();
                local.insert(variable.clone());
                stmts(&mut body.stmts, &mut local, None)?;
            }
            Stmt::Contract { condition, then_body, else_body, .. } => {
                expr(condition, bound, None)?;
                if let Some(body) = then_body { stmts(&mut body.stmts, &mut bound.clone(), None)?; }
                stmts(&mut else_body.stmts, &mut bound.clone(), None)?;
            }
            Stmt::Guard { condition, body, .. } | Stmt::HookWhenBecomes { condition, body, .. }
                | Stmt::HookWhile { condition, body, .. } => {
                expr(condition, bound, None)?;
                stmts(&mut body.stmts, &mut bound.clone(), None)?;
            }
            Stmt::LifecycleBlock { body, .. } | Stmt::RequiredBlock { body, .. }
                | Stmt::BeatBlock { body, .. } | Stmt::Hook { body, .. } =>
                stmts(&mut body.stmts, &mut bound.clone(), None)?,
            _=>{},
        }}Ok(())
    }
    // A setup name is visible everywhere. A name written by the root or a hook is
    // visible to callables and to code that runs later, whatever the source order.
    // Only words that this pass would otherwise read as a role are collected.
    fn keep(name:&str,names:&mut HashSet<String>){
        if [JA.yes, JA.no].contains(&name)||j1_base_type_owner(name).is_some_and(|owner|owner!=name){names.insert(name.into());}
    }
    fn written(statements:&[Stmt],names:&mut HashSet<String>){
        for stmt in statements{match stmt{
            Stmt::Mutate{target,..}=>if let ExprKind::Var(name)=&target.kind{keep(name,names);},
            Stmt::If{then_body,else_body,..}=>{written(&then_body.stmts,names);if let Some(body)=else_body{written(&body.stmts,names);}},
            Stmt::Contract{then_body,else_body,..}=>{if let Some(body)=then_body{written(&body.stmts,names);}written(&else_body.stmts,names);},
            Stmt::Choose{branches,else_body,..}=>{for branch in branches{written(&branch.body.stmts,names);}written(&else_body.stmts,names);},
            Stmt::SumMatch{arms,default_body,..}=>{for arm in arms{written(&arm.body.stmts,names);}if let Some(body)=default_body{written(&body.stmts,names);}},
            Stmt::Try{body,..}|Stmt::Repeat{body,..}|Stmt::While{body,..}|Stmt::ForEach{body,..}
                |Stmt::Receive{body,..}|Stmt::Quantifier{body,..}|Stmt::Guard{body,..}
                |Stmt::HookWhenBecomes{body,..}|Stmt::HookWhile{body,..}|Stmt::LifecycleBlock{body,..}
                |Stmt::RequiredBlock{body,..}|Stmt::BeatBlock{body,..}|Stmt::Hook{body,..}=>written(&body.stmts,names),
            _=>{},
        }}
    }
    fn runs_later(stmt:&Stmt)->bool{
        matches!(stmt,Stmt::Hook{..}|Stmt::HookWhenBecomes{..}|Stmt::HookWhile{..}|Stmt::Receive{..}|Stmt::LifecycleBlock{..})
    }
    let mut global=program.items.iter().map(|TopLevelItem::SeedDef(seed)|seed.canonical_name.clone()).collect::<HashSet<_>>();
    for TopLevelItem::SeedDef(seed) in &program.items{
        for stmt in seed.body.iter().flat_map(|body|&body.stmts){
            if let Stmt::DeclBlock{items,..}=stmt{if seed.is_relocated_top_level_setup(stmt){
                for item in items{keep(&item.name,&mut global);}
            }}
        }
    }
    for stmt in &program.root_stmts{
        if let Stmt::DeclBlock{items,..}=stmt{for item in items{keep(&item.name,&mut global);}}
        if runs_later(stmt){written(std::slice::from_ref(stmt),&mut global);}
    }
    let mut world=global.clone();
    written(&program.root_stmts,&mut world);
    for stmt in &program.root_stmts{
        if let Stmt::Definition{name,..}|Stmt::DerivedBinding{name,..}=stmt{keep(name,&mut world);}
    }
    for TopLevelItem::SeedDef(seed) in &mut program.items{
        for pin in &mut seed.params{if let Some(value)=&mut pin.default_value{expr(value,&world,None)?;}}
        let mut bound=world.clone();bound.extend(seed.params.iter().map(|pin|pin.pin_name.clone()));
        if let Some(body)=&mut seed.body{stmts(&mut body.stmts,&mut bound,Some(show_roles))?;}
    }
    let mut bound=global;
    for stmt in &mut program.root_stmts{
        let later=runs_later(stmt);
        let statement=std::slice::from_mut(stmt);
        if later{
            let mut names=world.clone();names.extend(bound.iter().cloned());
            stmts(statement,&mut names,Some(show_roles))?;
        }else{stmts(statement,&mut bound,Some(show_roles))?;}
    }
    Ok(())
}
#[cfg(test)]
mod r31_j1_scope_tests{
    use super::*;
    fn parse(s:&str)->Result<CanonProgram,ParseError>{Parser::parse_j1_v25_with_mode(s,"main.ddn",crate::ddl::CheckedJ1Profile::resolve(crate::ddl::J1_SOURCE_PROFILE).unwrap(),ParseMode::Strict)}
    #[test]
    fn j1_thunk_markers_keep_existing_eval_modes_and_adjacency() {
        for (role, mode) in [
            ("}한것", ThunkEvalMode::Value),
            ("}인것", ThunkEvalMode::Bool),
            ("}아닌것", ThunkEvalMode::Not),
        ] {
            let marker = crate::dialect::j1_role_term(role).unwrap().0.strip_prefix('}').unwrap();
            let source = format!("#!日本語\n({{ 真. }}{marker}) 表示.");
            let program = parse(&source).unwrap();
            assert!(matches!(&program.root_stmts[..], [Stmt::Show {
                expr: Expr { kind: ExprKind::Eval { mode: actual, .. }, .. }, ..
            }] if actual == &mode));
            assert!(parse(&format!("#!日本語\n({{ 真. }} {marker}) 表示.")).is_err());
            let user_name = format!("#!日本語\n{marker} <- 7. {marker} 表示.");
            assert!(parse(&user_name).is_ok());
        }
        // The table gives the same word to the do and pipe roles. This
        // change does not choose a meaning for the unresolved surface.
        assert!(parse("#!日本語\n{ 7 表示. }して.").is_err());
    }

    #[test]
    fn j1_probe_result_follows_the_innermost_probe_and_explicit_binders() {
        let source = concat!("#!日本語\n",
            "それ:数 := 9. (5) 試す: { それ 表示. ",
            "(それ + 2) 試す: { それ 表示. }. ",
            "(それ) 列[1, 2] について: { それ 表示. }. ",
            "それ <- それ + 1. それ 表示. ",
            "それ:数 := 8. それ 表示. }. それ 表示.");
        let program = parse(source).unwrap();
        let Stmt::Try { body, .. } = &program.root_stmts[1] else { panic!("probe") };
        fn shown_name(statement: &Stmt) -> &str {
            match statement {
                Stmt::Show { expr: Expr { kind: ExprKind::Var(name), .. }, .. } => name,
                _ => panic!("expected a displayed variable"),
            }
        }
        assert_eq!(shown_name(&body.stmts[0]), "그것");
        let Stmt::Try { action, body: nested, .. } = &body.stmts[1] else { panic!("nested probe") };
        assert!(matches!(&action.kind, ExprKind::Infix { left, .. }
            if matches!(&left.kind, ExprKind::Var(name) if name == "그것")));
        assert_eq!(shown_name(&nested.stmts[0]), "그것");
        let Stmt::ForEach { item, body: loop_body, .. } = &body.stmts[2] else { panic!("foreach") };
        assert_eq!(item, "それ");
        assert_eq!(shown_name(&loop_body.stmts[0]), "それ");
        let Stmt::Mutate { target, .. } = &body.stmts[3] else { panic!("mutation") };
        assert!(matches!(&target.kind, ExprKind::Var(name) if name == "그것"));
        assert_eq!(shown_name(&body.stmts[4]), "그것");
        assert_eq!(shown_name(&body.stmts[6]), "それ");
        assert_eq!(shown_name(&program.root_stmts[2]), "それ");
        assert_eq!(program.origin.source, source);
    }

    #[test]
    fn j1_base_type_names_resolve_in_setup_and_nested_bodies() {
        for (name, value, owner) in [("整数", "3", "바른수"), ("有理数", "(3,2) 有理数", "나눔수"), ("真偽", "참", "참거짓")] {
            let program = parse(&format!("#!日本語\n채비 {{ 値:{name} := {value}. }}.")).unwrap();
            let items = program.root_stmts.iter().chain(program.items.iter()
                .filter_map(|TopLevelItem::SeedDef(seed)| seed.body.as_ref()).flat_map(|body| &body.stmts))
                .find_map(|stmt| match stmt { Stmt::DeclBlock { items, .. } => Some(items), _ => None }).unwrap();
            assert_eq!(items[0].type_ref, TypeRef::Named(owner.into()));
            let program = parse(&format!("#!日本語\n(참)なら {{ 値:{name} := {value}. }}.")).unwrap();
            let Stmt::If { then_body, .. } = &program.root_stmts[0] else { panic!("conditional") };
            assert!(matches!(&then_body.stmts[0], Stmt::Definition { type_ref: TypeRef::Named(kind), .. } if kind == owner));
        }
    }

    #[test]
    fn j1_json_read_resolves_the_requested_base_type() {
        for (name, owner) in [("整数", "바른수"), ("有理数", "나눔수"), ("真偽", "참거짓"), ("文字列", "글")] {
            for call in [format!("(글=\"8\", 씨={name}) 제이슨.읽기"), format!("(\"8\"~을 {name}~로 제이슨.읽기)")] {
                let program = parse(&format!("#!日本語\n값 := {call}.")).unwrap();
                let Stmt::Definition { value, .. } = &program.root_stmts[0] else { panic!("definition") };
                let ExprKind::Call { args, .. } = &value.kind else { panic!("call") };
                assert!(args.iter().any(|arg| matches!(&arg.expr.kind, ExprKind::Var(kind) if kind == owner)), "{call}");
            }
        }
    }

    #[test]
    fn j1_boolean_words_resolve_inside_hooks_setup_and_constructions() {
        for source in ["(매마디)ごと { 値 <- 真. }.", "채비 { 値 := 真. }.", "列[真, 偽][0] 表示.",
            "答え:選択型 := { $有(値:真偽). }.\n甲 := 答え.$有(値=真).",
            "部屋:名詞 := { 灯:真偽. }.\n甲 := (灯=真)인 部屋.",
            "(灯:真偽 = 真) 知らせ:真偽:関数 := { 知らせ <- 灯. }."] {
            let program = parse(&format!("#!日本語\n{source}")).unwrap_or_else(|error| panic!("{source}: {}", error.message));
            let tree = format!("{:?} {:?}", program.items, program.root_stmts);
            assert!(!tree.contains("Var(\"真\")") && !tree.contains("Var(\"偽\")"), "{source}");
        }
        let program = parse("#!日本語\n真 := 3. (매마디)ごと { 真 表示. }.").unwrap();
        assert!(format!("{:?}", program.root_stmts).contains("Var(\"真\")"));
    }

    #[test]
    fn j1_boolean_words_stay_names_wherever_the_program_stores_them() {
        for source in ["채비 { 真 := 3. }. (매마디)ごと { 真 表示. }.", "(매마디)ごと { 真 表示. }. 채비 { 真 := 3. }.",
            "채비 { 真 := 3. }. 真 表示.", "채비 { 真 := 3. }. () 見る:手続き := { 真 表示. }.",
            "(開始)とき { 真 <- 3. }. (매마디)ごと { 真 表示. }.", "(매마디)ごと { 真 表示. }. 真 <- 5.",
            "真 <- 3. () 見る:手続き := { 真 表示. }.", "(開始)とき { 真 <- 3. }. 真 表示."] {
            let program = parse(&format!("#!日本語\n{source}")).unwrap_or_else(|error| panic!("{source}: {}", error.message));
            let tree = format!("{:?} {:?}", program.items, program.root_stmts);
            assert!(tree.contains("Var(\"真\")") && !tree.contains("Bool(true)"), "{source}");
        }
        for source in ["(1 < 2)なら { 真 := 3. }. 真 表示.", "真 表示. 真 <- 3."] {
            let program = parse(&format!("#!日本語\n{source}")).unwrap();
            assert!(format!("{:?}", program.root_stmts).contains("Bool(true)"), "{source}");
        }
    }

    #[test]
    fn j1_other_declaration_kinds_bind_the_same_kind_as_korean() {
        for (role, kind) in [
            ("이음씨", SeedKind::Ieumssi),
            ("흐름씨", SeedKind::Heureumssi),
            ("일때씨", SeedKind::Named("일때씨".into())),
            ("어찌씨", SeedKind::Named("어찌씨".into())),
            ("맞물림씨", SeedKind::Relationssi),
        ] {
            let (current, _) = crate::dialect::j1_role_term(role).unwrap();
            for spelling in current.split('/') {
                let source = format!("#!日本語\n試験:{spelling} := {{ 3 表示. }}. () 試験.");
                let program = parse(&source).unwrap();
                let TopLevelItem::SeedDef(seed) = &program.items[0];
                assert_eq!(seed.seed_kind, kind, "{role} / {spelling}");
                assert!(parse(&format!("#!日本語\n{spelling} <- 7. {spelling} 表示.")).is_ok());
            }
        }
    }

    #[test]
    fn j1_retired_and_unavailable_declaration_kinds_do_not_fall_through() {
        for role in ["이음씨", "갈래씨"] {
            let (current, retired) = crate::dialect::changed_j1_term(role).unwrap();
            for spelling in retired.split('/') {
                let source = format!("#!日本語\n試験:{spelling} := {{ 3 表示. }}.");
                let error = parse(&source).unwrap_err();
                assert_eq!(&source[error.span.start..error.span.end], spelling);
                assert!(error.message.contains("E_J1_RETIRED_TERM"));
                assert!(error.message.contains(current));
                assert!(parse(&format!("#!日本語\n{spelling} <- 7. {spelling} 表示.")).is_ok());
            }
        }
        let (delay, _) = crate::dialect::changed_j1_term("갈래씨").unwrap();
        let source = format!("#!日本語\n試験:{delay} := {{ 3 表示. }}.");
        let error = parse(&source).unwrap_err();
        assert_eq!(&source[error.span.start..error.span.end], delay);
        assert!(error.message.contains("E_SUM_DEFINITION_KIND"));
    }

    #[test]
    fn j1_nominal_schema_word_is_limited_to_the_declaration_slot() {
        let source = "#!日本語\n名詞:名詞 := { 점수:바른수. }. 값:名詞 := (점수=7)인 名詞.";
        let program = parse(source).unwrap();
        let TopLevelItem::SeedDef(schema) = &program.items[0];
        assert_eq!(schema.canonical_name, "名詞");
        assert_eq!(schema.seed_kind, SeedKind::Schema(SchemaCategory::NominalValue));
        assert!(matches!(&program.root_stmts[..],
            [Stmt::Definition { type_ref: TypeRef::Named(name), .. }] if name == "名詞"));
        assert!(parse("#!日本語\n名詞 <- 7. 名詞 表示.").is_ok());
    }

    #[test]
    fn j1_subject_word_preserves_schema_and_reaction_owner_roles() {
        let schema_source = "#!日本語\n主体:主体 := { 이름:글. }. 대상:主体 := (이름=\"철수\")인 主体.";
        let program = parse(schema_source).unwrap();
        let TopLevelItem::SeedDef(schema) = &program.items[0];
        assert_eq!(schema.canonical_name, "主体");
        assert_eq!(schema.seed_kind, SeedKind::Schema(SchemaCategory::Subject));
        assert!(matches!(&program.root_stmts[..],
            [Stmt::Definition { type_ref: TypeRef::Named(name), .. }] if name == "主体"));
        assert!(parse("#!日本語\n主体 <- 7. 主体 表示.").is_ok());

        let reaction_source = concat!("#!日本語\n",
            "(값:수) 通知:通知型 := { 없음. }.\n",
            "관제탑:主体 := { (받은:通知) 반응:手続き {通知~を 받으면} := { 성공 <- 7. }. }.");
        let program = parse(reaction_source).unwrap();
        let attached = reaction_source.replace("通知~を 받으면", "通知を 받으면");
        let attached_program = parse(&attached).unwrap();
        let TopLevelItem::SeedDef(attached_owner) = &attached_program.items[1];
        assert!(matches!(&attached_owner.body.as_ref().unwrap().stmts[..],
            [Stmt::Definition { reaction: Some(reaction), .. }] if reaction.alert_type == "通知"));
        for bad in ["通知をを 받으면", "別の通知を 받으면", "通知 받으면"] {
            let wrong = reaction_source.replace("通知~を 받으면", bad);
            assert!(parse(&wrong).unwrap_err().message.contains("E_REACTION_REGISTRATION"));
        }
        let TopLevelItem::SeedDef(owner) = &program.items[1];
        assert_eq!(owner.seed_kind, SeedKind::Named("임자".into()));
        assert!(matches!(&owner.body.as_ref().unwrap().stmts[..],
            [Stmt::Definition { reaction: Some(reaction), .. }] if reaction.alert_type == "通知"));
        let malformed = "#!日本語\n병사:主体 := { 이름:글. 이름:글. }.";
        assert!(parse(malformed).unwrap_err().message.contains("E_SCHEMA_SLOT_DUPLICATE"));
    }

    #[test]
    fn short_promise_accepts_attached_particle_only_for_a_declared_empty_branch() {
        let source = "덜기탈:고름씨 := {\n    $모자람(얼마:바른수).\n    $잠김.\n}.\n채비 { 물:바른수 := 5. }.\n(양:바른수) 덜기:움직씨 := {\n    마치면 (물 >= 0) 아니면 $잠김으로 물림.\n    물 <- 물 - 양.\n}.\n(8) 덜기 안되면 { 까닭 보여주기. }.";
        for spelling in ["$잠김으로", "$잠김 으로", "(덜기탈.$잠김)으로"] {
            let program = source.replace("$잠김으로", spelling);
            crate::parse_v25(&program, "rollback.ddn").unwrap();
        }
        let missing = source.replace("$잠김으로", "$모자람으로");
        assert!(crate::parse_v25(&missing, "rollback.ddn").is_err());
        let ambiguous = format!("다른탈:고름씨 := {{ $잠김. }}. {source}");
        assert!(crate::parse_v25(&ambiguous, "rollback.ddn").is_err());
    }

    #[test]
    fn hook_left_send_retains_sender_and_accepts_plain_payload() {
        let source = "채비 { 울림:바른수 := 0. 본것:바른수 := 0. }.\n문열림:알림씨 := { 없음. }.\n(값:바른수) 물소식:알림씨 := { 없음. }.\n종:임자 := {\n    (받은:문열림) 울리기:움직씨 {문열림을 받으면} := { 울림 <- 울림 + 1. }.\n}.\n(매마디)마다 {\n    종 <~ (문)의 (() 문열림).\n    울림 보여주기.\n}.\n";
        for spelling in ["종 <~ (문)의 (() 문열림)", "(문)의 (() 문열림) ~> 종", "종 <~ (() 문열림)"] {
            let text = source.replace("종 <~ (문)의 (() 문열림)", spelling);
            crate::parse_v25(&text, "send.ddn").unwrap();
        }
    }

    #[test]
    fn reaction_registration_resolves_attached_object_particle_from_payload_type() {
        // The whole spelling can also name a real alert. Only the declared
        // payload type is eligible in this receiver registration.
        let source = "(값:수) 마을:알림씨 := { 없음. }. (값:수) 마을을:알림씨 := { 없음. }. 관제탑:임자 := { (받은:마을) 반응:움직씨 {마을을 받으면} := { 성공 <- 7. }. }.";
        for spelling in ["마을을 받으면","마을 을 받으면","마을를 받으면"] {
            let case=source.replace("마을을 받으면",spelling);
            let program=crate::parse_v25(&case,"reaction.ddn").unwrap();
            let TopLevelItem::SeedDef(owner)=&program.items[2];
            assert!(matches!(&owner.body.as_ref().unwrap().stmts[..],
                [Stmt::Definition { reaction: Some(reaction), .. }] if reaction.alert_type=="마을"));
        }
        for spelling in ["마을 받으면","마을에 받으면","마을을을 받으면","다른알림을 받으면"] {
            let case=source.replace("마을을 받으면",spelling);
            assert!(crate::parse_v25(&case,"reaction.ddn").unwrap_err().message.contains("E_REACTION_REGISTRATION"));
        }
        let wrong=source.replace("마을을 받으면","마을을 을 받으면");
        assert!(crate::parse_v25(&wrong,"reaction.ddn").unwrap_err().message.contains("E_REACTION_PAYLOAD"));
    }

    #[test]
    fn j1_notification_kind_uses_the_existing_owned_reaction() {
        let source = "#!日本語
(값:수) 通知:通知型 := { 없음. }.
관제탑:임자 := {
    (받은:通知) 반응:手続き {通知~を 받으면} := { 성공 <- 7. }.
}.";
        let program = parse(source).unwrap();
        let TopLevelItem::SeedDef(alert) = &program.items[0];
        let TopLevelItem::SeedDef(owner) = &program.items[1];
        assert_eq!(alert.canonical_name, "通知");
        assert_eq!(alert.seed_kind, SeedKind::Named("알림씨".into()));
        assert!(matches!(&owner.body.as_ref().unwrap().stmts[..],
            [Stmt::Definition { reaction: Some(reaction), .. }] if reaction.alert_type == "通知"));

        let retired = source.replace(":通知型", ":通知");
        let error = parse(&retired).unwrap_err();
        assert_eq!(&retired[error.span.start..error.span.end], "通知");
        assert!(error.message.contains("E_J1_RETIRED_TERM"));
        assert!(error.message.contains("通知型"));

        let wrong_particle = source.replace("~を", "~に");
        let error = parse(&wrong_particle).unwrap_err();
        assert_eq!(&wrong_particle[error.span.start..error.span.end], "に");
        assert!(error.message.contains("E_REACTION_REGISTRATION"));
    }

    #[test]
    fn v25_empty_sequence_requires_a_typed_declaration_initializer() {
        for source in [
            "값들:(글)차림 := 차림[].",
            "값들:(바른수)차림 := ((차림[])).",
            "(값:바른수) 항:묶음씨 := { }. 목록:(항)차림 := 차림[].",
            "채비 { 값들:(글)차림 := 차림[]. }.",
        ] {
            crate::parse_v25(source, "empty-sequence.또니").unwrap();
        }
        for source in [
            "값들 := 차림[].",
            "값들:차림 := 차림[].",
            "값들:(수)차림 := 차림[].",
            "값들:(아무씨)차림 := 차림[].",
            "값들:((글)아무씨)차림 := 차림[].",
            "값들:(글)차림 := (차림[], \"가\") 추가.",
            "값들:(글)차림 := 차림[\"가\"]. 값들 <- 차림[].",
            "차림[] 보여주기.",
        ] {
            let error = crate::parse_v25(source, "empty-sequence.또니").unwrap_err();
            assert!(error.message.contains("E_COLLECTION_CONSTRUCTOR_ELEMENT_TYPE_REQUIRED"), "{source}: {error:?}");
            let start = source.find("차림[]").unwrap();
            assert_eq!((error.span.start, error.span.end), (start, start + "차림[]".len()));
        }
    }

    #[test]
    fn j1_start_end_hook_words_keep_the_shared_hook_roles() {
        for (spelling, expected) in [
            ("(開始)とき", HookKind::Start),
            ("(開始)할때", HookKind::Start),
        ] {
            let source = format!("#!日本語\n{spelling} {{ 3 表示. }}.");
            let program = parse(&source).unwrap();
            assert!(matches!(&program.root_stmts[..], [Stmt::Hook { kind, .. }] if *kind == expected));
        }
        for spelling in ["(終了)とき", "(끝)とき"] {
            let error = parse(&format!("#!日本語\n{spelling} {{ 3 表示. }}.")).unwrap_err();
            assert!(error.message.contains("E_V25_END_HOOK_NOT_READY"), "{spelling}\n{}", error.message);
        }
        let names = "#!日本語\n開始 <- 1. 終了 <- 2. とき <- 3. (開始 + 終了 + とき) 表示.";
        assert!(parse(names).is_ok());
    }

    #[test]
    fn j1_periodic_hook_words_keep_the_shared_intervals_and_user_names() {
        for (spelling, expected) in [
            ("(2ステップ)ごと", HookKind::EveryNMadi(2)),
            ("(2ステップ)마다", HookKind::EveryNMadi(2)),
            ("(매마디)ごと", HookKind::EveryMadi),
        ] {
            let source = format!("#!日本語\n{spelling} {{ 3 表示. }}.");
            let program = parse(&source).unwrap();
            assert!(matches!(&program.root_stmts[..], [Stmt::Hook { kind, .. }] if *kind == expected));
        }
        for (spelling, code, term) in [
            ("(2刻)ごと", "E_J1_RETIRED_TERM", "刻"),
            ("(0ステップ)ごと", "E_PARSE_HOOK_EVERY_N_MADI_INTERVAL_INVALID", "0"),
            ("(2秒)ごと", "E_PARSE_HOOK_EVERY_N_MADI_UNIT_UNSUPPORTED", "秒"),
            ("(2ステップ)だけ", "E_PARSE_HOOK_EVERY_N_MADI_SUFFIX_UNSUPPORTED", "だけ"),
        ] {
            let source = format!("#!日本語\n{spelling} {{ 3 表示. }}.");
            let error = parse(&source).unwrap_err();
            assert_eq!(&source[error.span.start..error.span.end], term);
            assert!(error.message.starts_with(code));
        }
        assert!(parse("#!日本語\nステップ <- 1. 刻 <- 2. ごと <- 3.").is_ok());
    }

    #[test]
    fn j1_inspect_and_guard_terms_are_contextual() {
        let source = "#!日本語\n7 詳しく調べる. { 거짓 }인것 見守る { }.";
        let program = parse(source).unwrap();
        assert!(matches!(&program.root_stmts[..], [Stmt::Inspect { .. }, Stmt::Guard { .. }]));

        for (current, retired) in [("詳しく調べる", "点検"), ("見守る", "監視")] {
            let original = source.replace(current, retired);
            let error = parse(&original).unwrap_err();
            assert_eq!(&original[error.span.start..error.span.end], retired);
            assert!(error.message.contains("E_J1_RETIRED_TERM"));
            assert!(error.message.contains(current));
        }
        assert!(parse("#!日本語\n詳しく調べる <- 1. 点検 <- 2. 見守る <- 3. 監視 <- 4.").is_ok());
    }

    #[test]
    fn j1_contract_roles_use_the_common_ast_and_report_retired_terms_in_place() {
        let source = "#!日本語
매마디:手続き := { { 1 == 1 }であること 保証して(알림) そうでなければ { 7 表示. } 一致したら { 3 表示. }. }.";
        for (word, kind) in [("保証して", ContractKind::Post), ("前提として", ContractKind::Pre)] {
            let input = source.replace("保証して", word);
            let program = parse(&input).unwrap();
            let TopLevelItem::SeedDef(seed) = &program.items[0];
            assert!(matches!(
                &seed.body.as_ref().unwrap().stmts[0],
                Stmt::Contract { kind: actual, mode: ContractMode::Alert,
                    condition: Expr { kind: ExprKind::Eval { mode: ThunkEvalMode::Bool, .. }, .. },
                    then_body: Some(_), .. } if *actual == kind
            ));
        }

        for (current, retired) in [
            ("保証して", "保証"),
            ("前提として", "前提"),
            ("そうでなければ", "でなければ"),
            ("一致したら", "合格"),
        ] {
            let input = if current == "前提として" {
                source.replace("保証して", retired)
            } else {
                source.replace(current, retired)
            };
            let error = parse(&input).unwrap_err();
            assert_eq!(&input[error.span.start..error.span.end], retired);
            assert!(error.message.contains("E_J1_RETIRED_TERM"));
            assert!(error.message.contains(current));
        }

        assert!(parse("#!日本語
매마디:手続き := { 保証 := 3. 前提 := 4. 合格 := 5. 保証 表示. 前提 表示. 合格 表示. }.").is_ok());
    }

    #[test]
    fn j1_explicit_no_input_call_is_kept_and_a_bare_name_is_not() {
        let prefix = "#!日本語\n一日:手続き := { 3 表示. }.\n";
        parse(&format!("{prefix}() 一日.")).unwrap();
        let error = parse(&format!("{prefix}一日.")).unwrap_err();
        assert!(error.message.contains("E_UNUSED_EXPRESSION"));
        assert!(error.message.contains("() 一日."));
        let unknown = parse(&format!("{prefix}不明な名前.")).unwrap_err();
        assert_eq!(unknown.code(), "E_CHECK_UNKNOWN_NAME");
        assert!(unknown.message.contains("정의되지 않은 이름입니다: 不明な名前"));
    }

    #[test]
    fn j1_procedure_term_comes_from_the_shared_dialect_table() {
        let source = "#!日本語
実行:手続き := { 3 表示. }.";
        let program = parse(source).unwrap();
        let TopLevelItem::SeedDef(seed) = &program.items[0];
        assert_eq!(seed.seed_kind, SeedKind::Umjikssi);

        let old = source.replace("手続き", "動詞");
        let error = parse(&old).unwrap_err();
        assert_eq!(&old[error.span.start..error.span.end], "動詞");
        assert!(error.message.contains("E_J1_RETIRED_TERM"));
        assert!(error.message.contains("手続き"));
        assert!(parse("#!日本語
実行:手続き := { 動詞 := 3. 動詞 表示. }.").is_ok());
    }

    #[test]
    fn j1_boolean_roles_enter_loop_scopes_and_keep_foreach_bindings() {
        let program = parse(r#"#!日本語
(真) 列[真, 偽] について: { 真 表示. 偽 表示. }.
真 表示.
"#).unwrap();
        let [Stmt::ForEach { iterable, body, .. }, Stmt::Show { expr: after, .. }] =
            program.root_stmts.as_slice() else { panic!("expected a loop and a show statement"); };
        let ExprKind::CollectionConstructor { elements } = &iterable.kind else {
            panic!("expected a collection");
        };
        assert!(matches!(elements[0].kind, ExprKind::Literal(Literal::Bool(true))));
        let [Stmt::Show { expr: bound, .. }, Stmt::Show { expr: literal, .. }] =
            body.stmts.as_slice() else { panic!("expected two show statements"); };
        assert!(matches!(&bound.kind, ExprKind::Var(name) if name == "真"));
        assert!(matches!(literal.kind, ExprKind::Literal(Literal::Bool(false))));
        assert!(matches!(after.kind, ExprKind::Literal(Literal::Bool(true))));
        parse("#!日本語\n(表示) 列[7] について: { 表示 表示. }.").unwrap();
    }

    #[test]
    fn j1_boolean_roles_reach_pack_values_without_changing_bound_names() {
        let program = parse(r#"#!日本語
첫째 := ((7, 偽), 真).
真 := 19.
둘째 := (번호:真, 견본:偽).
"#).unwrap();
        let [Stmt::Definition { value: tuple, .. }, _, Stmt::Definition { value: pack, .. }] =
            program.root_stmts.as_slice() else { panic!("expected three root definitions"); };
        let ExprKind::TupleConstructor { elements } = &tuple.kind else { panic!("expected a tuple"); };
        let ExprKind::TupleConstructor { elements: inner } = &elements[0].kind else {
            panic!("expected a nested tuple");
        };
        assert!(matches!(inner[1].kind, ExprKind::Literal(Literal::Bool(false))));
        assert!(matches!(elements[1].kind, ExprKind::Literal(Literal::Bool(true))));
        let ExprKind::Pack { fields } = &pack.kind else { panic!("expected a named pack"); };
        assert!(matches!(&fields[0].1.kind, ExprKind::Var(name) if name == "真"));
        assert!(matches!(fields[1].1.kind, ExprKind::Literal(Literal::Bool(false))));
    }

    #[test]
    fn j1_retired_declaration_block_heads_preserve_typed_user_names() {
        for name in ["変数", "定数"] {
            for source in [
                format!("#!日本語\n{name}: {{ 値:数 := 3. }}."),
                format!("#!日本語\n매마디:手続き := {{ {name}: {{ 値:数 := 3. }}. }}."),
            ] {
                let error = parse(&source).unwrap_err();
                assert_eq!(&source[error.span.start..error.span.end], name);
                assert!(error.message.contains("채비 { 値:数 := 3. }."));
            }
            parse(&format!("#!日本語\n{name}:数 := 7. {name} 表示.")).unwrap();
        }
        parse("#!日本語\n채비 { 値:数 := 3. }. 値 表示.").unwrap();
    }

    #[test]
    fn j1_sum_match_uses_registered_arm_and_default_words() {
        let source = concat!("#!日本語\n",
            "選択:選択型 := { $成功(内容:바른수). $失敗. }.\n",
            "対象 := 選択.$成功(内容=7).\n",
            "対象 に応じて { 選択.$成功(内容) なら { 内容 表示. }. そうでなければ { 8 表示. }. }.\n");
        let program = parse(source).unwrap();
        assert!(matches!(program.root_stmts.last(), Some(Stmt::SumMatch { .. })));
        for (old, new) in [("に応じて", "에 따라"), ("なら", "이면")] {
            let error = parse(&source.replace(old, new)).unwrap_err();
            assert!(error.message.contains("E_J1_UNREGISTERED_SURFACE"));
        }
        assert!(parse(&source.replace("そうでなければ", "でなければ"))
            .unwrap_err().message.contains("E_J1_RETIRED_TERM"));
        assert!(parse("#!日本語\nなら:数 := 3. なら 表示.").is_ok());
    }

    #[test]
    fn j1_view_stage_header_preserves_the_view_body_and_names() {
        let (current, retired) = crate::dialect::changed_j1_term("보개마당").unwrap();
        let body = " 区間(\"hud\") { 字幕(글=\"표식\", 자리=(0.1, 0.9)). }. ";
        let source = format!("#!日本語\n매마디:手続き := {{ {current} {{{body}}}. 7 表示. }}.");
        let program = parse(&source).unwrap();
        let TopLevelItem::SeedDef(seed) = &program.items[0];
        assert!(matches!(&seed.body.as_ref().unwrap().stmts[0],
            Stmt::MetaBlock { kind: MetaBlockKind::BogeaMadang, entries, .. }
                if entries.len() == 1 && entries[0] == body));
        for (word, code) in [("보개마당", "E_J1_UNREGISTERED_SURFACE"),
                             ("보개장면", "E_J1_UNREGISTERED_SURFACE"),
                             (retired, "E_J1_RETIRED_TERM")] {
            let changed = source.replace(current, word);
            let error = parse(&changed).unwrap_err();
            assert!(error.message.contains(code));
            assert_eq!(&changed[error.span.start..error.span.end], word);
        }
        for name in [current, retired] {
            parse(&format!("#!日本語\n{name}:数 := 9. {name} 表示.")).unwrap();
            let declaration = format!("#!日本語\n{name}{{別名}}:数:関数 := {{ {name} <- 9. }}. () {name} 表示.");
            parse(&declaration).unwrap();
        }
    }

    #[test]
    fn j1_retired_choose_and_probe_headings_keep_user_names() {
        let program = parse(r#"#!日本語
選ぶ:数 := 7.
試す:数 := 8.
選ぶ 表示.
試す 試す: { 試す 表示. }.
"#).unwrap();
        assert!(matches!(program.root_stmts[2], Stmt::Show { .. }));
        assert!(matches!(program.root_stmts[3], Stmt::Try { .. }));
        let retired = "#!日本語\n選ぶ: { 真 }であること: { 7 表示. } そうでなければ: { 8 表示. }.";
        assert!(parse(retired).unwrap_err().message.starts_with("E_V25_CHOOSE_REMOVED"));
    }

    #[test]
    fn j1_repeat_and_foreach_headings_keep_user_names() {
        let source = r#"#!日本語
ループ:数 := 7.
について:数 := 8.
ループ: { ループ 表示. 中断する. }.
(値) 列[1, 2] について: { 値 表示. }.
について 表示.
"#;
        let program = parse(source).unwrap();
        assert!(matches!(program.root_stmts[2], Stmt::Repeat { .. }));
        assert!(matches!(program.root_stmts[3], Stmt::ForEach { .. }));
        let no_binder = "#!日本語\n列[1, 2] について: { 7 表示. }.";
        assert!(parse(no_binder).is_err());
    }

    #[test]
    fn j1_short_promises_use_the_registered_otherwise_only_at_the_promise_boundary() {
        let current = crate::dialect::j1_role_term("아니면").unwrap().0;
        for (timing, expected) in [
            ("먼저", ShortPromise::Before), ("마치면", ShortPromise::After), ("내내", ShortPromise::Invariant),
        ] {
            let source = format!("#!日本語\n() 使う:手続き := {{ {timing} ((1 + 2) > 0) {current} 물림. 1 表示. }}.");
            let parsed = parse(&source).unwrap();
            let TopLevelItem::SeedDef(seed) = &parsed.items[0];
            let Stmt::Contract { id, mode: ContractMode::Abort, .. } = &seed.body.as_ref().unwrap().stmts[0]
                else { panic!("expected a short promise"); };
            assert_eq!(parsed.origin.short_promise(*id), Some(expected));
            assert!(parse(&source.replace(current, "아니면")).unwrap_err().message.contains("E_J1_UNREGISTERED_SURFACE"));
            let retired = source.replace(current, "でなければ");
            let error = parse(&retired).unwrap_err();
            assert!(error.message.contains("E_J1_RETIRED_TERM"));
            assert_eq!(&retired[error.span.start..error.span.end], "でなければ");
            let late = source.replace("{ ", "{ 1 表示. ");
            assert!(parse(&late).is_err());
        }
        assert!(parse("#!日本語\nそうでなければ := 3. そうでなければ 表示.").is_ok());
        assert!(crate::parse_v25("() 일:움직씨 := { 먼저 (1 > 0) 아니면 물림. 1 보여주기. }.", "ko.ddn").is_ok());
        assert!(crate::parse_v25("() 일:움직씨 := { 먼저 (1 > 0) そうでなければ 물림. 1 보여주기. }.", "ko.ddn").is_err());
    }

    #[test]
    fn j1_choice_is_an_expression_and_does_not_consume_statement_blocks() {
        let source = "#!日本語\n((1 < 2)なら \"가\" そうでなければ \"나\") 表示.";
        parse(source).unwrap();
        assert!(parse(&source.replace("そうでなければ", "でなければ")).is_err());
        assert!(parse(&source.replace("そうでなければ \"나\"", "")).is_err());
        parse("#!日本語\n(1 < 2)なら { \"가\" 表示. } そうでなければ { \"나\" 表示. }.").unwrap();
    }

    #[test]
    fn j1_otherwise_term_only_changes_the_conditional_slot() {
        let source = "#!日本語
매마디:手続き := { (1 == 2)なら { 1 表示. } そうでなければ { 2 表示. }. }.";
        parse(source).unwrap();
        let old = source.replace("そうでなければ", "でなければ");
        let error = parse(&old).unwrap_err();
        assert_eq!(&old[error.span.start..error.span.end], "でなければ");
        assert!(error.message.contains("そうでなければ"));
        assert!(parse("#!日本語
매마디:手続き := { でなければ := 3. でなければ 表示. }.").is_ok());
    }

    #[test]fn r31_j1_role_spellings_are_not_global_user_name_reservations(){
        let p=parse("#!日本語\n(表示:有理数~を) F:有理数:関数 := { F <- 表示. }.\n実行:手続き := { ((3,1) 有理数) 表示. }.").unwrap();
        assert_eq!(p.items.len(),2);
        let p=parse("#!日本語\n(真:真偽~を) F:真偽:関数 := { F <- 真. }.\n実行:手続き := { 真 表示. }.").unwrap();
        let TopLevelItem::SeedDef(seed)=&p.items[1];assert!(matches!(&seed.body.as_ref().unwrap().stmts[0],Stmt::Show{expr:Expr{kind:ExprKind::Literal(Literal::Bool(true)),..},..}));
        assert!(parse("#!日本語\n(表示:有理数~を) F:有理数:関数 := { ((1,1) 有理数) 表示. }.").unwrap_err().message.contains("E_SEMSSI_OUTPUT_EFFECT"));
        assert!(parse("#!日本語\n(表示:有理数~を) F:手続き := { ((1,1) 有理数) 表示. }.").unwrap_err().message.contains("ROLE_AMBIGUOUS"));
    }
}

#[cfg(test)]
mod r31_pin_label_source_tests{
    use super::*;
    fn arg(program:&CanonProgram)->&ArgBinding{
        let seed=program.items.iter().map(|TopLevelItem::SeedDef(seed)|seed)
            .find(|seed|matches!(seed.seed_kind,SeedKind::Umjikssi)).unwrap();
        let Stmt::Show{expr,..}=&seed.body.as_ref().unwrap().stmts[0] else{panic!("show")};
        let ExprKind::Call{args,..}=&expr.kind else{panic!("call")}; &args[0]
    }
    #[test]fn r31_j1_pin_label_ko_value_range_stays_separate(){
        let raw="실행:움직씨 := { ((값=거짓) 아님) 보여주기. }.";
        let program=crate::parse_v25_with_mode(raw,"main.ddn",ParseMode::Strict).unwrap();
        let arg=arg(&program);let label=program.origin.authored_pin_label_spans[&arg.id];
        assert_eq!(&raw[label.start..label.end],"값");assert_eq!(&raw[arg.span.start..arg.span.end],"거짓");
        assert_eq!(arg.span,arg.expr.span);assert_ne!(label,arg.span);
    }
    #[test]fn r31_j1_pin_label_japanese_token_survives_canonicalization(){
        let raw="#!日本語\n(値:真偽) F:真偽:関数 := { F <- 値. }.\n実行:手続き := { ((値=偽) F) 表示. }.";
        let syntax=crate::ddl::CheckedJ1Profile::resolve(crate::ddl::J1_SOURCE_PROFILE).unwrap();
        let mut program=Parser::parse_j1_v25_with_mode(raw,"main.ddn",syntax,ParseMode::Strict).unwrap();
        crate::canonicalize(&mut program).unwrap();
        let arg=arg(&program);let label=program.origin.authored_pin_label_spans[&arg.id];
        assert_eq!(&raw[label.start..label.end],"値");assert_eq!(&raw[arg.span.start..arg.span.end],"偽");
        assert_eq!(label.end-label.start,3);assert_eq!(arg.span,arg.expr.span);assert_eq!(program.origin.source,raw);
    }
}


#[cfg(test)]
mod type_reference_prefix_sites {
    use super::*;
    fn parse(source:&str)->(TypeRef,Vec<(String,Span,bool)>){
        let tokens=Lexer::new(source).tokenize().unwrap();Parser::parse_type_reference_prefix(source,tokens).unwrap()
    }
    #[test]
    fn named_type_and_applied_constructor_have_distinct_exact_syntax_roles(){
        let source="(점수표)차림";let(ty,sites)=parse(source);
        assert_eq!(ty,TypeRef::Applied{name:"차림".into(),args:vec![TypeRef::Named("점수표".into())]});
        assert_eq!(sites.len(),2);assert!(sites[0].2);assert!(!sites[1].2);
        for(name,span,_)in sites{assert_eq!(&source[span.start..span.end],name);}
    }
    #[test]
    fn proof_expression_variables_are_not_named_type_sites(){
        let(ty,sites)=parse("(점수표 != 0)보임");assert!(matches!(ty,TypeRef::Applied{..}));
        assert!(sites.iter().all(|(_,_,named)|!*named));
    }
}

#[cfg(test)]
mod sum_binder_capture_guidance_tests {
    #[test]
    fn a_name_cut_into_a_particle_says_how_to_keep_it_whole() {
        let source = |extra: &str, read: &str| format!("병사:임자 := {{ 이름:글. }}.\n실행:움직씨 := {{\n철수:병사 := (이름=\"철수\")인 병사.\n{extra}\n이전표적:(병사)가리킴 := 철수 가리키기.\n읽은것:(병사,가리킴안됨)맺음 := {read} 읽기.\n}}.\n() 실행.");
        let error = crate::parse_v25(&source("이전 := 1.", "이전표적"), "name.ddn").unwrap_err();
        assert_eq!(error.code(), "E_PARTICLE_NAME_AMBIGUOUS", "{error}");
        assert!(error.message.contains("`(이전표적) 읽기`처럼"), "{}", error.message);
        // The way it names must work, and a real particle keeps its own refusal.
        for (extra, read) in [("이전 := 1.", "(이전표적)"), ("", "이전표적")] {
            crate::parse_v25(&source(extra, read), "name.ddn").unwrap_or_else(|error| panic!("{read}: {error}"));
        }
        let error = crate::parse_v25(&source("", "이전표적을"), "name.ddn").unwrap_err();
        assert!(error.message.contains("E_VC04_REFERENCE_RECEIVER"), "{error}");
    }

    #[test]
    fn a_refused_received_name_tells_a_way_that_works() {
        let choice = "고:고름씨 := { $빔. $수(받:바른수). }.\n";
        let arms = "고.$수(받=3) 에 따라 { 고.$빔이면 { }. 고.$수(받)이면 { 받 보여주기. }. }.";
        let mover = format!("() 일:움직씨 := {{ {arms} }}.\n");
        for (source, way, other) in [
            (format!("{choice}받 := 1.\n{arms}"), "움직씨로 빼세요", "`채비`의"),
            (format!("{choice}채비 {{ 받:바른수 := 1. }}.\n{arms}"), "`채비`의 `받` 이름을 다른 이름으로", "움직씨"),
            (format!("{choice}채비 {{ 받:바른수 := 1. }}.\n{mover}() 일."), "`채비`의 `받` 이름을 다른 이름으로", "움직씨로"),
        ] {
            let error = crate::parse_v25(&source, "arm.ddn").unwrap_err();
            assert_eq!(error.code(), "E_SUM_MATCH_BINDER_CAPTURE", "{source}");
            assert!(error.message.contains(way) && !error.message.contains(other), "{}", error.message);
        }
        for source in [
            format!("{choice}{mover}받 := 1.\n() 일.\n받 보여주기."),
            format!("{choice}채비 {{ 물:바른수 := 1. }}.\n{arms}"),
        ] {
            crate::parse_v25(&source, "arm.ddn").unwrap_or_else(|error| panic!("{source}: {error}"));
        }
    }
}

#[cfg(test)]
mod rd458_history_tests {
    use super::*;

    #[test]
    fn rd458_history_surface_requires_the_history_parser() {
        for (source, site) in [
            ("무늬 <- 정규식{\"a\"}.", "정규식"),
            ("무늬 <- (#regex)글무늬{a}.", "(#regex)글무늬{a}"),
            ("(\"a\", \"a\") 정규맞추기 보여주기.", "정규맞추기"),
            ("(\"a\", \"a\") 정규찾기 보여주기.", "정규찾기"),
            ("(\"a\", \"a\", \"b\") 정규바꾸기 보여주기.", "정규바꾸기"),
            ("(\"a\", \"a\") 정규나누기 보여주기.", "정규나누기"),
            ("(\"a\", \"a\") 정규캡처하기 보여주기.", "정규캡처하기"),
            ("(\"a\", \"a\") 정규이름캡처하기 보여주기.", "정규이름캡처하기"),
        ] {
            let error = crate::parse_v25_with_mode(source, "main.ddn", ParseMode::Strict).unwrap_err();
            assert_eq!(error.code(), "E_REGEX_MIGRATION_REQUIRED", "{source}");
            assert_eq!(source.get(error.span.start..error.span.end), Some(site));
            crate::parse_v25_with_mode(source, "history.ddn", ParseMode::HistoricalMigrationEvidence)
                .unwrap_or_else(|error| panic!("{source}: {error}"));
        }
    }
}

#[cfg(test)]
mod rd552_single_bare_name_tests {
    use super::*;

    #[test]
    fn definition_heads_preserve_registered_particle_suffixes() {
        for name in ["물차이", "물높이", "저수차이", "최고속도", "물사과"] {
            let source = format!("{name} (처음물:바른수, 잔량:바른수 --> 바른수) := 처음물 - 잔량.\n(잔량=3, 처음물=10) {name} 보여주기.");
            let program = crate::parse_v25_with_mode(&source, "main.ddn", ParseMode::Strict).unwrap();
            let TopLevelItem::SeedDef(definition) = &program.items[0];
            assert_eq!(definition.canonical_name, name);
            let Stmt::Show { expr, .. } = program.root_stmts.last().unwrap() else { panic!("show") };
            assert!(matches!(&expr.kind, ExprKind::Call { func, .. } if func == name));
        }
    }

    #[test]
    fn attached_iteration_still_routes_to_the_root_statement_parser() {
        let source = "목록들 := 차림[1, 2]. 목록들마다 { 목록들 보여주기. }.";
        let program = crate::parse_v25_with_mode(source, "main.ddn", ParseMode::Strict).unwrap();
        assert!(matches!(program.root_stmts.last(), Some(Stmt::ForEach { item, .. }) if item == "목록들"));
        let source = "점검마다{점검해}:움직씨 := { 1 보여주기. }.";
        let program = crate::parse_v25_with_mode(source, "main.ddn", ParseMode::Strict).unwrap();
        let TopLevelItem::SeedDef(definition) = &program.items[0];
        assert_eq!(definition.canonical_name, "점검마다");
    }

    #[test]
    fn explicit_foreach_keeps_the_registered_call_before_its_relation() {
        for spelling in ["자르기에", "자르기 에"] {
            let source = format!("글값 := \"abc\".\n(글자) (글값, \"\") {spelling} 대해 {{ 글자 보여주기. }}.");
            let program = crate::parse_v25_with_mode(&source, "main.ddn", ParseMode::Strict)
                .unwrap_or_else(|error| panic!("{source}: {error:?}"));
            let Stmt::ForEach { iterable, .. } = program.root_stmts.last().unwrap() else { panic!("foreach"); };
            assert!(matches!(&iterable.kind, ExprKind::Call { func, .. } if func == "자르기"), "{source}");
        }
    }

    #[test]
    fn unresolved_attached_name_keeps_the_whole_authored_span() {
        let source = "(값:바른수~이) 두배:바른수:셈씨 := { 두배 <- 값 * 2. }. (물차이 두배) 보여주기.";
        let program = crate::parse_v25_with_mode(source, "main.ddn", ParseMode::Strict).unwrap();
        let Stmt::Show { expr, .. } = program.root_stmts.last().unwrap() else { panic!("show") };
        let ExprKind::Call { args, .. } = &expr.kind else { panic!("call") };
        assert!(matches!(&args[0].expr.kind, ExprKind::Var(name) if name == "물차이"));
        let span = args[0].expr.span;
        assert_eq!(&source[span.start..span.end], "물차이");
    }

    #[test]
    fn complete_bound_name_does_not_require_an_unused_prefix() {
        for declaration in ["", "마을 <- 9.\n", "마을집 <- 9.\n"] {
            let source = format!("(값:수~을) 두배:수:셈씨 := {{ 두배 <- 값 * 2. }}.\n{declaration}마을물 <- 3.\n(마을물 두배) 보여주기.\n");
            let program = crate::parse_v25_with_mode(&source, "main.ddn", ParseMode::Strict).unwrap();
            let Stmt::Show { expr, .. } = program.root_stmts.last().unwrap() else { panic!("show") };
            let ExprKind::Call { func, args } = &expr.kind else { panic!("call") };
            assert_eq!(func, "두배");
            assert_eq!(args[0].resolved_pin.as_deref(), Some("값"));
            assert!(matches!(&args[0].expr.kind, ExprKind::Var(name) if name == "마을물"));
            let TopLevelItem::SeedDef(definition) = &program.items[0];
            assert_eq!(program.origin.authored_call_candidates.get(&expr.id), Some(&vec![definition.id]));
        }
    }

    #[test]
    fn whole_name_requires_an_actual_callable_and_compatible_pin() {
        let source = "(값:수~을) 두배:수:셈씨 := { 두배 <- 값 * 2. }.\n마을물 <- 3.\n(마을물 두배) 보여주기.\n";
        for invalid in [
            source.replace("마을물 두배", "마을물 모르는함수"),
            source.replace("마을물 <- 3.", "마을물 <- \"글\"."),
            source.replace("(값:수~을) 두배", "(값:수~을, 다른값:수~에) 두배"),
            source.replace("(마을물 두배)", "(마을물 4 두배)"),
            source.replace("(마을물 두배)", "(마을물 4~을 두배)"),
        ] {
            assert!(crate::parse_v25_with_mode(&invalid, "main.ddn", ParseMode::Strict).is_err(), "{invalid}");
        }
    }

    #[test]
    fn actual_registered_particle_collision_still_requires_boundary() {
        let source = "(값:수~물) 두배:수:셈씨 := { 두배 <- 값 * 2. }.\n마을 <- 9.\n마을물 <- 3.\n(마을물 두배) 보여주기.\n";
        let error = crate::parse_v25_with_mode(source, "main.ddn", ParseMode::Strict).unwrap_err();
        assert_eq!(error.code(), "E_PARTICLE_NAME_AMBIGUOUS");
        for name in ["마을물~물", "마을~물"] {
            let explicit = source.replace("마을물 두배", &format!("{name} 두배"));
            assert!(crate::parse_v25_with_mode(&explicit, "main.ddn", ParseMode::Strict).is_ok());
        }
    }
}

#[cfg(test)]
mod j1_numeric_particle_tests {
    use super::*;

    fn parse(source: &str) -> Result<CanonProgram, ParseError> {
        Parser::parse_j1_v25_with_mode(source, "main.ddn",
            crate::ddl::CheckedJ1Profile::resolve(crate::ddl::J1_SOURCE_PROFILE).unwrap(), ParseMode::Strict)
    }

    const DEFINITION: &str = "#!日本語\n(元:有理数~から, 数:有理数~を) 引く:有理数:関数 := { 元 - 数 -> 引く. }.\n";

    #[test]
    fn number_particle_is_bound_by_declared_call() {
        for call in ["(10から 3~を 引く) 表示.", "10から 3を 引く 表示.",
            "(10~から 3~を 引く) 表示.", "(10~から 3を 引く) 表示."] {
            let source = format!("{DEFINITION}{call}\n");
            let program = parse(&source).unwrap_or_else(|error| panic!("{call}: {error}"));
            let Stmt::Show { expr, .. } = program.root_stmts.last().unwrap() else { panic!("show") };
            let ExprKind::Call { func, args } = &expr.kind else { panic!("call") };
            assert_eq!(func, "引く");
            assert_eq!(args[0].resolved_pin.as_deref(), Some("元"));
            assert_eq!(args[1].resolved_pin.as_deref(), Some("数"));
            let particle = program.origin.authored_particle_spans[&args[0].id];
            assert_eq!(&source[particle.start..particle.end], "から");
        }
    }

    #[test]
    fn unknown_or_ambiguous_particle_is_not_admitted() {
        let unknown = format!("{DEFINITION}(10まで 3~を 引く) 表示.\n");
        let unknown_error = parse(&unknown).unwrap_err();
        assert!(unknown_error.message.contains("해당하는 핀이 없습니다"));
        assert_eq!(&unknown[unknown_error.span.start..unknown_error.span.end], "まで");
        let ambiguous = format!("{}(10から 3~から 引く) 表示.\n", DEFINITION.replace("数:有理数~を", "数:有理数~から"));
        assert_eq!(parse(&ambiguous).unwrap_err().code(), "E_PARSE_CALL_JOSA_AMBIGUOUS");
        assert_eq!(parse(&ambiguous.replace("10から", "10~から")).unwrap_err().code(), "E_PARSE_CALL_JOSA_AMBIGUOUS");
        assert!(parse("#!日本語\n(10余分 3~を sin) 表示.\n").is_err());
    }
}

#[cfg(test)]
mod missing_particle_diagnostic_tests {
    use super::*;

    #[test]
    fn bound_name_list_reports_missing_particles_with_declared_example() {
        let prefix = "솔:바른수 := 1. 미리:바른수 := 2. 첫등:바른수 := 3.\n(주는이:바른수~이~가, 받는이:바른수~에게, 등잔:바른수~을~를) 건네다:움직씨 := { }.\n";
        let source = format!("{prefix}솔 미리 첫등 건네기.");
        let error = crate::parse_v25_with_mode(&source, "main.ddn", ParseMode::Strict).unwrap_err();
        assert_eq!(error.code(), "E_PARSE");
        assert_eq!(&source[error.span.start..error.span.end], "미리");
        assert!(error.message.contains("조사 누락"));
        assert!(error.message.contains("솔~이 미리~에게 첫등~을 건네기."));
        let corrected = format!("{prefix}솔~이 미리~에게 첫등~을 건네기.");
        crate::parse_v25_with_mode(&corrected, "main.ddn", ParseMode::Strict).unwrap();
        let missing_stop = format!("{prefix}솔\n미리 보여주기.");
        let error = crate::parse_v25_with_mode(&missing_stop, "main.ddn", ParseMode::Strict).unwrap_err();
        assert_eq!(error.message, MISSING_STMT_PERIOD_MESSAGE);
        let end = missing_stop.find("\n미리 보여주기.").unwrap();
        assert_eq!((error.span.start, error.span.end), (end, end));
    }
}

#[cfg(test)]
mod v131_period_diagnostic_tests {
    use super::*;

    fn assert_missing(source: &str, text: &str) {
        let error = crate::parse_v25_with_mode(source, "main.ddn", ParseMode::Strict).unwrap_err();
        let end = source.find(text).unwrap() + text.len();
        assert_eq!(error.code(), "E_PARSE", "{source:?}");
        assert_eq!(error.message, MISSING_STMT_PERIOD_MESSAGE, "{source:?}");
        assert_eq!((error.span.start, error.span.end), (end, end), "{source:?}");
    }

    #[test]
    fn v131_period_points_to_previous_statement_end() {
        assert_missing("3 -> 첫거리.\n4 -> 둘째거리\n(첫거리 + 둘째거리) 보여주기.", "4 -> 둘째거리");
        assert_missing("첫거리 <- 3.\n둘째거리 <- 5\n(첫거리 + 둘째거리) 보여주기.", "둘째거리 <- 5");
        assert_missing("첫거리 <- 3.\n첫거리 보여주기", "첫거리 보여주기");
        assert_missing("3 보여주기\r\n4 보여주기.", "3 보여주기");
        assert_missing("실행:움직씨 := { 3 보여주기\n}.", "3 보여주기");
        assert_missing("실행:움직씨 := { 3 보여주기 }.", "3 보여주기");
    }

    #[test]
    fn v131_period_preserves_other_parser_rules() {
        let old = crate::parse_v25_with_mode("3 -> 첫거리(4).", "main.ddn", ParseMode::Strict).unwrap_err();
        assert!(old.message.starts_with("넣을 값을 앞에, 셈씨 이름을 뒤에 적으세요"), "{}", old.message);
        for source in [
            "3 -> 첫거리.\n4 -> 둘째거리.\n(첫거리 + 둘째거리) 보여주기.",
            "첫거리 <- 3.\n둘째거리 <- 5.\n(첫거리 +\n 둘째거리) 보여주기.",
            "첫거리 <-\n 3.\n첫거리 보여주기.",
            "실행:움직씨 := { 3 보여주기. }.",
        ] {
            assert!(crate::parse_v25_with_mode(source, "main.ddn", ParseMode::Strict).is_ok(), "{source:?}");
        }
    }

    #[test]
    fn v131_period_japanese_keeps_role_grammar() {
        let profile = crate::ddl::CheckedJ1Profile::resolve(crate::ddl::J1_SOURCE_PROFILE).unwrap();
        for (source, text) in [
            ("#!日本語\n3 表示\n4 表示.", "3 表示"),
            ("#!日本語\n3 表示", "3 表示"),
            ("#!日本語\n3 -> 値.\n4 -> 次\n(値 + 次) 表示.", "4 -> 次"),
        ] {
            let error = Parser::parse_j1_v25_with_mode(source, "main.ddn", profile, ParseMode::Strict).unwrap_err();
            let end = source.find(text).unwrap() + text.len();
            assert_eq!(error.message, "文の最後に半角のピリオドを付けてください。例: 1 表示.", "{source:?}");
            assert_eq!((error.span.start, error.span.end), (end, end), "{source:?}");
        }
        assert!(Parser::parse_j1_v25_with_mode("#!日本語\n3 表示.\n4 表示.", "main.ddn", profile, ParseMode::Strict).is_ok());
    }
}

#[cfg(test)]
mod integer_migration_tests {
    use super::*;

    #[test]
    fn retired_integer_public_calls_and_types_require_migration() {
        for spelling in ["큰바른수", "bigint", "big_int"] {
            for source in [format!("(\"7\") {spelling} 보여주기."), format!("값:{spelling} := 7.")] {
                let error = crate::parse_v25_with_mode(&source, "main.ddn", ParseMode::Strict).unwrap_err();
                assert_eq!(error.code(), "E_INTEGER_MIGRATION_REQUIRED", "{source}: {error}");
                assert_eq!(source.get(error.span.start..error.span.end), Some(spelling));
                assert!(error.message.contains("바른수"));
                crate::parse_v25_with_mode(&source, "history.ddn", ParseMode::HistoricalMigrationEvidence)
                    .unwrap_or_else(|error| panic!("{source}: {error}"));
            }
        }
        assert!(!crate::stdlib::minimal_stdlib_sigs().iter().any(|sig| sig.name == "큰바른수"));
    }

    #[test]
    fn retired_spelling_does_not_rebind_a_user_definition() {
        let source = "(값:바른수) 큰바른수:바른수:셈씨 := { 큰바른수 <- 값. }. (7) 큰바른수 보여주기.";
        crate::parse_v25_with_mode(source, "main.ddn", ParseMode::Strict).unwrap();
    }

    #[test]
    fn deferred_body_sees_names_bound_later_in_the_program() {
        let refused = [
            "물 <- 1.\n알리기:움직씨 := { (물가 절댓값) 보여주기. }.\n물가 <- -5.\n() 알리기.\n",
            "(물:바른수) 셈하기:바른수:셈씨 := { 셈하기 <- (물가 절댓값). }.\n물가 := -5.\n((1) 셈하기) 보여주기.\n",
            "물 <- 1.\n(시작)할때 { (물가 절댓값) 보여주기. }.\n물가 <- -5.\n",
            "물 <- 1.\n(매마디)마다 { (물가 절댓값) 보여주기. 물가 <- -5. }.\n",
            "알리기:움직씨 := { (참가 글로) 보여주기. }.\n참가 <- 5.\n() 알리기.\n",
        ];
        for source in refused {
            let error = crate::parse_v25_with_mode(source, "main.ddn", ParseMode::Strict).unwrap_err();
            assert_eq!(error.code(), "E_PARTICLE_NAME_AMBIGUOUS", "{source}");
        }
        let accepted = [
            // A statement at the top level runs before the later name exists.
            "물 <- 1.\n(물가 절댓값) 보여주기.\n물가 <- -5.\n",
            "물 <- 1.\n알리기:움직씨 := { ((물가) 절댓값) 보여주기. }.\n물가 <- -5.\n() 알리기.\n",
            "물 <- 1.\n알리기:움직씨 := { (물~가 절댓값) 보여주기. }.\n물가 <- -5.\n() 알리기.\n",
            // Another definition's local name is not visible here.
            "물 <- 1.\n알리기:움직씨 := { (물가 절댓값) 보여주기. }.\n다른것:움직씨 := { 물가 := -5. }.\n() 알리기.\n",
            "물 <- 1.\n알리기:움직씨 := { (물이 절댓값) 보여주기. }.\n물가 <- -5.\n() 알리기.\n",
        ];
        for source in accepted {
            assert!(crate::parse_v25_with_mode(source, "main.ddn", ParseMode::Strict).is_ok(), "{source}");
        }
    }
    #[test]
    fn a_callable_with_one_bare_pin_takes_the_possessive_particle() {
        let define = "(값:바른수) 두배:바른수:셈씨 := { 두배 <- 값 * 2. }.\n";
        for call in ["(3의 두배) 보여주기.", "(3~의 두배) 보여주기.", "물 <- 3. (물의 두배) 보여주기.", "((3) 두배) 보여주기."] {
            let source = format!("{define}{call}");
            assert!(crate::parse_v25_with_mode(&source, "main.ddn", ParseMode::Strict).is_ok(), "{call}");
        }
        for source in [
            format!("{define}(3을 두배) 보여주기."),
            "((7.5)을 반올림) 보여주기.".into(),
            "(값:바른수~을) 두배:바른수:셈씨 := { 두배 <- 값 * 2. }. (3의 두배) 보여주기.".into(),
            "(값:바른수, 몫:바른수) 곱셈:바른수:셈씨 := { 곱셈 <- 값 * 몫. }. (3의 곱셈) 보여주기.".into(),
            "(값:바른수) 알리기:움직씨 := { 값 보여주기. }. (3의) 알리기.".into(),
        ] {
            assert!(crate::parse_v25_with_mode(&source, "main.ddn", ParseMode::Strict).is_err(), "{source}");
        }
    }
    #[test]
    fn a_particle_right_after_a_negative_value_is_refused() {
        for (source, guide) in [
            ("(-7을 절댓값) 보여주기.", "`((-7)의 절댓값)`"),
            ("(-0.5의 절댓값) 보여주기.", "`((-0.5)의 절댓값)`"),
            ("(3 * -10의 절댓값) 보여주기.", "`((-10)의 절댓값)`"),
            ("ㄱ <- 7. (-ㄱ의 절댓값) 보여주기.", "`((-ㄱ)의 절댓값)`"),
            ("(-7.5를 반올림) 보여주기.", "`((-7.5)의 반올림)`"),
            ("ㄱ <- 7. (-ㄱ~의 절댓값) 보여주기.", "`((-ㄱ)의 절댓값)`"),
            ("(물:바른수~을, 몫:바른수~으로) 빼기셈:바른수:셈씨 := { 빼기셈 <- 물 - 몫. }. (-7을 3으로 빼기셈) 보여주기.", "`((-7)을 3으로 빼기셈)`"),
        ] {
            let error = crate::parse_v25_with_mode(source, "main.ddn", ParseMode::Strict).unwrap_err();
            assert_eq!(error.code(), "E_PARTICLE_NEGATIVE_AMBIGUOUS", "{source}: {}", error.message);
            assert!(error.message.contains(guide), "{}", error.message);
        }
        for source in ["(3 - 10의 절댓값) 보여주기.", "((-7)의 절댓값) 보여주기.", "(-(7의 절댓값)) 보여주기.", "((-7) 절댓값) 보여주기."] {
            assert!(crate::parse_v25_with_mode(source, "main.ddn", ParseMode::Strict).is_ok(), "{source}");
        }
    }

}
