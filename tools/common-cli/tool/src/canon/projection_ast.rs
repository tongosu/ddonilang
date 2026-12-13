//! Internal canon projection types shared by the tool and teul CLI.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclKind {
    Gureut,
    Butbak,
}

#[derive(Debug, Clone)]
pub struct DeclItem {
    pub name: String,
    pub kind: DeclKind,
    pub uses_define: bool,
    pub type_name: String,
    pub value: Option<Expr>,
    pub maegim: Option<MaegimSpec>,
}

#[derive(Debug, Clone)]
pub struct MaegimSpec {
    pub fields: Vec<Binding>,
}

#[derive(Debug, Clone)]
pub enum SurfaceStmt {
    RootDecl {
        items: Vec<DeclItem>,
    },
    Decl {
        name: String,
        type_name: String,
        value: Expr,
    },
    SeedDef {
        name: String,
        kind: String,
        params: Vec<Param>,
        body: Vec<SurfaceStmt>,
    },
    Assign {
        target: Path,
        value: Expr,
    },
    Show {
        value: Expr,
    },
    Inspect {
        value: Expr,
    },
    Boim {
        entries: Vec<Binding>,
    },
    BogaeMadangBlock {
        body: String,
    },
    JjaimBlock {
        body: String,
    },
    BogaeDraw,
    If {
        condition: Condition,
        then_body: Vec<SurfaceStmt>,
        else_body: Option<Vec<SurfaceStmt>>,
    },
    Contract {
        kind: ContractKind,
        mode: ContractMode,
        condition: Condition,
        then_body: Option<Vec<SurfaceStmt>>,
        else_body: Vec<SurfaceStmt>,
    },
    Choose {
        branches: Vec<SurfaceChooseBranch>,
        else_body: Option<Vec<SurfaceStmt>>,
        exhaustive: bool,
    },
    PromptChoose {
        branches: Vec<SurfaceChooseBranch>,
        else_body: Option<Vec<SurfaceStmt>>,
    },
    PromptAfter {
        value: Expr,
        body: Vec<SurfaceStmt>,
    },
    PromptCondition {
        condition: Condition,
        body: Vec<SurfaceStmt>,
    },
    PromptBlock {
        body: Vec<SurfaceStmt>,
    },
    ExecPolicyBlock {
        body: String,
    },
    Repeat {
        body: Vec<SurfaceStmt>,
    },
    While {
        condition: Condition,
        body: Vec<SurfaceStmt>,
    },
    ForEach {
        item: String,
        iterable: Expr,
        body: Vec<SurfaceStmt>,
    },
    Hook {
        name: String,
        suffix: HookSuffix,
        body: Vec<SurfaceStmt>,
    },
    Receive {
        kind: Option<String>,
        binding: Option<String>,
        condition: Option<Expr>,
        body: Vec<SurfaceStmt>,
    },
    EventReact {
        kind: String,
        body: Vec<SurfaceStmt>,
    },
    OpenBlock {
        body: Vec<SurfaceStmt>,
    },
    Return {
        value: Expr,
    },
    Send {
        sender: Option<Expr>,
        payload: Expr,
        receiver: Expr,
    },
    Expr {
        value: Expr,
    },
    Break,
    ContinueLoop,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    RootDecl {
        items: Vec<DeclItem>,
    },
    Assign {
        target: Path,
        value: Expr,
    },
    SeedDef {
        name: String,
        kind: String,
        params: Vec<Param>,
        body: Vec<Stmt>,
    },
    Show {
        value: Expr,
    },
    Inspect {
        value: Expr,
    },
    Boim {
        entries: Vec<Binding>,
    },
    BogaeMadangBlock {
        body: String,
    },
    JjaimBlock {
        body: String,
    },
    BogaeDraw,
    If {
        condition: Condition,
        then_body: Vec<Stmt>,
        else_body: Option<Vec<Stmt>>,
    },
    Contract {
        kind: ContractKind,
        mode: ContractMode,
        condition: Condition,
        then_body: Option<Vec<Stmt>>,
        else_body: Vec<Stmt>,
    },
    Choose {
        branches: Vec<ChooseBranch>,
        else_body: Option<Vec<Stmt>>,
        exhaustive: bool,
    },
    PromptChoose {
        branches: Vec<ChooseBranch>,
        else_body: Option<Vec<Stmt>>,
    },
    PromptAfter {
        value: Expr,
        body: Vec<Stmt>,
    },
    PromptCondition {
        condition: Condition,
        body: Vec<Stmt>,
    },
    PromptBlock {
        body: Vec<Stmt>,
    },
    ExecPolicyBlock {
        body: String,
    },
    Repeat {
        body: Vec<Stmt>,
    },
    While {
        condition: Condition,
        body: Vec<Stmt>,
    },
    ForEach {
        item: String,
        iterable: Expr,
        body: Vec<Stmt>,
    },
    Hook {
        name: String,
        suffix: HookSuffix,
        body: Vec<Stmt>,
    },
    Receive {
        kind: Option<String>,
        binding: Option<String>,
        condition: Option<Expr>,
        body: Vec<Stmt>,
    },
    EventReact {
        kind: String,
        body: Vec<Stmt>,
    },
    OpenBlock {
        body: Vec<Stmt>,
    },
    Return {
        value: Expr,
    },
    Send {
        sender: Option<Expr>,
        payload: Expr,
        receiver: Expr,
    },
    Expr {
        value: Expr,
    },
    Break,
    ContinueLoop,
}

#[derive(Debug, Clone, Copy)]
pub enum HookSuffix {
    Halttae,
    Mada,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Literal(Literal),
    Resource(String),
    Template {
        body: String,
    },
    TemplateApply {
        bindings: Vec<Binding>,
        body: String,
    },
    Formula {
        tag: Option<String>,
        body: String,
    },
    PromptExpr {
        expr: Box<Expr>,
    },
    PromptBlock {
        body: String,
    },
    Path(Path),
    FieldAccess {
        target: Box<Expr>,
        field: String,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
    CallIn {
        name: String,
        bindings: Vec<Binding>,
    },
    Pack {
        bindings: Vec<Binding>,
    },
    Unit {
        value: Box<Expr>,
        unit: String,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        left: Box<Expr>,
        op: BinaryOp,
        right: Box<Expr>,
    },
    Pipe {
        left: Box<Expr>,
        kind: PipeKind,
        right: Box<Expr>,
    },
    SeedLiteral {
        param: String,
        body: Box<Expr>,
    },
    Grouped {
        expr: Box<Expr>,
    },
}

#[derive(Debug, Clone)]
pub struct Binding {
    pub name: String,
    pub value: Expr,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub type_name: Option<String>,
    pub default: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct Condition {
    pub expr: Expr,
    pub style: ConditionStyle,
    pub negated: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum ConditionStyle {
    Current,
    Plain,
    Thunk,
}

#[derive(Debug, Clone, Copy)]
pub enum ContractKind {
    Pre,
    Post,
}

#[derive(Debug, Clone, Copy)]
pub enum ContractMode {
    Abort,
    Alert,
}

#[derive(Debug, Clone)]
pub struct ChooseBranch {
    pub condition: Condition,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub struct SurfaceChooseBranch {
    pub condition: Condition,
    pub body: Vec<SurfaceStmt>,
}

#[derive(Debug, Clone, Copy)]
pub enum UnaryOp {
    Neg,
}

#[derive(Debug, Clone, Copy)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    And,
    Or,
    RelationEq,
    Eq,
    NotEq,
    Lt,
    Lte,
    Gt,
    Gte,
}

#[derive(Debug, Clone, Copy)]
pub enum PipeKind {
    Haseo,
    Hago,
}

#[derive(Debug, Clone)]
pub enum Literal {
    Str(String),
    Num(String),
    Bool(bool),
    None,
    Atom(String),
}

#[derive(Debug, Clone)]
pub struct Path {
    pub segments: Vec<String>,
}
