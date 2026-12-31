// Existing CLI argument surface; all computation lives in common workflows.
use std::path::PathBuf;
use std::ffi::OsString;
use clap::{Parser,Subcommand,ValueEnum};
#[derive(Parser)]
#[command(name="ddonirang-tool")]
struct Cli {#[command(subcommand)] command:Command}
#[derive(Subcommand)]
enum Command {
    WorldDiff {
        baseline: PathBuf,
        candidate: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        madi: Option<u64>,
        #[arg(long, default_value = "world.unspecified")]
        world_id: String,
        #[arg(long, default_value = "unattributed_candidate")]
        candidate_origin: String,
    },
    #[command(hide = true)]
    RunLegacyLatency {
        source: String,
        #[arg(long)] sam: Option<PathBuf>,
        #[arg(long)] madi: Option<u32>,
        #[arg(long, default_value = "0")] seed: String,
        #[arg(long)] latency_madi: u64,
        #[arg(long)] legacy_trace: bool,
        #[arg(long)] geoul_out: Option<PathBuf>,
        #[arg(long)] project_recording: bool,
        #[arg(long, requires = "project_recording")] legacy_geoul_output: bool,
        #[arg(long, hide = true, requires = "geoul_out", conflicts_with_all = ["project_recording", "sam"])]
        legacy_neutral_manifest: bool,
        #[arg(long)] geoul_record_out: Option<PathBuf>,
        #[arg(long)] run_manifest: Option<PathBuf>,
        #[arg(long, hide = true, requires_all = ["project_recording", "geoul_out", "run_manifest"], conflicts_with_all = ["proof_out", "contract_evidence_out"])]
        bogae_playback_out: Option<PathBuf>,
        #[arg(long, hide = true, requires = "bogae_playback_out")]
        bogae_playback_console: bool,
        #[arg(long, hide = true, requires = "bogae_playback_out", conflicts_with = "bogae_playback_console")]
        bogae_overlay: Option<String>,
        #[arg(long, hide = true, requires = "bogae_playback_out", conflicts_with = "bogae_playback_console")]
        bogae_skin: Option<PathBuf>,
        #[arg(long, hide = true, requires_all = ["project_recording", "geoul_out"])]
        contract_evidence_out: Option<PathBuf>,
        #[arg(long, hide = true, requires_all = ["project_recording", "geoul_out"])]
        proof_out: Option<PathBuf>,
        #[arg(long, hide = true, requires = "proof_out")]
        proof_cert_key: Option<PathBuf>,
        #[arg(long)] diag: Option<PathBuf>,
    },
    #[command(hide = true)]
    RunWebLivePlayback {
        source: String,
        #[arg(long)]
        profile: String,
        #[arg(long)]
        madi: u32,
        #[arg(long)]
        madi_hz: u32,
        #[arg(long)]
        sam_live_port: u16,
        #[arg(long)]
        bogae_out: PathBuf,
    },
    Patch { #[command(subcommand)] command: PatchCommands },
    Goap {
        #[command(subcommand)]
        command: GoapCommands,
    },
    Intent {
        #[command(subcommand)]
        command: IntentCommands,
    },
    Observation {
        #[command(subcommand)]
        command: ObservationCommands,
    },
    Nurigym {
        #[command(subcommand)]
        command: NuriGymCommands,
    },
    Edu {
        #[command(subcommand)]
        command: EduCommands,
    },
    Evolve {
        #[command(subcommand)]
        command: EvolveCommands,
    },
    Social {
        #[command(subcommand)]
        command: SocialCommands,
    },
    EvolvingUniverse {
        #[command(subcommand)]
        command: EvolvingUniverseCommands,
    },
    Universe {
        #[command(subcommand)]
        command: UniverseCommands,
    },
    Heal {
        #[command(subcommand)]
        command: HealCommands,
    },
    Gateway {
        #[command(subcommand)]
        command: GatewayCommands,
    },
    Doc {
        #[command(subcommand)]
        command: DocCommands,
    },
    Reward {
        #[command(subcommand)]
        command: RewardCommands,
    },
    Infer {
        #[command(subcommand)]
        command: InferCommands,
    },
    Tensor {
        #[command(subcommand)]
        command: TensorCommands,
    },
    Gaji {
        #[command(subcommand)]
        command: GajiCommands,
    },
    Numeric {
        #[command(subcommand)]
        command: NumericCommands,
    },
    Symbolic {
        #[command(subcommand)]
        command: SymbolicCommands,
    },
    Swarm {
        #[command(subcommand)]
        command: SwarmCommands,
    },
    Eco {
        #[command(subcommand)]
        command: EcoCommands,
    },
    Dotbogi {
        #[command(subcommand)]
        command: DotbogiCommands,
    },
    Bundle {
        #[command(subcommand)]
        command: BundleCommands,
    },
    Workshop {
        #[command(subcommand)]
        command: WorkshopCommands,
    },
    Goal {
        #[command(subcommand)]
        command: GoalCommands,
    },
    Safety {
        #[command(subcommand)]
        command: SafetyCommands,
    },
    Story {
        #[command(subcommand)]
        command: StoryCommands,
    },
    Timeline {
        #[command(subcommand)]
        command: TimelineCommands,
    },
    Geoul {
        #[command(subcommand)]
        command: GeoulCommands,
    },
    Dataset{#[command(subcommand)] command:DatasetCommands},Train{config:PathBuf,#[arg(long)] out:Option<PathBuf>},Eval{config:PathBuf,#[arg(long)] out:Option<PathBuf>},Check{file:PathBuf},Build{file:PathBuf},Replay{#[command(subcommand)] command:ReplayCommands},Bdl{#[command(subcommand)] command:BdlCommands},Lint{file:PathBuf,#[arg(long)] suggest_patch:bool,#[arg(long)] out:Option<PathBuf>},Latency{#[command(subcommand)] command:LatencyCommands},Cert{#[command(subcommand)] command:CertCommands},Proof{#[command(subcommand)] command:ProofCommands},#[command(flatten)]
    Project(ProjectCommand),
    Warp {
        #[command(subcommand)]
        command: WarpCommands,
    },
    Asset {
        #[command(subcommand)]
        command: AssetCommands,
    },
    Bogae {
        #[command(subcommand)]
        command: BogaeCommands,
    },
    Imitation {
        config: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    #[command(name = "run-closed-project-default", hide = true)]
    RunClosedProjectDefault {
        file: PathBuf,
        #[arg(long)]
        trace_tier: String,
        #[arg(long)]
        display_parse_warnings: bool,
        #[arg(long, hide = true)]
        legacy_pack_display: bool,
        #[arg(long, hide = true)]
        legacy_error_display: bool,
        #[arg(long)]
        madi: Option<std::num::NonZeroU32>,
        #[arg(long)]
        seed: Option<String>,
        #[arg(long)]
        sam: Option<PathBuf>,
        #[arg(long)]
        age_target: Option<String>,
        #[arg(long)]
        solveplan_out: Option<PathBuf>,
        #[arg(long)]
        bogae_out: Option<PathBuf>,
        #[arg(long, value_enum, requires = "bogae_out")]
        bogae_codec: Option<crate::bogae_bdl::BogaeCodec>,
        #[arg(long)]
        state: Vec<String>,
    },
    #[command(name = "test-realms")]
    TestRealms {
        file: PathBuf,
        #[arg(long, default_value_t = 1)]
        threads: usize,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[doc(hidden)]
#[derive(Subcommand)]
pub enum ProjectCommand {
    #[command(name = "project-normalize")]
    ProjectNormalize {
        input: PathBuf,
        #[arg(long = "out")]
        out: Option<PathBuf>,
    },
    #[command(name = "project-discover")]
    ProjectDiscover {
        start: Option<PathBuf>,
        #[arg(long = "project")]
        project: Option<PathBuf>,
        #[arg(long = "virtual")]
        virtual_request: Option<PathBuf>,
        #[arg(long = "out")]
        out: Option<PathBuf>,
    },
    #[command(name = "project-graph")]
    ProjectGraph {
        input: PathBuf,
        #[arg(long = "out")]
        out: Option<PathBuf>,
    },
    #[command(name = "project-symbols")]
    ProjectSymbols {
        input: PathBuf,
        #[arg(long = "out")]
        out: Option<PathBuf>,
    },
    #[command(name = "project-lock")]
    ProjectLock {
        input: PathBuf,
        #[arg(long = "frozen")]
        frozen: bool,
        #[arg(long = "out")]
        out: Option<PathBuf>,
    },
    #[command(name = "project-run")]
    ProjectRun {
        start: Option<PathBuf>,
        #[arg(long = "project")]
        project: Option<PathBuf>,
        #[arg(long = "virtual")]
        virtual_source: Option<PathBuf>,
        #[arg(long = "target")]
        target: Option<String>,
        #[arg(long = "inspect-graph")]
        inspect_graph: bool,
        #[arg(long = "inspect-lock")]
        inspect_lock: bool,
        #[arg(long = "out")]
        out: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum AssetCommands {
    Manifest {
        root: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum BogaeCommands {
    Edit {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 0)]
        dx: i32,
        #[arg(long, default_value_t = 0)]
        dy: i32,
        #[arg(long)]
        color: Option<String>,
    },
    Bundle {
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        mapping: Option<PathBuf>,
        #[arg(long)]
        scene: Option<PathBuf>,
        #[arg(long)]
        assets: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum WarpCommands {
    Bench {
        file: PathBuf,
        #[arg(long, value_enum, default_value_t = WarpBackendArg::Cpu)]
        backend: WarpBackendArg,
        #[arg(long, value_enum, default_value_t = WarpPolicyArg::Strict)]
        policy: WarpPolicyArg,
        #[arg(long, default_value_t = 1)]
        threads: usize,
        #[arg(long)]
        measure: bool,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(clap::ValueEnum, Clone, Debug)]
enum WarpBackendArg {
    Off,
    Cpu,
    Gpu,
}

impl WarpBackendArg {
    fn to_core(self) -> ddonirang_core::WarpBackend {
        match self {
            WarpBackendArg::Off => ddonirang_core::WarpBackend::Off,
            WarpBackendArg::Cpu => ddonirang_core::WarpBackend::Cpu,
            WarpBackendArg::Gpu => ddonirang_core::WarpBackend::Gpu,
        }
    }
}

#[derive(clap::ValueEnum, Clone, Debug)]
enum WarpPolicyArg {
    Strict,
    Fast,
}

impl WarpPolicyArg {
    fn to_core(self) -> ddonirang_core::WarpPolicy {
        match self {
            WarpPolicyArg::Strict => ddonirang_core::WarpPolicy::Strict,
            WarpPolicyArg::Fast => ddonirang_core::WarpPolicy::Fast,
        }
    }
}

#[derive(Subcommand)]
enum GoapCommands {
    Plan {
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum IntentCommands {
    Inspect {
        #[arg(long)]
        geoul: PathBuf,
        #[arg(long)]
        madi: Option<u64>,
        #[arg(long)]
        agent: Option<u64>,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    Mock {
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 0)]
        agent_id: u64,
        #[arg(long, default_value_t = 0)]
        madi: u64,
        #[arg(long, default_value_t = 0)]
        recv_seq: u64,
    },
    Merge {
        #[arg(long = "in")]
        inputs: Vec<PathBuf>,
        #[arg(long)]
        madi: Option<u64>,
        #[arg(long)]
        agent: Option<u64>,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum ObservationCommands {
    Canon {
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum NuriGymCommands {
    Spec {
        #[arg(long)]
        from: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        slots: Option<u32>,
    },
    View {
        #[arg(long)]
        spec: PathBuf,
    },
    Run {
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum EduCommands {
    Accuracy {
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum EvolveCommands {
    Run {
        #[arg(long = "pack")]
        pack: PathBuf,
        #[arg(long)]
        seed: u64,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    Emit {
        #[arg(long = "pack")]
        pack: PathBuf,
        #[arg(long)]
        seed: u64,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        meta: PathBuf,
    },
}

#[derive(Subcommand)]
enum SocialCommands {
    Simulate {
        #[arg(long = "input")]
        input: PathBuf,
        #[arg(long = "out")]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum EvolvingUniverseCommands {
    Run {
        #[arg(long = "pack")]
        pack: PathBuf,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum UniverseCommands {
    Pack {
        #[arg(long = "in")]
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    Unpack {
        #[arg(long = "in")]
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Subcommand)]
enum HealCommands {
    Run {
        #[arg(long = "pack")]
        pack: PathBuf,
        #[arg(long = "out")]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum GatewayCommands {
    Serve {
        #[arg(long)]
        world: PathBuf,
        #[arg(long, default_value_t = 1)]
        threads: usize,
        #[arg(long)]
        input: Option<PathBuf>,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        realms: Option<u64>,
        #[arg(long, value_enum, default_value_t = GatewayInputFormatArg::Auto)]
        input_format: GatewayInputFormatArg,
        #[arg(long)]
        listen: Option<String>,
        #[arg(long, value_enum, default_value_t = GatewayListenProtoArg::Tcp)]
        listen_proto: GatewayListenProtoArg,
        #[arg(long)]
        listen_max_events: Option<u64>,
        #[arg(long)]
        listen_timeout_ms: Option<u64>,
        #[arg(long)]
        send: Option<PathBuf>,
        #[arg(long, value_enum, default_value_t = GatewayInputFormatArg::Auto)]
        send_format: GatewayInputFormatArg,
    },
    #[command(name = "load-sim")]
    LoadSim {
        #[arg(long, default_value_t = 100)]
        clients: u64,
        #[arg(long, default_value_t = 60)]
        ticks: u64,
        #[arg(long, default_value_t = 0)]
        seed: u64,
        #[arg(long, default_value_t = 1)]
        realms: u64,
        #[arg(long = "tick-hz", default_value_t = 60)]
        tick_hz: u64,
        #[arg(long, default_value_t = 1)]
        threads: usize,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(clap::ValueEnum, Clone, Copy, Debug)]
enum GatewayInputFormatArg {
    Auto,
    Detjson,
    Jsonl,
    Sam,
}

impl GatewayInputFormatArg {
    fn to_core(self) -> crate::gateway_workflow::InputFormat {
        match self {
            GatewayInputFormatArg::Auto => crate::gateway_workflow::InputFormat::Auto,
            GatewayInputFormatArg::Detjson => crate::gateway_workflow::InputFormat::DetJson,
            GatewayInputFormatArg::Jsonl => crate::gateway_workflow::InputFormat::Jsonl,
            GatewayInputFormatArg::Sam => crate::gateway_workflow::InputFormat::Sam,
        }
    }
}

#[derive(clap::ValueEnum, Clone, Copy, Debug)]
enum GatewayListenProtoArg {
    Tcp,
    Udp,
}

impl GatewayListenProtoArg {
    fn to_core(self) -> crate::gateway_workflow::ListenProtocol {
        match self {
            GatewayListenProtoArg::Tcp => crate::gateway_workflow::ListenProtocol::Tcp,
            GatewayListenProtoArg::Udp => crate::gateway_workflow::ListenProtocol::Udp,
        }
    }
}

#[derive(Subcommand)]
enum DocCommands {
    Verify {
        #[arg(long)]
        pack: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    Build {
        #[arg(long, default_value = "dist/malmoi")]
        out: PathBuf,
    },
}
#[derive(Subcommand)]
enum RewardCommands {
    Check {
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum InferCommands {
    Mlp {
        model: PathBuf,
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum TensorCommands {
    Validate {
        #[arg(long = "in")]
        input: PathBuf,
    },
    Hash {
        #[arg(long = "in")]
        input: PathBuf,
    },
    Canon {
        #[arg(long = "in")]
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Subcommand)]
enum GajiCommands {
    #[command(flatten)]
    Local(crate::gaji_local_deploy::GajiLocalCommands),
    #[command(hide = true)]
    Plan {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    #[command(hide = true)]
    LifecyclePlan {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    Registry {
        #[command(subcommand)]
        command: crate::gaji_registry::RegistryCommands,
    },
    Lock {
        #[arg(long)]
        root: Option<PathBuf>,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        registry_index: Option<PathBuf>,
        #[arg(long)]
        snapshot_id: Option<String>,
        #[arg(long)]
        index_root_hash: Option<String>,
        #[arg(long)]
        trust_root_hash: Option<String>,
        #[arg(long)]
        trust_root_source: Option<String>,
        #[arg(long)]
        audit_last_hash: Option<String>,
    },
}

#[derive(Subcommand)]
enum NumericCommands {
    Factor {
        integer: Option<String>,
        #[arg(long, value_enum, default_value_t = NumericFactorModeArg::Complete)]
        mode: NumericFactorModeArg,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long = "budget-ops", default_value_t = 10_000)]
        budget_ops: u64,
        #[arg(long)]
        resume: Option<PathBuf>,
        #[arg(long = "job-out")]
        job_out: Option<PathBuf>,
    },
}

#[derive(clap::ValueEnum, Clone, Debug, PartialEq, Eq)]
enum NumericFactorModeArg {
    Complete,
    Step,
}

#[derive(Subcommand)]
enum SymbolicCommands {
    Canon {
        input: String,
    },
    Simplify {
        input: String,
    },
    Expand {
        input: String,
    },
    Factor {
        input: String,
    },
    Diff {
        input: String,
        #[arg(long, default_value = "x")]
        var: String,
    },
    Integrate {
        input: String,
        #[arg(long, default_value = "x")]
        var: String,
    },
    Equiv {
        lhs: String,
        rhs: String,
    },
    RelationCanon {
        lhs: String,
        rhs: String,
    },
    ProveEq {
        lhs: String,
        rhs: String,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum SwarmCommands {
    Collision {
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum EcoCommands {
    MacroMicro {
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    NetworkFlow {
        input: PathBuf,
        #[arg(long, default_value_t = 1)]
        madi: u64,
        #[arg(long, default_value = "0x2a")]
        seed: String,
        #[arg(long, default_value = "0.01")]
        threshold: String,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    AbmSpatial {
        input: PathBuf,
        #[arg(long, default_value_t = 1)]
        madi: u64,
        #[arg(long, default_value = "0x2a")]
        seed: String,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum DotbogiCommands {
    Case {
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        after_state_out: Option<PathBuf>,
        #[arg(long)]
        report_out: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum BundleCommands {
    Parity {
        bundle_in: PathBuf,
        inputs: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        wasm_hash: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum WorkshopCommands {
    Gen {
        #[arg(long)]
        geoul: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    Apply {
        #[arg(long)]
        workshop: PathBuf,
        #[arg(long)]
        patch: PathBuf,
    },
    Open {
        #[arg(long)]
        workshop: PathBuf,
    },
}
#[derive(Subcommand)]
enum GoalCommands {
    Parse {
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    Plan {
        #[arg(long)]
        actions: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum SafetyCommands {
    Check {
        #[arg(long)]
        rules: PathBuf,
        #[arg(long)]
        intent: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum StoryCommands {
    Make {
        #[arg(long)] geoul: PathBuf,
        #[arg(long)] out: PathBuf,
    },
}
#[derive(Subcommand)]
enum TimelineCommands {
    Make {
        #[arg(long)] geoul: PathBuf,
        #[arg(long)] story: PathBuf,
        #[arg(long)] out: PathBuf,
    },
}
#[derive(Clone, Copy, ValueEnum)]
enum PatchPreviewFormat {
    Diff,
    Json,
}

#[derive(Subcommand)]
enum PatchCommands {
    Propose { file: PathBuf, #[arg(long)] out: Option<PathBuf> },
    Preview { patch: PathBuf, #[arg(long, default_value = "diff")] format: PatchPreviewFormat },
    Approve { patch: PathBuf, #[arg(long)] out: Option<PathBuf>, #[arg(long)] yes: bool, #[arg(long)] notes: Option<String> },
    Apply { patch: PathBuf, #[arg(long)] approval: PathBuf, #[arg(long)] out: Option<PathBuf>, #[arg(long)] in_place: bool },
    Verify { patch: PathBuf, #[arg(long)] approval: PathBuf, #[arg(long)] tests: Option<PathBuf>, #[arg(long)] walk: Option<String> },
}

#[derive(Subcommand)]
enum GeoulCommands {
    Hash { #[arg(long)] geoul: PathBuf },
    Query {
        #[arg(long)] geoul: PathBuf,
        #[arg(long)] madi: u64,
        #[arg(long)] key: String,
        #[arg(long)] entry: Option<PathBuf>,
    },
    Backtrace {
        #[arg(long)] geoul: PathBuf,
        #[arg(long)] key: String,
        #[arg(long)] from: u64,
        #[arg(long)] to: u64,
        #[arg(long)] entry: Option<PathBuf>,
    },
    Record {
        #[command(subcommand)]
        command: GeoulRecordCommands,
    },
    Seek {
        #[arg(long)] geoul: PathBuf,
        #[arg(long)] madi: u64,
    },
}
#[derive(Subcommand)]
enum GeoulRecordCommands {
    Check { input: PathBuf },
    Make { input: PathBuf, #[arg(long)] out: Option<PathBuf> },
}
#[derive(Subcommand)]
enum ReplayCommands {
    Branch{#[arg(long)] geoul:PathBuf,#[arg(long)] at:u64,#[arg(long)] inject_sam:PathBuf,#[arg(long)] out:PathBuf,#[arg(long)] entry:Option<PathBuf>},
    Verify{#[arg(long)] geoul:PathBuf,#[arg(long)] entry:Option<PathBuf>,#[arg(long)] until:Option<u64>,#[arg(long)] seek:Option<u64>},
    Diff{#[arg(long)] a:PathBuf,#[arg(long)] b:PathBuf,#[arg(long)] out:PathBuf,#[arg(long)] no_summary:bool},
}
#[derive(Subcommand)]
enum DatasetCommands {
    Export {
        #[arg(long)] geoul: PathBuf,
        #[arg(long, default_value = "nurigym_v0")] format: String,
        #[arg(long)] out: PathBuf,
        #[arg(long, default_value = "nurigym.unknown")] env_id: String,
    },
}

#[derive(Subcommand)]
enum BdlCommands {Packet{#[command(subcommand)] command:BdlPacketCommands}}
#[derive(Subcommand)]
enum BdlPacketCommands {
    Wrap{input:PathBuf,#[arg(long)] out:PathBuf},
    Unwrap{input:PathBuf,#[arg(long)] out:PathBuf},
}
#[derive(Subcommand)]
enum LatencyCommands {
    Simulate {
        #[arg(long="L", default_value_t=3)] l_madi:u64,
        #[arg(long, value_enum, default_value_t=LatencyModeArg::Fixed)] mode:LatencyModeArg,
        #[arg(long, default_value_t=10)] count:u64,
        #[arg(long, default_value_t=0)] seed:u64,
        #[arg(long="current-madi", default_value_t=0)] current_madi:u64,
        #[arg(long)] out:Option<PathBuf>,
    },
}
#[derive(clap::ValueEnum, Clone, Copy, Debug)]
enum LatencyModeArg { Fixed, Jitter }
impl LatencyModeArg {
    fn to_core(self)->ddonirang_core::seulgi::latency::LatencyMode {
        match self {
            Self::Fixed=>ddonirang_core::seulgi::latency::LatencyMode::Fixed,
            Self::Jitter=>ddonirang_core::seulgi::latency::LatencyMode::Jitter,
        }
    }
}
#[derive(Subcommand)]
enum CertCommands {
    Keygen {
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        seed: Option<String>,
    },
    Sign {
        #[arg(long = "in")]
        input: PathBuf,
        #[arg(long)]
        key: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    Verify {
        #[arg(long = "in")]
        input: PathBuf,
    },
    VerifyProofCertificate {
        #[arg(long = "in")]
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum ProofCommands {
    Verify {
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    Replay {
        input: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    ProveSymbolicEq {
        lhs: String,
        rhs: String,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    ProveRelationEq {
        first_lhs: String,
        first_rhs: String,
        second_lhs: String,
        second_rhs: String,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    RewriteChain {
        from: String,
        to: String,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

pub fn run(args:impl IntoIterator<Item=OsString>)->i32{
    let mut args = args.into_iter();
    let program = args.next();
    let command = args.next();
    if command.as_deref() == Some(std::ffi::OsStr::new("build-schema")) {
        use crate::cli_terminal::CliTerminalClass;

        let (Some(input), Some(output)) = (args.next(), args.next()) else {
            eprintln!("???: cargo run -p ddonirang-tool -- build-schema <??.ddn> [??.json]");
            return CliTerminalClass::Usage.exit_code();
        };

        return match build_schema_file(&input.to_string_lossy(), &output.to_string_lossy()) {
            Ok(()) => CliTerminalClass::Success.exit_code(),
            Err(error) => {
                eprintln!("{error}");
                CliTerminalClass::Operation.exit_code()
            }
        };
    }
    let cli=match Cli::try_parse_from(program.into_iter().chain(command).chain(args)){Ok(value)=>value,Err(error)=>{let code=error.exit_code();let _=error.print();return code;}};
    let result=match cli.command{
        Command::WorldDiff { baseline, candidate, out, madi, world_id, candidate_origin } =>
            crate::world_diff_workflow::run(
                &baseline, &candidate, out.as_deref(), madi,
                &world_id, &candidate_origin, world_diff_run_snapshot,
            ),
        Command::RunLegacyLatency{source,sam,madi,seed,latency_madi,legacy_trace,geoul_out,project_recording,legacy_geoul_output,legacy_neutral_manifest,geoul_record_out,run_manifest,bogae_playback_out,bogae_playback_console,bogae_overlay,bogae_skin,contract_evidence_out,proof_out,proof_cert_key,diag} => {
            crate::latency_cli::run_v1_tape(&source,sam.as_deref(),madi,&seed,latency_madi,legacy_trace,geoul_out.as_deref(),diag.as_deref(),project_recording,legacy_geoul_output,legacy_neutral_manifest,crate::latency_cli::ProjectSidecars{record:geoul_record_out.as_deref(),manifest:run_manifest.as_deref(),contract_evidence:contract_evidence_out.as_deref(),proof:proof_out.as_deref(),proof_cert_key:proof_cert_key.as_deref(),playback:bogae_playback_out.as_deref(),playback_console:bogae_playback_console,playback_overlay:bogae_overlay.as_deref(),playback_skin:bogae_skin.as_deref()})
        }
        Command::RunWebLivePlayback { source, profile, madi, madi_hz, sam_live_port, bogae_out } =>
            crate::runtime_surface::run_web_live_playback(&source, &profile, madi, madi_hz, sam_live_port, &bogae_out),
        Command::Goap { command: GoapCommands::Plan { input, out } } =>
            crate::goap_workflow::run_plan(&input, out.as_deref()),
        Command::Intent { command } => match command {
            IntentCommands::Inspect { geoul, madi, agent, out } =>
                crate::intent_workflow::run_inspect(&geoul, madi, agent, out.as_deref()),
            IntentCommands::Mock { input, out, agent_id, madi, recv_seq } =>
                crate::intent_workflow::run_mock(&input, &out, agent_id, madi, recv_seq),
            IntentCommands::Merge { inputs, madi, agent, out } =>
                crate::intent_workflow::run_merge(&inputs, madi, agent, out.as_deref()),
        },
        Command::Observation { command: ObservationCommands::Canon { input, out } } =>
            crate::observation_workflow::run_canon(&input, out.as_deref()),
        Command::Nurigym { command } => match command {
            NuriGymCommands::Spec { from, out, slots } => {
                let out = out.unwrap_or_else(|| crate::paths::build_dir().join("nurigym"));
                crate::nurigym_workflow::run_spec(&from, &out, slots)
            }
            NuriGymCommands::View { spec } => crate::nurigym_workflow::run_view(&spec),
            NuriGymCommands::Run { input, out } => {
                let out = out.unwrap_or_else(|| crate::paths::build_dir().join("nurigym"));
                crate::nurigym_workflow::run_episode_file(&input, &out)
            }
        },
        Command::Edu { command: EduCommands::Accuracy { input, out } } =>
            crate::edu_workflow::run_accuracy(&input, out.as_deref()),
        Command::Swarm { command: SwarmCommands::Collision { input, out } } =>
            crate::swarm_workflow::run_collision(&input, out.as_deref()),
        Command::Evolve { command } => match command {
            EvolveCommands::Run { pack, seed, out } =>
                crate::evolve_workflow::run(crate::evolve_workflow::EvolveRunOptions { pack, seed, out }).map(|_| ()),
            EvolveCommands::Emit { pack, seed, out, meta } =>
                crate::evolve_workflow::emit(crate::evolve_workflow::EvolveEmitOptions { pack, seed, out, meta }).map(|_| ()),
        },
        Command::Social { command: SocialCommands::Simulate { input, out } } =>
            crate::social_workflow::run_simulate(&input, out.as_deref()),
        Command::EvolvingUniverse { command: EvolvingUniverseCommands::Run { pack, seed, out } } =>
            crate::evolving_universe_workflow::run(
                crate::evolving_universe_workflow::EvolvingUniverseOptions { pack, seed, out },
            ),
        Command::Universe { command } => match command {
            UniverseCommands::Pack { input, out } => crate::universe_workflow::run_pack(&input, &out),
            UniverseCommands::Unpack { input, out } => crate::universe_workflow::run_unpack(&input, &out),
        },
        Command::Heal { command: HealCommands::Run { pack, out } } =>
            crate::heal_workflow::run_pack(&pack, out.as_deref()),
        Command::Gateway { command } => match command {
            GatewayCommands::Serve {
                world,
                threads,
                input,
                out,
                realms,
                input_format,
                listen,
                listen_proto,
                listen_max_events,
                listen_timeout_ms,
                send,
                send_format,
            } => {
                let options = crate::gateway_workflow::ServeOptions {
                    world,
                    threads,
                    input,
                    out,
                    realms,
                    input_format: input_format.to_core(),
                    listen_addr: listen,
                    listen_proto: listen_proto.to_core(),
                    listen_max_events,
                    listen_timeout_ms,
                    send_path: send,
                    send_format: send_format.to_core(),
                };
                crate::gateway_workflow::run_serve(options)
            }
            GatewayCommands::LoadSim {
                clients,
                ticks,
                seed,
                realms,
                tick_hz,
                threads,
                out,
            } => {
                let options = crate::gateway_workflow::LoadSimOptions {
                    clients,
                    ticks,
                    seed,
                    realms,
                    tick_hz,
                    threads,
                    out,
                };
                crate::gateway_workflow::run_load_sim(options)
            }
        },
        Command::Doc { command: DocCommands::Verify { pack, out } } =>
            crate::docset_workflow::run_verify(crate::docset_workflow::DocVerifyOptions { pack, out }),
        Command::Doc { command: DocCommands::Build { out } } =>
            crate::docset_workflow::run_build(crate::docset_workflow::DocBuildOptions { out }),
        Command::Reward { command: RewardCommands::Check { input, out } } =>
            crate::reward_workflow::run_reward_check(&input, out.as_deref()),
        Command::Infer { command: InferCommands::Mlp { model, input, out } } =>
            crate::infer_workflow::run_mlp(&model, &input, out.as_deref()),
        Command::Tensor { command } => match command {
            TensorCommands::Validate { input } => crate::tensor_artifact::run_validate(&input),
            TensorCommands::Hash { input } => crate::tensor_artifact::run_hash(&input),
            TensorCommands::Canon { input, out } => crate::tensor_artifact::run_canon(&input, &out),
        },
        Command::Gaji { command: GajiCommands::Registry { command } } => command.run(),
        Command::Gaji { command: GajiCommands::Local(command) } => command.run(),
        Command::Gaji { command: GajiCommands::Plan { input, out } } =>
            crate::gaji_plan_workflow::run_gaji_plan(&input, out.as_deref()),
        Command::Gaji { command: GajiCommands::LifecyclePlan { input, out } } =>
            crate::gaji_plan_workflow::run_gaji_lifecycle_plan(&input, out.as_deref()),
        Command::Gaji { command: GajiCommands::Lock {
            root, out, registry_index, snapshot_id, index_root_hash,
            trust_root_hash, trust_root_source, audit_last_hash,
        } } => {
            use crate::gaji_lock_workflow::{apply_registry_meta_from_index, run_gaji_lock_with_options, LockWriteOptions};
            let root = root.unwrap_or_else(|| PathBuf::from("."));
            let out = out.unwrap_or_else(|| root.join("ddn.lock"));
            let mut options = LockWriteOptions {
                snapshot_id, index_root_hash, trust_root_hash, trust_root_source, audit_last_hash,
            };
            registry_index.as_deref()
                .map_or(Ok(()), |index| apply_registry_meta_from_index(&mut options, index))
                .and_then(|()| run_gaji_lock_with_options(&root, &out, &options))
        }
        Command::Numeric { command } => match command {
            NumericCommands::Factor { integer, mode, out, budget_ops, resume, job_out } => match mode {
                NumericFactorModeArg::Complete => match integer.as_deref() {
                    Some(input) => crate::numeric_workflow::run_factor_complete(input, out.as_deref()),
                    None => Err("E_NUMERIC_FACTOR_INPUT_REQUIRED complete mode requires integer".to_string()),
                },
                NumericFactorModeArg::Step => crate::numeric_workflow::run_factor_step(
                    integer.as_deref(), resume.as_deref(), budget_ops, job_out.as_deref(),
                ),
            },
        },
        Command::Symbolic { command } => match command {
                SymbolicCommands::Canon { input } => crate::symbolic_workflow::run_canon(&input),
                SymbolicCommands::Simplify { input } => crate::symbolic_workflow::run_simplify(&input),
                SymbolicCommands::Expand { input } => crate::symbolic_workflow::run_expand(&input),
                SymbolicCommands::Factor { input } => crate::symbolic_workflow::run_factor(&input),
                SymbolicCommands::Diff { input, var } => crate::symbolic_workflow::run_diff(&input, &var),
                SymbolicCommands::Integrate { input, var } => {
                    crate::symbolic_workflow::run_integrate(&input, &var)
                }
                SymbolicCommands::Equiv { lhs, rhs } => crate::symbolic_workflow::run_equiv(&lhs, &rhs),
                SymbolicCommands::RelationCanon { lhs, rhs } => {
                    crate::symbolic_workflow::run_relation_canon(&lhs, &rhs)
                }
                SymbolicCommands::ProveEq { lhs, rhs, out } => {
                    crate::symbolic_workflow::run_prove_eq(&lhs, &rhs, out.as_deref())
                }
        },
        Command::Eco { command } => run_eco(command),
        Command::Dotbogi { command: DotbogiCommands::Case { input, out, after_state_out, report_out } } =>
            crate::dotbogi_workflow::run_case(crate::dotbogi_workflow::DotbogiCaseOptions {
                input: &input,
                out: out.as_deref(),
                after_state_out: after_state_out.as_deref(),
                report_out: report_out.as_deref(),
            }),
        Command::Bundle { command: BundleCommands::Parity { bundle_in, inputs, out, wasm_hash } } =>
            crate::seulgi_bundle_workflow::run_parity(&bundle_in, &inputs, out.as_deref(), wasm_hash.as_deref()),
        Command::Workshop { command } => match command {
            WorkshopCommands::Gen { geoul, out } =>
                crate::workshop_workflow::run_gen(&geoul, &out),
            WorkshopCommands::Apply { workshop, patch } =>
                crate::workshop_workflow::run_apply(&workshop, &patch),
            WorkshopCommands::Open { workshop } =>
                crate::workshop_workflow::run_open(&workshop),
        },
        Command::Goal { command: GoalCommands::Parse { input, out } } =>
            crate::goal_workflow::run_parse(&input, out.as_deref()),
        Command::Goal { command: GoalCommands::Plan { actions, out } } =>
            crate::goal_workflow::run_plan(&actions, out.as_deref()),
        Command::Safety { command: SafetyCommands::Check { rules, intent, out } } =>
            crate::safety_workflow::run_check(&rules, &intent, out.as_deref()),
        Command::Dataset { command: DatasetCommands::Export { geoul, format, out, env_id } } =>
            crate::dataset_workflow::run_export(&geoul, &format, &out, &env_id),
      Command::Train{config,out} => crate::train_workflow::run_train(&config,out.as_deref()),
        Command::Eval{config,out}=>crate::eval_workflow::run_eval(&config,out.as_deref()),
      Command::Check{file}|Command::Build{file}=>crate::source_frontdoor_workflow::run_check_or_build_legacy_internal_custody(&file,crate::source_frontdoor_workflow::LegacyInternalCheckArgs{emit_schema:true}),
      Command::Story { command: StoryCommands::Make { geoul, out } } =>
        crate::story_timeline_workflow::run_sealed_story_make(&geoul, &out),
      Command::Timeline { command: TimelineCommands::Make { geoul, story, out } } =>
        crate::story_timeline_workflow::run_sealed_timeline_make(&geoul, &story, &out),
      Command::Geoul { command: GeoulCommands::Hash { geoul } } =>
        crate::geoul_workflow::run_sealed_geoul_hash(&geoul),
      Command::Geoul { command: GeoulCommands::Query { geoul, madi, key, entry } } =>
        crate::replay_observation::run_geoul_query(&geoul, madi, &key, entry.as_deref()),
      Command::Geoul { command: GeoulCommands::Backtrace { geoul, key, from, to, entry } } =>
        crate::replay_observation::run_geoul_backtrace(&geoul, &key, from, to, entry.as_deref()),
      Command::Geoul { command: GeoulCommands::Record { command: GeoulRecordCommands::Make { input, out } } } =>
        crate::geoul_workflow::run_sealed_geoul_record_make(&input, out.as_deref()),
      Command::Geoul { command: GeoulCommands::Record { command: GeoulRecordCommands::Check { input } } } =>
        crate::geoul_workflow::run_sealed_geoul_record_check(&input),
      Command::Geoul { command: GeoulCommands::Seek { geoul, madi } } =>
        crate::geoul_workflow::run_sealed_geoul_seek(&geoul, madi),
      Command::Replay{command:ReplayCommands::Branch{geoul,at,inject_sam,out,entry}}=>crate::replay_branch_common::run(&geoul,at,&inject_sam,&out,entry.as_deref()),
      Command::Replay{command:ReplayCommands::Verify{geoul,entry,until,seek}}=>crate::replay_observation::run_verify(&geoul,entry.as_deref(),until,seek),
      Command::Replay{command:ReplayCommands::Diff{a,b,out,no_summary}}=>crate::replay_diff::run_diff(crate::replay_diff::ReplayDiffOptions{a,b,out,write_summary:!no_summary}),
      Command::Bdl{command:BdlCommands::Packet{command}}=>match command{
        BdlPacketCommands::Wrap{input,out}=>crate::bdl_packet::wrap_packet(&input,&out),
        BdlPacketCommands::Unwrap{input,out}=>crate::bdl_packet::unwrap_packet(&input,&out),
      },
      Command::Project(command) => return run_project_command(command),
      Command::Asset { command: AssetCommands::Manifest { root, out } } =>
          crate::asset_manifest::run_manifest(&root, out.as_deref())
              .map_err(|error| format!("E_ASSET_MANIFEST {error}")),
      Command::Bogae { command: BogaeCommands::Edit { input, out, dx, dy, color } } =>
          crate::bogae_edit_workflow::run_edit(crate::bogae_edit_workflow::BogaeEditOptions {
              input: &input, output: &out, dx, dy, color: color.as_deref(),
          }).map_err(|error| format!("E_BOGAE_EDIT {error}")),
      Command::Bogae { command: BogaeCommands::Bundle { out, mapping, scene, assets } } =>
          crate::bogae_bundle_workflow::run_bundle(crate::bogae_bundle_workflow::BogaeBundleOptions {
              out_dir: &out,
              mapping: mapping.as_deref(),
              scene: scene.as_deref(),
              assets_dir: assets.as_deref(),
          }).map_err(|error| format!("E_BOGAE_BUNDLE {error}")),
      Command::Warp { command: WarpCommands::Bench { file, backend, policy, threads, measure, out } } =>
          crate::warp_workflow::run_warp_bench_workflow(
              &file, backend.to_core(), policy.to_core(), threads, measure, out.as_deref(),
          ).map(|rendered| print!("{rendered}")),
      Command::Imitation { config, out } =>
          crate::imitation_workflow::run_imitation(&config, out.as_deref()),
      Command::RunClosedProjectDefault { file, trace_tier, display_parse_warnings, legacy_pack_display, legacy_error_display, madi, seed, sam, age_target, solveplan_out, bogae_out, bogae_codec, state } =>
          crate::latency_cli::run_closed_project_default(
              &file, &trace_tier, display_parse_warnings, legacy_pack_display, legacy_error_display,
              madi.map(std::num::NonZeroU32::get), seed.as_deref(), sam.as_deref(), age_target.as_deref(), solveplan_out.as_deref(), bogae_out.as_deref(), bogae_codec, &state,
          ),
      Command::TestRealms { file, threads, out } =>
          crate::test_workflow::run_realms_test(&file, threads, out.as_deref()),
      Command::Patch { command } => {
          use crate::patch_workflow as patch;
          match command {
              PatchCommands::Propose { file, out } => patch::run_propose(&file, out.as_deref()),
              PatchCommands::Preview { patch: file, format } => {
                  let format = match format {
                      PatchPreviewFormat::Diff => patch::PreviewFormat::Diff,
                      PatchPreviewFormat::Json => patch::PreviewFormat::Json,
                  };
                  patch::run_preview(&file, format)
              }
              PatchCommands::Approve { patch: file, out, yes, notes } => {
                  let out = out.unwrap_or_else(|| crate::paths::build_dir().join("ddn.patch.approval.json"));
                  patch::run_approve(&file, &out, yes, notes)
              }
              PatchCommands::Apply { patch: file, approval, out, in_place } =>
                  patch::run_apply(&file, &approval, out.as_deref(), in_place),
              PatchCommands::Verify { patch: file, approval, tests, walk } =>
                  patch::run_verify(&file, &approval, tests.as_deref(), walk.as_deref()),
          }
      }
      Command::Lint { file, suggest_patch, out } => {
          crate::source_frontdoor_workflow::run_lint_supported_profile(
              &file, "v1-core-v25", suggest_patch, out.as_deref(),
          ).map(|output| {
              for warning in output.warnings {
                  eprintln!("{warning}");
              }
              print!("{}", output.stdout);
          }).map_err(|error| error.to_string())
      }
      Command::Latency{command:LatencyCommands::Simulate{l_madi,mode,count,seed,current_madi,out}}=>
        crate::latency_cli::run_simulate(l_madi,mode.to_core(),count,seed,current_madi,out.as_deref()),
      Command::Cert{command}=>match command{
        CertCommands::Keygen{out,seed}=>crate::cert::run_keygen(&out,seed.as_deref()),
        CertCommands::Sign{input,key,out}=>crate::cert::run_sign(&input,&key,&out),
        CertCommands::Verify{input}=>crate::cert::run_verify(&input),
        CertCommands::VerifyProofCertificate{input,out}=>crate::cert::run_verify_proof_certificate(&input,out.as_deref()),
      },
      Command::Proof{command}=>match command{
        ProofCommands::Verify{input,out}=>crate::proof_cli::run_verify(&input,out.as_deref()),
        ProofCommands::Replay{input,out}=>crate::proof_cli::run_replay(&input,out.as_deref()),
        ProofCommands::ProveSymbolicEq{lhs,rhs,out}=>crate::proof_cli::run_prove_symbolic_eq(&lhs,&rhs,out.as_deref()),
        ProofCommands::ProveRelationEq{first_lhs,first_rhs,second_lhs,second_rhs,out}=>crate::proof_cli::run_prove_relation_eq(&first_lhs,&first_rhs,&second_lhs,&second_rhs,out.as_deref()),
        ProofCommands::RewriteChain{from,to,out}=>crate::proof_cli::run_rewrite_chain(&from,&to,out.as_deref()),
      }
    };
    match result{Ok(())=>0,Err(error)=>{eprintln!("{error}");1}}
}

fn world_diff_run_snapshot(
    path: &std::path::Path,
    source: &str,
    madi: u64,
) -> Result<crate::world_diff_workflow::RunSnapshot, String> {
    let path = path.to_string_lossy();
    let ticks = u32::try_from(madi).map_err(|_| "E_WORLD_DIFF_MADI_RANGE")?;
    let result = crate::runtime_surface::run_summary_with_legacy_cli_trace(
        source, &path, Some(ticks), 0, None, None,
        Some(crate::ddn_runtime::SupportedSourceProfile::V1CoreV25),
    )?;
    let (Some(state_hash), Some(trace_hash)) = (
        result.get("state_hash").and_then(serde_json::Value::as_str),
        result.get("trace_hash").and_then(serde_json::Value::as_str),
    ) else {
        return Err(format!("E_WORLD_DIFF_EXECUTION_HASH {path}"));
    };
    if state_hash.is_empty() || trace_hash.is_empty() {
        return Err(format!("E_WORLD_DIFF_EXECUTION_HASH {path}"));
    }
    Ok(crate::world_diff_workflow::RunSnapshot {
        state_hash: state_hash.to_owned(),
        trace_hash: trace_hash.to_owned(),
    })
}

fn run_eco(command: EcoCommands) -> Result<(), String> {
    use crate::cli_terminal::parse_seed_argument;
    use crate::runtime_compatibility_number::Fixed64;

    match command {
        EcoCommands::MacroMicro { input, out } => crate::eco::run_macro_micro(&input, out.as_deref()),
        EcoCommands::NetworkFlow { input, madi, seed, threshold, out } => {
            let seed = parse_seed_argument(&seed).map_err(|error| format!("E_ECO_NETWORK_FLOW_SEED {error}"))?;
            let threshold = Fixed64::parse_literal(&threshold).ok_or_else(||
                format!("E_ECO_NETWORK_FLOW_THRESHOLD threshold 파싱 실패: {threshold}"))?;
            crate::eco::run_network_flow(&input, madi, seed, threshold.raw(), out.as_deref())
        }
        EcoCommands::AbmSpatial { input, madi, seed, out } => {
            let seed = parse_seed_argument(&seed).map_err(|error| format!("E_ECO_ABM_SPATIAL_SEED {error}"))?;
            crate::eco::run_abm_spatial(&input, madi, seed, out.as_deref())
        }
    }
}

// CLI I/O only; local_project owns production and diagnostic identity.
#[doc(hidden)]
pub fn run_project_command(command: ProjectCommand) -> i32 {
    use crate::local_project;

    let (output, out, operation) = match command {
        ProjectCommand::ProjectNormalize { input, out } => (
            read_project_json(&input, "NORMALIZE", local_project::normalize_virtual_project_source_json),
            out,
            "NORMALIZE",
        ),
        ProjectCommand::ProjectDiscover { start, project, virtual_request, out } => {
            let result = if let Some(request) = virtual_request {
                read_project_json(&request, "DISCOVER", local_project::discover_virtual_project_root_json)
            } else {
                local_project::discover_disk_project_root_json(
                    &project_start_path(start), project.as_deref(),
                ).map_err(project_diagnostic)
            };
            (result, out, "DISCOVER")
        }
        ProjectCommand::ProjectGraph { input, out } => (
            read_project_json(&input, "GRAPH", local_project::build_project_graph_json),
            out,
            "GRAPH",
        ),
        ProjectCommand::ProjectSymbols { input, out } => (
            read_project_json(&input, "SYMBOLS", local_project::build_project_symbol_boundary_json),
            out,
            "SYMBOLS",
        ),
        ProjectCommand::ProjectLock { input, frozen, out } => {
            let result = read_project_json(&input, "LOCK", |source| {
                if frozen {
                    local_project::verify_project_gaji_lock_json(source)
                } else {
                    local_project::build_project_gaji_lock_json(source)
                }
            });
            (result, out, "LOCK")
        }
        ProjectCommand::ProjectRun { start, project, virtual_source, target, inspect_graph, inspect_lock, out } => {
            let result = if let Some(source_path) = virtual_source {
                read_project_json(&source_path, "RUN", |source| {
                    local_project::build_project_run_summary_json(source, target.as_deref().unwrap_or(""), inspect_graph, inspect_lock)
                })
            } else {
                local_project::build_disk_project_run_summary_json(
                    &project_start_path(start), project.as_deref(), target.as_deref().unwrap_or("앱"), inspect_graph, inspect_lock,
                ).map_err(project_diagnostic)
            };
            (result, out, "RUN")
        }
    };
    let result = output.and_then(|output| write_project_output(&output, out.as_deref(), operation));
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("{error}");
            2
        }
    }
}

fn project_start_path(start: Option<PathBuf>) -> PathBuf {
    start.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

fn project_diagnostic(error: crate::local_project::LocalProjectError) -> String {
    error.to_json_value().to_string()
}

fn read_project_json(
    input: &std::path::Path,
    operation: &str,
    process: impl FnOnce(&str) -> Result<String, crate::local_project::LocalProjectError>,
) -> Result<String, String> {
    let source = std::fs::read_to_string(input).map_err(|error| {
        format!("E_PROJECT_{operation}_READ 입력 파일을 읽을 수 없습니다: {} ({error})", input.display())
    })?;
    process(&source).map_err(project_diagnostic)
}

fn write_project_output(output: &str, out: Option<&std::path::Path>, operation: &str) -> Result<(), String> {
    if let Some(path) = out {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                format!("E_PROJECT_{operation}_WRITE 출력 폴더를 만들 수 없습니다: {} ({error})", parent.display())
            })?;
        }
        std::fs::write(path, output.as_bytes()).map_err(|error| {
            format!("E_PROJECT_{operation}_WRITE 출력 파일을 쓸 수 없습니다: {} ({error})", path.display())
        })?;
    } else {
        print!("{output}");
    }
    Ok(())
}

fn build_schema_file(input_path: &str, output_path: &str) -> Result<(), String> {
    let source = crate::native_worker::read_source(input_path)?;
    let schema = crate::schema::build_schema(&source, input_path)?;
    if let Some(parent) = std::path::Path::new(output_path).parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("SCHEMA_DIR_CREATE_FAILED: {} ({})", parent.display(), e))?;
    }
    let schema_hash = crate::schema::write_schema(output_path, &schema)?;
    println!("schema_written: {}", output_path);
    println!("schema_hash: {}", schema_hash);
    Ok(())
}

#[doc(hidden)]
pub fn legacy_fixed64_from_f64(value: f64) -> ddonirang_core::Fixed64 {
    use crate::fixed64_boundary::Fixed64FloatBoundary;
    ddonirang_core::Fixed64::from_f64_lossy(value)
}
