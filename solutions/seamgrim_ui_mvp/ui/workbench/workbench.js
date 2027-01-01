import {offerUpgrade} from './legacy_upgrade.mjs';
import { onRuntimePrefetchProgress, readRuntimePrefetchProgress } from './runtime_prefetch.mjs';
import { bookWords } from './book_words.mjs';
import { inspectWorldNames, showWorldNames } from './world_names.mjs';
import { nextScreenWorkName, screenFileName } from './screen_r1_words.mjs';
import { courseProjectName } from './screen_r1_course_names.mjs';
import {createCurrentModelComparison} from './co_creation/current_model_comparison.mjs';
import {installStageNavigation} from './cleanup/stage_navigation.mjs';
import {installWorkbenchCleanup} from './cleanup/shell.mjs';
import {completionAcceptsKey} from './cleanup/policy.mjs';
performance.mark('seamgrim:module-evaluate');

let cleanupShell=null;
let refreshOwnedSourceMenu=()=>{};
import {mountWorkerInitializationUi} from './worker_initialization_ui.mjs';
import { mountFullView } from './full_view.mjs';
import { mountGuideLine } from './guide_line.mjs';
import { sourceReplaced } from './source_replaced.mjs';
let workerInitializationUi=null;
import { createCoCreation } from './co_creation/co_creation.mjs';
import { createCompletedRunSelection } from './co_creation/completed_run_selection.mjs';
import { installCompletedSceneHost } from './co_creation/completed_scene_host.mjs';
let completedSceneHost = null;
const completedRunSelection=createCompletedRunSelection({readRuns:()=>state.runs});
function archiveRunWithComparisonContext(run,options){
  const project=currentProject();
  completedRunSelection.capture(run,{project:{id:project.id,name:project.name,primaryView:project.primaryView},
    viewConfig:{primary_view:project.primaryView,role:'primary',mode:state.mode},sourceProfile:workbenchSourceProfile(project)});
  return createServerRunArchive(run,options);
}
import { mountCoCreationPanel } from './co_creation/panel.mjs';
import { createEditorCoCreationAdapter, fixedSpeedSuggestion, sourceFromTextarea } from './co_creation/adapter.mjs';
let coCreationFlow = null, coCreationEditEpoch = 0, coCreationApplying = false;
let coCreationExactEdit = null;
let runNotices = {items:[]}, worldNamesRow;
import {textareaSelectionForUtf8Span} from './multilang/source_selection.js';
const coCreationDisplayText = source => source.replace(/\r\n?/g, "\n");
function invalidateCoCreation(reason='edit'){
  workerInitializationUi?.contextChanged();
  workbenchHostExecutionState.failedRunDiagnosticContext = null;
  mathWorkbenchProductHost?.invalidate('원문 전환을 시작해 이전 수학 결과와 요청을 폐기했습니다.');
  for (const changed of projectMathSourceListeners) changed();
  invalidateSelectedTableHost(reason);
  if(coCreationApplying)return;
  coCreationEditEpoch++;coCreationFlow?.invalidate(reason);
  runNotices = {items:[]};
  if(worldNamesRow)showWorldNames(worldNamesRow,'');
}
import { displayMessage,uiMessage } from './display_locale.js';
import {createCurrentProjectLanguageSupport} from './multilang/current_project_languages.js';
import {createAuthoredSourceStorage} from './persistence/authored_source_save.js';
import { installProofSourceInspection } from "./proof_source_inspection.js";
import { mountSelectedTableView } from './bogae/selected_table_view.mjs';
const projectMathSourceListeners = new Set();
// BOGAE_SELECTED_TABLE_HOST_STATE_BEGIN
const selectedTableStateListeners = new Set();
const selectedTableHostState = {contextFence: null, blockedRuns: new Set(), blockedLogical: new Set(), notified: undefined, disposed: false};
// BOGAE_SELECTED_TABLE_HOST_STATE_END
let notebookHost = null;
let waterLedger = null;
import { createGajiController } from "./gaji_controller.js";
import { connectComparison } from "./gaji_comparison.mjs";
import { dropInput, prepareArrows } from "./drop_play.mjs";
import { createEditorPresentation } from "./editor_presentation.js";
import { createApprovedWorkbenchApi } from "./approved_workbench_api.js";
import { createProjectMetadata } from "./project_metadata.js";
import { createProjectControls } from "./project_controls.js";
import { createProjectPersistence } from "./project_persistence.js";
import { createRuntimePersistence } from "./runtime_persistence.js";
import { createExecutionController, createLogicalPresentationPanel } from "./execution_controller.js";
import { createCanvasPresentation } from "./canvas_presentation.js";
import { createPortableActions } from "./portable_actions.js";
import { createWorkbenchProjectRegistry } from "./project_registry.js";
import { createWorkbenchRunArchive } from "./run_archive.js";
import { createViewPresentation } from "./view_presentation.js";
import { createSourceReadinessModel } from "./source_readiness_model.js";
import { createProjectNavigation } from "./project_navigation.js";
import { createWorkbenchProjectCatalog } from "./project_catalog.js";
import { createRuntimeBridgeV1 } from "../runtime/runtime_bridge.js";
import { withViewSwitch } from './bogae/view_switch.mjs';
import { mountCourseOutputView } from './course_output_view.mjs';
import { mountTestimonyView } from './bogae/testimony_view/view.mjs';
import { mountMotionView } from './bogae/motion_view/view.mjs';
import { mountEventCompare } from './bogae/event_compare/view.mjs';
import { createWorkCopies } from './work_copies.mjs';
import { createCopyResults } from './work_copy_results.mjs';
import { customLearningStart, firstCourseProjectId, mountLearningFlow } from './learning_web_flow.mjs';
import { mountInquiryComparison } from './inquiry_comparison.mjs';
import { mountContinueEdit } from './continue_edit.mjs';
import { mountMyWorks } from './my_works.mjs';
import { mountSaveMenu } from './save_menu.mjs';
import { createPastResult } from './past_result.mjs';
import { mountOpenAnyFile, tellNotOpened } from './open_any_file.mjs';
import { importShelfFile } from './web_shelf_store.mjs';
import { mountWorkShare, readWorkShareLink } from './work_share_link.mjs';
import { rememberShelfRow, shelfState, shelfTime } from './shelf_memory.mjs';
import {mountTemporaryEditorRun,readsPhysicalKeys} from './co_creation/temporary_run.mjs';
import {mountPngProductHost} from './bogae/xy/png_product_host.mjs';
import { mountValuesPanel } from './bogae/data_view/values_panel.mjs';
let pngProductHost=null;
const pngProductListeners=new Set();
let pictureValues=null;
const syncPngSelector=()=>{const choice=document.querySelector('[data-testid="bogae-entry"]')?.closest('details');if(choice)choice.hidden=!pngProductHost?.state().hasInput;};
const notifyPngProduct=()=>{syncPngSelector();for(const listener of pngProductListeners)listener();};

import {nativeSourceAvailable,nativeSourceRequest,sourceStorageErrorMessage} from '../runtime/native_source_transport.js';
import { installLogicalInputPanel, committedLogicalSpace2d } from "./logical_input_panel.js";
import { installAuthoredProjectPanel } from "./authored_project_panel.js";
import { createEditRecoveryGuard } from './persistence/edit_recovery_guard.js';
import { readDdnSourceFile, sourceForDownload, versionHint } from './source_file.js';
import {installDdnWorkOpen, prepareDdnWork} from './source_project_open.mjs';
import { loadRuntimeProject, commitRuntimeProject, newRuntimeRevisionHex, runtimeStorageRecord } from './persistence/runtime_project_store.js';
import { renderAuthoredBogae, createAuthoredCompositionHost } from "./authored_bogae_renderer.js";
import { applyExplorationPreset } from "./exploration_presets.js";
// Owner 2026-10-05: first steps ship; authored Bogae composition is deferred.
import { FIRST_STEPS_PROJECTS as FIRST_STEPS_ALPHA1_PROJECTS } from "./first_steps_catalog.js";
const FIRST_STEPS_PROJECTS=[...FIRST_STEPS_ALPHA1_PROJECTS];
const DEFERRED_LESSONS = [];
import { runHostStep } from "../runtime/host_step_watchdog.js";
const workbenchHostExecutionState = {
  hostStopNotice: "", // Presentation only; excluded from run/state/receipt/replay.
  hostStepInFlight: false,
  pendingBogaeDisplay: null, // Local committed presentation, never world state.
  rejectedBogaeDisplay: null,
};
const workbenchAuthoredPanelAccess = {
  get current() { return authoredProjectPanel; }
};
const authoredCompositionHost = createAuthoredCompositionHost(() => { renderAll(); drawPreview(); }, {onPointPick: request => handleSelectedTablePointPick(request)});
const workbenchLogicalPresentationState = {
  logicalPanel: null,
  logicalPresentation: null,
};
function currentLogicalPresentation() {
  return workbenchLogicalPresentationState.logicalPanel?.logicalExecution.ownsCurrentSource()
    && workbenchLogicalPresentationState.logicalPresentation?.projectId === state.projectId ? workbenchLogicalPresentationState.logicalPresentation : null;
}
let shownMadi=[null,null];
function renderCurrentMadi(value, fallback = null) {
  shownMadi=[value,fallback];
  const countText=String(value?.madi_count??'');
  const count=/^\d{1,20}$/u.test(countText)?BigInt(countText):null;
  const index=value?.frame?.input?.madi??value?.frames?.at(-1)?.input?.madi
    ??(count!==null&&count>0n?String(count-1n):fallback);
  els.currentMadi.textContent=uiMessage('work.madi.now',{madi:index??'-'});
  els.currentMadi.title=count!==null
    ?uiMessage('work.madi.nowCount',{count:countText})
    :uiMessage('work.madi.nowHelp');
}

async function stepWithHostStop(vm, options) {
  workbenchHostExecutionState.hostStepInFlight = true;
  if (state.livePump.inFlight && state.livePump.lastOrigin === "auto") {
    // The committed frame has not changed. Keep the in-flight status current.
    renderRunMetadata(currentProject());
    renderExecutionControls();
  } else {
    renderAll();
  }
  const context = readSourceAdmissionContext();
  let lastLocation = null;
  const run = activeRun();
  const liveDisplay = state.livePump.lastOrigin === 'auto' && state.livePump.inFlight
    && run?.frames.length > 0 && !run.server_run_id && !run.read_only_branch
    && run.source_kind !== 'virtual_project_source' && options.n === 1
    && options.input == null && !vm.hasNativeSource?.();
  try { return await runHostStep(() => liveDisplay ? vm.step({...options, displayOnly:true}) : vm.step({...options, observeStopSource:location=>{
    if (readSourceAdmissionContext() === context && activeSourceText() === options.sourceText) lastLocation=location;
  }}), (notice) => {
    workbenchHostExecutionState.hostStopNotice = lastLocation && readSourceAdmissionContext() === context
      && activeSourceText() === options.sourceText
      ? notice + " 마지막으로 확인한 원문: " + lastLocation.source_path + " " + lastLocation.line + "줄."
      : notice;
    // Use the exact user-stop path; do not synthesize a runtime failure.
    void stopRun();
  }, {nativeSourceBound: vm.hasNativeSource?.() === true}); } finally { workbenchHostExecutionState.hostStepInFlight = false; }
}
import { createHostBridgeV1 } from "../host/host_bridge.js";
import { extractCanonicalViewAuthorityInputsFromState, extractObservationOutputRowsFromState } from "../seamgrim_runtime_state.js";
import { renderSpace2dCanvas2d } from "../wasm_page_common.js";
import { selectCommittedOutputView } from "./committed_output_view.js";
import { createSpatialViewState, updateSpatialView, fitSpatialHistory, resetSpatialRange } from "./spatial_view_state.js";
const spatialView = createSpatialViewState();
let stageNavigation=null;
const workbenchSpatialPresentationState = {
  showSpatialTrail: true,
};
import {
  analyzeSourceReadiness,
  MODULE_DIRECTIVE_ANALYSIS_SNAPSHOT_SCHEMA,
  applySourceReadinessFix,
  projectAuthoritativeSourceAnalysis,
  projectSourceAnalysisUnavailable,
  sharedRunSummaryBindingValid,
  SOURCE_ANALYSIS_PROFILE_IDENTITY,
  SOURCE_READINESS_DIAGNOSTIC_CODE,
  SOURCE_READINESS_FIX_ID,
} from "./source_readiness.js";
import {
  describePersistenceStatus,
  localProjectStorageKey as projectStorageKey,
  loadLocalFallbackSnapshot,
  saveLocalFallbackSnapshot,
  stableCanonicalJson,
} from "./persistence/local_fallback.js";
import {
  appendServerRevision,
  buildWorkbenchProjectArtifact,
  workbenchSourceProfile,
  selectUnversionedDocumentProfile,
  cloneServerProject,
  createServerProject,
  listServerRevisions,
  openServerProject,
  restoreServerRevision,
} from "./persistence/project_adapter.js";
import {
  buildWorkbenchCapabilityLink,
  captureWorkbenchCapabilitySession,
  clearWorkbenchCapabilitySession,
  readWorkbenchCapabilitySession,
  writeWorkbenchCapabilitySession,
} from "./persistence/capability_session.js";
import {
  appendRunCheckpoint,
  buildCheckpointPayload,
  buildRunArchiveDraft,
  createRunArchive,
  finalizeRunArchive,
  getRunArchive,
  listRunArchives,
  summarizeRunArchiveBoundary,
} from "./persistence/run_archive_adapter.js";
import {
  buildPortableProjectArtifact,
  parsePortableProjectArtifactBytes,
  portableProjectDiagnostic,
} from "./persistence/portable_project_artifact.js";
import { exportLocalGotganArtifact, importLocalGotganArtifact, loadLocalGotganStore, publishToLocalGotgan, searchLocalGotgan } from "./persistence/local_gotgan_store.js";
import {
  EXECUTION_EVENTS,
  EXECUTION_STATES,
  claimRunFinalization,
  createExecutionLifecycle,
  executionControlPolicy,
  executionStatusLabel,
  legacyRuntimeStatus,
  alpha2HostPacing,
  hostMadiDelay,
  transitionExecutionLifecycle,
} from "./execution_lifecycle.js";
import {
  buildCanonicalViewPayloadSet,
  buildCommittedSemanticViewPayload,
  stableSemanticJson,
} from "./semantic_view_payload.js";
import {
  renderCommittedSemanticView,
  buildCommittedSpace2dOverlay,
  formatNumber,
} from "./semantic_view_renderer.js";
import {
  closeAllSideViews,
  closeViewInstance,
  createViewWorkspace,
  focusPrimaryView,
  hydrateViewWorkspaceWithMigration,
  legacySelectedView,
  openMagnifierView,
  openSideView,
  overlayViewInstances,
  primaryViewInstance,
  reconcileViewWorkspace,
  selectViewTarget,
  serializeViewWorkspace,
  sideViewInstances,
  toggleOverlayView,
  viewRoleCapabilities,
} from "./view_instance_model.js";
import {
  actionById,
  buildProjectControlModel,
  buildSetupRecipe,
  emptyProjectControlModel,
  normalizeActionMap,
} from "./project_control_model.js";

const runtimeBridge = createRuntimeBridgeV1();
let setupPresentationRecord = null;
let temporaryEditorRun = null;
let temporaryEditorRunning = false;
let mathWorkbenchProductHost = null;
const proofSourceInspection = installProofSourceInspection({
  runtimeBridge,
  readSource: () => ({projectId: currentProject().id, path: activeFile().path, sourceText: state.fileTexts.get(activeFile().path) ?? "", profile: workbenchSourceProfile(currentProject())}),
});
const hostBridge = createHostBridgeV1();

const { PROJECTS, FALLBACK_PENDULUM_DDN, FALLBACK_PROJECTILE_DDN } = createWorkbenchProjectCatalog({ SOURCE_ANALYSIS_PROFILE_IDENTITY, FIRST_STEPS_PROJECTS });

const MY_WORK_INDEX_KEY = "seamgrim.workbench.my_work_index.v1";
const PORTABLE_PROJECT_CATALOG_KEY = "seamgrim.workbench.portable_project_catalog.v1";
const ONE_FILE_DDN_PROJECT_ID = "local_one_file_ddn_v1";
const ONE_FILE_DDN_DRAFT_KEY = "seamgrim.workbench.one_file_ddn.draft.v1";
const NATIVE_PROJECT_CATALOG_KEY = "seamgrim.workbench.native_project_catalog.v1";

const workbenchProjectRegistryState = {
  customOneFileProject: null,
  receivedPortableProjects: [],
  nativeProjects: [],
};

function writeNativeProjectCatalog() {
  try {
    globalThis.localStorage?.setItem?.(NATIVE_PROJECT_CATALOG_KEY, JSON.stringify(workbenchProjectRegistryState.nativeProjects.slice(0, 30)));
  } catch (_) {
    // Local recovery is best-effort; portable export remains available.
  }
}

function loadNativeProjectCatalog() {
  try {
    const raw = globalThis.localStorage?.getItem?.(NATIVE_PROJECT_CATALOG_KEY) ?? "";
    const rows = raw ? JSON.parse(raw) : [];
    workbenchProjectRegistryState.nativeProjects = Array.isArray(rows) ? rows.filter((row) => row?.id && Array.isArray(row?.files)) : [];
  } catch (_) {
    workbenchProjectRegistryState.nativeProjects = [];
  }
}

function syncNativeProjectFromState(project = currentProject()) {
  const index = workbenchProjectRegistryState.nativeProjects.findIndex((row) => row.id === project?.id);
  if (index < 0) return;
  const files = project.files.map((file) => ({
    ...file,
    fallback: String(state.fileTexts.get(file.path) ?? file.fallback ?? ""),
  }));
  const payload = project.portableSnapshot?.local_package_payload;
  const portableSnapshot = { ...project.portableSnapshot };
  if (localProjectTreePayloadFromSnapshot(project.portableSnapshot ?? {})) {
    portableSnapshot.local_package_payload = {
      ...payload,
      files: files.map((file) => ({ path: file.path, role: file.role, utf8_text: file.fallback })),
    };
  }
  workbenchProjectRegistryState.nativeProjects[index] = {
    ...project,
    files,
    portableSnapshot,
  };
  writeNativeProjectCatalog();
}

// The lesson file is the only copy of its text; the loaded file is the original to compare with.
const firstCourseIds = new Set(["r1_course_1_물리", "r1_course_1_경제", "r1_course_1_수학", "r1_course_1_게임"]);
const isOriginalText = path => state.fileTexts.has(path) && state.fileTexts.get(path) === state.loadedFileTexts.get(path);

function isBundledFirstCourse(project) {
  return firstCourseIds.has(project.id) && !project.authoredArtifact
    && !project.logicalInput && project.files.length === 1;
}

function initialProjectIdFromLocation() {
  try {
    const params = new URLSearchParams(globalThis.location?.search ?? "");
    for (const key of ["project", "project_id", "lesson", "lesson_id", "source_lesson_id"]) {
      const value = String(params.get(key) ?? "").trim();
      if (value && PROJECTS.some((project) => project.id === value)) return value;
      if (key === "lesson" && FIRST_STEPS_PROJECTS.some(lesson => lesson.id === value && !lesson.documentOnly)) return value;
    }
  } catch (_) {
    // Static file and restricted contexts can keep the default public project.
  }
  // The first-screen button can reuse the source already prepared for this entry.
  const firstCourse = 'r1_course_1_물리';
  if ((!globalThis.location?.search || firstCourseProjectId === firstCourse)
    && FIRST_STEPS_PROJECTS.some(lesson => lesson.id === firstCourse)) {
    return firstCourse;
  }
  return PROJECTS[0].id;
}

const state = {
  globalEntry: "ddn-search",
  projectId: initialProjectIdFromLocation(),
  activeFilePath: "lesson.ddn",
  mode: "ddn-main",
  fileTexts: new Map(),
  loadedFileTexts: new Map(),
  fileFilter: "",
  projectFilter: "",
  myWorkRows: [],
  showHiddenMyWork: false,
  recipeVersion: 1,
  pendingRecipe: null,
  nextInput: null,
  actionSeq: 0,
  projectControlsGeneration: 0,
  projectControlsRefreshTimer: null,
  projectControls: emptyProjectControlModel(initialProjectIdFromLocation()),
  diagnostics: [],
  runSeq: 0,
  activeRunId: "",
  runs: [],
  runArchives: [],
  selectedRunArchive: null,
  cursorIndex: -1,
  runtimeStatus: "idle",
  runtimeBusy: false,
  projectLoadError: "",
  executionLifecycle: createExecutionLifecycle(),
  livePump: {
    pacing: null,
    previousStartMs: null,
    scheduledDelayMs: null,
    generation: 0,
    scheduled: false,
    timerId: null,
    inFlight: false,
    inFlightPromise: null,
    stepStartCount: 0,
    stepCommitCount: 0,
    maxInFlight: 0,
    currentInFlight: 0,
    lastOrigin: "",
    lastCancelReason: "",
  },
  semanticViewPayload: null,
  semanticRenderModel: null,
  wasm: null,
  wasmVmEntryCount: 0,
  sourceReadiness: null,
  sourceAnalysisGeneration: 0,
  sourceAnalysisSourceText: "",
  sourceAnalysisInFlight: false,
  completionDocumentVersion: 1,
  completionGeneration: 0,
  completionItems: [],
  completionSelectedIndex: 0,
  sourceReadinessRunBlocked: false,
  sourceReadinessLastApplyOutcome: {
    schema: "seamgrim.workbench.source_readiness_apply_outcome.v1",
    status: "none",
    code: "",
    fix_it_id: "",
  },
  sourceReadinessLastRunOutcome: {
    schema: "seamgrim.workbench.source_readiness_run_outcome.v1",
    status: "none",
    code: "",
    source_hash: "",
  },
  projectExecution: {
    importedRecord: null,
    current: null,
    previousSuccess: null,
    failure: null,
    lockManuallyEdited: false,
    lockTrust: {
      schema: "seamgrim.workbench.project_lock_trust.v1",
      verified_source_hash: "",
      verified_lock_sha256: "",
      local_non_lock_edit_after_verified: false,
    },
  },
  viewWorkspace: createViewWorkspace(PROJECTS[0]),
  persistenceStatus: null,
  persistenceOperation: {
    generation: 0,
    completedGeneration: 0,
    phase: "idle",
    outcome: "",
  },
  lastPortableExport: null,
  pendingPortableImport: null,
  projectEditUndo: [],
  projectEditGeneration: 0,
  pendingProjectEdit: null,
  projectGraph: null,
  portableMetadataDraft: null,
  capabilitySession: null,
  serverProject: {
    projectId: "",
    headRevisionId: "",
    contentSha256: "",
    packageHash: "",
    editCapability: "",
    viewCapability: "",
    role: "",
    revisions: [],
    conflict: null,
  },
};

function emptyServerProjectState() {
  return {
    projectId: "",
    headRevisionId: "",
    contentSha256: "",
    packageHash: "",
    editCapability: "",
    viewCapability: "",
    role: "",
    revisions: [],
    conflict: null,
  };
}

function readPortableProjectCatalog() {
  try {
    const parsed = JSON.parse(globalThis.localStorage?.getItem?.(PORTABLE_PROJECT_CATALOG_KEY) ?? "[]");
    return Array.isArray(parsed) ? parsed : [];
  } catch (_) {
    return [];
  }
}

const els = {
  root: document.querySelector("[data-testid='approved-workbench-root']"),
  projectRailToggle: document.querySelector("[data-testid='project-rail-toggle']"),
  projectCount: document.querySelector("#project-count"),
  projectList: document.querySelector("#project-list"),
  projectSearch: document.querySelector("#project-search"),
  myWorkPanel: document.querySelector("[data-testid='my-work-panel']"),
  myWorkList: document.querySelector("[data-testid='my-work-list']"),
  myWorkCount: document.querySelector("[data-testid='my-work-count']"),
  title: document.querySelector("#project-title"),
  kind: document.querySelector("#project-kind"),
  summary: document.querySelector("#project-summary"),
  sourceTitle: document.querySelector("#source-panel-title"),
  sourceEditor: document.querySelector("#source-editor"),
  completionPopup: document.querySelector("#completion-popup"),
  fileTabs: document.querySelector("[data-testid='file-tabs']"),
  fileDrawer: document.querySelector("[data-testid='file-drawer']"),
  fileList: document.querySelector("#file-list"),
  fileSearch: document.querySelector("#file-search"),
  fileCount: document.querySelector("#file-count"),
  layout: document.querySelector("[data-testid='workbench-layout']"),
  canvas: document.querySelector("#canvas-bogae"),
  ratioLabel: document.querySelector("#mode-ratio-label"),
  viewGradeLabel: document.querySelector("#view-grade-label"),
  projectServerMeta: document.querySelector("[data-testid='project-server-meta']"),
  projectEditLink: document.querySelector("[data-testid='project-edit-link']"),
  projectViewLink: document.querySelector("[data-testid='project-view-link']"),
  projectRevisionList: document.querySelector("[data-testid='project-revision-list']"),
  projectClone: document.querySelector("[data-testid='project-clone']"),
  portableExport: document.querySelector("[data-testid='portable-project-export']"),
  portableExportStatus: document.querySelector("[data-testid='portable-project-export-status']"),
  portableImport: document.querySelector("[data-testid='portable-project-import']"),
  portableDialog: document.querySelector("[data-testid='portable-project-dialog']"),
  portableImportInput: document.querySelector("[data-testid='portable-project-import-input']"),
  portableImportPreview: document.querySelector("[data-testid='portable-project-import-preview']"),
  portableImportTitle: document.querySelector("[data-testid='portable-project-import-title']"),
  portableImportIntegrity: document.querySelector("[data-testid='portable-project-import-integrity']"),
  portableImportTrust: document.querySelector("[data-testid='portable-project-import-trust']"),
  portableImportDetails: document.querySelector("[data-testid='portable-project-import-details']"),
  portableOpen: document.querySelector("[data-testid='portable-project-open']"),
  portableCancel: document.querySelector("[data-testid='portable-project-cancel']"),
  portableMetadataStatus: document.querySelector("[data-testid='portable-metadata-status']"),
  portableMetaTitle: document.querySelector("[data-testid='portable-meta-title']"),
  portableMetaSummary: document.querySelector("[data-testid='portable-meta-summary']"),
  portableMetaContentKind: document.querySelector("[data-testid='portable-meta-content-kind']"),
  portableMetaTags: document.querySelector("[data-testid='portable-meta-tags']"),
  portableMetaSubject: document.querySelector("[data-testid='portable-meta-subject']"),
  portableMetaLevel: document.querySelector("[data-testid='portable-meta-level']"),
  portableMetaRequiredViews: document.querySelector("[data-testid='portable-meta-required-views']"),
  portableMetaRequiredGaji: document.querySelector("[data-testid='portable-meta-required-gaji']"),
  portableLineageOrigin: document.querySelector("[data-testid='portable-lineage-origin']"),
  portableLineageFile: document.querySelector("[data-testid='portable-lineage-file']"),
  portableLineageVersion: document.querySelector("[data-testid='portable-lineage-version']"),
  projectConflictPanel: document.querySelector("[data-testid='project-conflict-panel']"),
  projectConflictMessage: document.querySelector("[data-testid='project-conflict-message']"),
  projectConflictServer: document.querySelector("[data-testid='project-conflict-server']"),
  projectConflictLocal: document.querySelector("[data-testid='project-conflict-local']"),
  projectConflictLocalPackage: document.querySelector("[data-testid='project-conflict-local-package']"),
  projectStorageDrawer: document.querySelector("[data-testid='project-storage-drawer']"),
  projectHistoryDrawer: document.querySelector("[data-testid='project-history-drawer']"),
  projectVerificationDrawer: document.querySelector("[data-testid='project-verification-drawer']"),
  projectVerificationOpen: document.querySelector("[data-testid='project-verification-open']"),
  runStatus: document.querySelector("[data-testid='run-status']"),
  runHash: document.querySelector("[data-testid='run-hash']"),
  currentMadi: document.querySelector("[data-testid='current-madi']"),
  runLineage: document.querySelector("[data-testid='run-lineage']"),
  runArchiveStatus: document.querySelector("[data-testid='run-archive-status']"),
  runArchiveList: document.querySelector("[data-testid='run-archive-list']"),
  runArchiveDetail: document.querySelector("[data-testid='run-archive-detail']"),
  runArchiveDetailTitle: document.querySelector("[data-testid='run-archive-detail-title']"),
  runArchiveCheckpointList: document.querySelector("[data-testid='run-archive-checkpoint-list']"),
  saveStatus: document.querySelector("[data-testid='project-save-status']"),
  bogaeStage: document.querySelector("[data-testid='bogae-stage']"),
  sideViewTitle: document.querySelector("[data-testid='side-view-title']"),
  sideViewBody: document.querySelector("[data-testid='side-view-body']"),
  sideViewList: document.querySelector("[data-testid='side-view-list']"),
  viewPrimary: document.querySelector("[data-testid='view-role-primary']"),
  viewSide: document.querySelector("[data-testid='view-role-side']"),
  viewOverlay: document.querySelector("[data-testid='view-role-overlay']"),
  viewMagnifier: document.querySelector("[data-testid='view-role-magnifier']"),
  bogaeSourceAccess: document.querySelector("[data-testid='bogae-source-access']"),
  layoutPolicy: document.querySelector("[data-testid='layout-policy']"),
  viewRoleSummary: document.querySelector("[data-testid='view-role-summary']"),
  controlGrid: document.querySelector("[data-testid='control-grid']"),
  setupControls: document.querySelector("[data-testid='setup-controls']"),
  setupControlList: document.querySelector("[data-testid='setup-control-list']"),
  setupStatus: document.querySelector("[data-testid='setup-status']"),
  actionControls: document.querySelector("[data-testid='action-controls']"),
  actionButtonList: document.querySelector("[data-testid='action-button-list']"),
  actionStatus: document.querySelector("[data-testid='action-status']"),
  viewStatus: document.querySelector("[data-testid='view-status']"),
  diagnostics: document.querySelector("[data-testid='diagnostic-list']"),
  semanticObservations: document.querySelector("[data-testid='semantic-observations']"),
  projectCreateDialog: document.querySelector("[data-testid='project-create-dialog']"),
  projectCreateForm: document.querySelector("[data-testid='project-create-form']"),
  projectCreateName: document.querySelector("[data-testid='project-create-name']"),
  projectEditDialog: document.querySelector("[data-testid='project-edit-dialog']"),
  projectEditSummary: document.querySelector("[data-testid='project-edit-summary']"),
  projectEditPreview: document.querySelector("[data-testid='project-edit-preview']"),
  projectGraphSummary: document.querySelector("[data-testid='project-graph-summary']"),
  projectGraphList: document.querySelector("[data-testid='project-graph-list']"),
  projectGraphDiagnostics: document.querySelector("[data-testid='project-graph-diagnostics']"),
  gajiBundleDialog: document.querySelector("[data-testid='gaji-bundle-dialog']"),
  gajiBundleForm: document.querySelector("[data-testid='gaji-bundle-form']"),
  gajiBundleId: document.querySelector("[data-testid='gaji-bundle-id']"),
  gajiBundleVersion: document.querySelector("[data-testid='gaji-bundle-version']"),
  gajiBundleDescription: document.querySelector("[data-testid='gaji-bundle-description']"),
  gajiBundleTags: document.querySelector("[data-testid='gaji-bundle-tags']"),
  gajiBundleSelected: document.querySelector("[data-testid='gaji-bundle-selected']"),
  gajiBundlePreview: document.querySelector("[data-testid='gaji-bundle-preview']"),
  gajiBundleStatus: document.querySelector("[data-testid='gaji-bundle-status']"),
  gajiBundlePublish: document.querySelector("[data-testid='gaji-bundle-publish']"),
  gajiShelfDialog: document.querySelector("[data-testid='gaji-shelf-dialog']"),
  gajiShelfSearch: document.querySelector("[data-testid='gaji-shelf-search']"),
  gajiShelfResults: document.querySelector("[data-testid='gaji-shelf-results']"),
  gajiInstallAlias: document.querySelector("[data-testid='gaji-install-alias']"),
  gajiInstallPreview: document.querySelector("[data-testid='gaji-install-preview']"),
  gajiInstallStatus: document.querySelector("[data-testid='gaji-install-status']"),
  gajiInstallApply: document.querySelector("[data-testid='gaji-install-apply']"),
  gajiInstallRemove: document.querySelector("[data-testid='gaji-install-remove']"),
  gajiRemixStart: document.querySelector("[data-testid='gaji-remix-start']"),
  gajiRemixEditor: document.querySelector("[data-testid='gaji-remix-editor']"),
  gajiRemixId: document.querySelector("[data-testid='gaji-remix-id']"),
  gajiRemixVersion: document.querySelector("[data-testid='gaji-remix-version']"),
  gajiRemixSource: document.querySelector("[data-testid='gaji-remix-source']"),
  gajiRemixPublish: document.querySelector("[data-testid='gaji-remix-publish']"),
};

const workbenchGajiPresentationState = {
  pendingGajiBundle: null,
  pendingGajiInstall: null,
};

function currentProject() {
  return allProjects().find((project) => project.id === state.projectId) ?? PROJECTS[0];
}

function activeFile(project = currentProject()) {
  return project.files.find((file) => file.path === state.activeFilePath) ?? project.files[0];
}

let lastEditRecoveryNotice=null,continueEdit=null;
function renderEditRecoveryNotice(notice){
  // 덮인 글을 예전 모습에 남겼다는 안내는, 저장이 거절돼도 사람이 닫을 때까지 둔다.
  if(!notice.visible&&otherTabKept===state.projectId){
    if(state.persistenceOperation?.phase==='saved')otherTabKept='';
    else notice={visible:true,canRestore:false,canOpen:false,messageKey:'work.recovery.otherTab',message:''};
  }
  lastEditRecoveryNotice=notice;
  const root=document.querySelector('[data-testid="edit-recovery-notice"]');
  delete root.dataset.tabResume;
  root.hidden=!notice.visible;
  const continuable=notice.canOpen&&continueEdit?.can(notice.work);
  root.querySelector('[data-testid="edit-recovery-open"]').textContent=uiMessage(continuable?'continue.open':'work.recovery.open');
  root.querySelector('[data-testid="edit-recovery-message"]').textContent=continuable?continueEdit.words(notice.work):[notice.messageKey?uiMessage(notice.messageKey):notice.message,notice.alsoKey?uiMessage(notice.alsoKey):''].filter(Boolean).join(' ');
  root.querySelector('[data-testid="edit-recovery-restore"]').hidden=!notice.canRestore;
  root.querySelector('[data-testid="edit-recovery-open"]').hidden=!notice.canOpen;
  root.querySelector('[data-testid="edit-recovery-first"]').hidden=!notice.canFirst;
  root.querySelector('[data-testid="edit-recovery-dismiss"]').textContent=uiMessage(notice.canFirst?'work.recovery.close':'work.recovery.later');
}
document.addEventListener('ddn-display-locale-change',()=>{if(lastEditRecoveryNotice)renderEditRecoveryNotice(lastEditRecoveryNotice);});
let authoredDraftDue=false,otherTabKept='',browserOnlyNotice=null;
const editRecoveryGuard=createEditRecoveryGuard({
  // Access storage lazily: a restricted browser must get a visible diagnostic
  // rather than aborting the Workbench module before it renders.
  storage:{getItem:key=>localStorage.getItem(key),setItem:(key,value)=>localStorage.setItem(key,value),
    removeItem:key=>localStorage.removeItem(key),keys:()=>Object.keys(localStorage)},
  keepOther:async (draft,reason)=>workCopies?await workCopies.keepDraft(draft,reason):false,
  capture:()=>state.fileTexts.size?{project_id:state.projectId,profile:workbenchSourceProfile(currentProject()),
    files:currentProject().files.map(file=>({path:file.path,text:state.fileTexts.get(file.path)??''}))}:null,
  captureBaseline:()=>state.loadedFileTexts.size?{project_id:state.projectId,profile:workbenchSourceProfile(currentProject()),
    files:currentProject().files.map(file=>({path:file.path,text:state.loadedFileTexts.get(file.path)??''}))}:null,
  applyDraft:async draft=>{
    if(state.runtimeBusy||state.livePump.inFlight||state.runtimeStatus==='running')
      throw new Error('E_EDIT_RECOVERY_PAUSE_REQUIRED: 실행을 멈춘 뒤 편집을 복구하세요.');
    for(const file of draft.files)state.fileTexts.set(file.path,file.text);
    state.completionDocumentVersion+=1;state.completionGeneration+=1;closeCompletionPopup();
    markCurrentProjectExecutionStale('edit_recovered');state.lastPortableExport=null;
    state.projectControlsGeneration+=1;state.projectControls=emptyProjectControlModel(state.projectId,'loading');
    if(!currentProject().waterLedger)scheduleProjectControlsRefresh();
    syncNativeProjectFromState();renderAll();
  },
  present:renderEditRecoveryNotice,
});
for(const link of document.querySelectorAll('.sg-home-link')){
  link.addEventListener('click',event=>{
    if(event.defaultPrevented||event.ctrlKey||event.metaKey||event.shiftKey||event.altKey)return;
    if(editRecoveryGuard.hasPendingEdit()
      && !window.confirm('저장하지 않은 편집이 있습니다. 또니랑 첫 화면으로 이동할까요?'))event.preventDefault();
  });
}
document.querySelector('[data-testid="edit-recovery-restore"]').addEventListener('click',()=>editRecoveryGuard.restore());
// 처음 글로 돌아가기 바로 앞에, 쓰던 글을 예전 모습에 먼저 남긴다. 남기지 못하고 그만두면 바꾸지 않는다.
document.querySelector('[data-testid="edit-recovery-first"]').addEventListener('click',async()=>{
  try{if(await workCopies.before('first'))await editRecoveryGuard.showFirst();}
  catch(error){tellNotOpened(String(error?.message??error).replace(/^E_[A-Z0-9_]+:\s*/u,''));}
});
document.querySelector('[data-testid="edit-recovery-dismiss"]').addEventListener('click',()=>{otherTabKept='';if(browserOnlyNotice?.id===state.projectId)try{browserOnlyNotice.seen();}catch{}browserOnlyNotice=null;editRecoveryGuard.dismiss();});
document.querySelector('[data-testid="edit-recovery-open"]').addEventListener('click',async()=>{
  const notice=lastEditRecoveryNotice;
  try{
    // 저장한 적 없는 작품은 다시 열 저장본이 없다. 쓰던 글을 바로 연다.
    if(notice?.canOpen&&continueEdit?.can(notice.work)){if(await workCopies.before('open'))await continueEdit.openWork(notice.work);}
    else await reopenProjectSnapshot();
  }catch{renderAll();}
});
// Capture runs before the normal input handler. A renderer/control exception
// cannot erase the just-typed text by preventing its model update.
function saveEditorDraft(){
  const exact=coCreationApplying?coCreationExactEdit:null;
  const text=exact&&exact.projectId===state.projectId&&exact.documentId===state.activeFilePath
    &&coCreationDisplayText(exact.source)===els.sourceEditor.value?exact.source
    :sourceFromTextarea(state.fileTexts.get(state.activeFilePath)??'',els.sourceEditor.value);
  editRecoveryGuard.saveEditor(state.activeFilePath,text);
  rememberTabEdit();
}
els.sourceEditor.addEventListener('input',()=>{
  if(!state.completionComposing)saveEditorDraft();
},{capture:true});
// 임시 글을 두는 자리는 작품마다 하나라, 두 탭이 같은 작품을 고치면 나중에 고친 글이 그 자리에 남는다. 덮인 글은 예전 모습에 남기고 알린다.
window.addEventListener('storage',event=>{
  if(lastEditRecoveryNotice?.messageKey==='continue.here'&&lastEditRecoveryNotice.work?.project_id===state.projectId&&
     event.key==='seamgrim.workbench.edit_draft.b2-provisional-1:'+encodeURIComponent(state.projectId)){
    const pending=editRecoveryGuard.pendingWorks([state.projectId]).find(x=>x.project_id===state.projectId);
    if(JSON.stringify(pending)!==JSON.stringify(lastEditRecoveryNotice.work)){
      renderEditRecoveryNotice({visible:true,canRestore:false,canOpen:false,messageKey:'work.recovery.otherTab',message:''});
      return;
    }
  }
  if(!editRecoveryGuard.otherTabWrote(event.key,event.newValue))return;
  try{sessionStorage.removeItem('sg-tab-edit');}catch{}
  editRecoveryGuard.keepOwn();
  otherTabKept=state.projectId;
  renderEditRecoveryNotice({visible:true,canRestore:false,canOpen:false,messageKey:'work.recovery.otherTab',message:''});
});
// Windows 저장소의 작품인데 전에 이 브라우저에만 저장된 다른 글이 있으면, 예전 모습에 남기고 알린다. 저장본과 브라우저의 글은 바꾸지 않는다.
async function keepBrowserOnlySave(){
  if(!workbenchAuthoredPanelAccess.current?.hasNativeSourceContext())return;
  const id=state.projectId,saved=loadLocalFallbackSnapshot(id),mark=`seamgrim.workbench.browser_only_kept.v1:${id}`;
  if(!saved||localStorage.getItem(mark)===`seen:${saved.canonical_hash}`)return;
  const files=currentProject().files.map(file=>({path:file.path,text:saved.files.find(row=>row.path===file.path)?.text}));
  if(files.length!==saved.files.length||files.some(file=>typeof file.text!=='string'))return;
  if([state.loadedFileTexts,state.fileTexts].some(texts=>files.every(file=>texts.get(file.path)===file.text)))return;
  for(let i=0;i<50&&!workCopies;i++)await new Promise(done=>setTimeout(done,100));
  if(state.projectId!==id)return;
  if(localStorage.getItem(mark)!==saved.canonical_hash){
    if(!await workCopies?.keepDraft({project_id:id,files},'browserOnly'))return;
    localStorage.setItem(mark,saved.canonical_hash);
  }
  if(state.projectId!==id)return;
  // 사람이 닫을 때까지 이 작품을 열 때마다 알린다.
  browserOnlyNotice={id,seen:()=>localStorage.setItem(mark,`seen:${saved.canonical_hash}`)};
  renderEditRecoveryNotice(lastEditRecoveryNotice?.visible?{...lastEditRecoveryNotice,alsoKey:'work.recovery.browserOnly'}
    :{visible:true,canRestore:false,canOpen:false,messageKey:'work.recovery.browserOnly',message:''});
}
window.addEventListener('error',event=>{
  // 칸 크기 알림이 한 박자 밀렸다는 브라우저의 말이다. 오류 객체가 없고 화면도 원문도 멀쩡하다.
  if(!event.error&&/^ResizeObserver loop/u.test(event.message??''))return;
  editRecoveryGuard.fault(event.error??event.message);
});
window.addEventListener('unhandledrejection',event=>editRecoveryGuard.fault(event.reason));

function activeRun() {
  return state.runs.find((run) => run.run_id === state.activeRunId) ?? null;
}

function activeFrame() {
  const run = activeRun();
  if (!run || state.cursorIndex < 0) return null;
  return run.frames[state.cursorIndex] ?? null;
}

function executionLifecycleContext() {
  const run = activeRun();
  return {
    hasFrame: Boolean(activeFrame()),
    frameCount: run?.frames.length ?? 0,
    cursorIndex: state.cursorIndex,
  };
}

function syncExecutionLifecycleCompatibility() {
  state.runtimeStatus = legacyRuntimeStatus(state.executionLifecycle);
}

function applyExecutionEvent(event, payload = {}) {
  const result = transitionExecutionLifecycle(state.executionLifecycle, event, payload);
  if (result.accepted) {
    state.executionLifecycle = result.lifecycle;
    syncExecutionLifecycleCompatibility();
    // 한 번에 끝나는 작품은 RUNTIME_DONE 없이 PREPARED에서 바로 끝난다.
    if (event === EXECUTION_EVENTS.RUNTIME_DONE || result.lifecycle.reason === 'oneshot_committed' && event === EXECUTION_EVENTS.PREPARED) queueMicrotask(noteLiveRunDone);
  }
  return result;
}

// 지난 마디에서 앞으로 간다. 끝 마디에 닿으면 읽기 전용이 풀린다.
function moveTowardLatest(toLatest) {
  const last = (activeRun()?.frames.length ?? 0) - 1;
  if (state.runtimeBusy || last < 0 || state.executionLifecycle.status !== EXECUTION_STATES.HISTORY_READONLY) return false;
  state.cursorIndex = toLatest ? last : Math.min(last, state.cursorIndex + 1);
  if (state.cursorIndex === last) {
    applyExecutionEvent(EXECUTION_EVENTS.HISTORY_CLOSED, { atLatestCursor: true });
    state.diagnostics = state.diagnostics.filter(row => row.code !== 'W_RUN_HISTORY_READ_ONLY');
  }
  renderAll();
  return true;
}
async function stepForward() {
  return state.executionLifecycle.status === EXECUTION_STATES.HISTORY_READONLY ? moveTowardLatest(false) : executeStepForward();
}

function executionGenerationIsCurrent(generation, projectId) {
  return Number(state.executionLifecycle.generation) === Number(generation)
    && state.projectId === projectId;
}

function assertExecutionGeneration(generation, projectId) {
  if (executionGenerationIsCurrent(generation, projectId)) return;
  const err = new Error("E_EXECUTION_GENERATION_SUPERSEDED: 오래된 실행 준비 결과를 폐기했습니다");
  err.code = "E_EXECUTION_GENERATION_SUPERSEDED";
  throw err;
}

function cancelLivePump(reason = "cancelled", { invalidateInFlight = true } = {}) {
  if (state.livePump.timerId !== null) {
    clearTimeout(state.livePump.timerId);
  }
  state.livePump.timerId = null;
  state.livePump.scheduled = false;
  state.livePump.previousStartMs = null;
  state.livePump.scheduledDelayMs = null;
  state.livePump.lastCancelReason = reason;
  if (invalidateInFlight) state.livePump.generation += 1;
}

function resetLivePumpMetricsForRun() {
  state.livePump.pacing = null;
  state.livePump.previousStartMs = null;
  state.livePump.stepStartCount = 0;
  state.livePump.stepCommitCount = 0;
  state.livePump.maxInFlight = 0;
  state.livePump.currentInFlight = 0;
  state.livePump.lastOrigin = "";
}

function livePumpToken() {
  return {
    executionGeneration: Number(state.executionLifecycle.generation),
    pumpGeneration: Number(state.livePump.generation),
    projectId: state.projectId,
    runId: state.activeRunId,
  };
}

function livePumpTokenIsCurrent(token, { allowPausing = false, allowPaused = false } = {}) {
  if (!token || Number(token.pumpGeneration) !== Number(state.livePump.generation)) return false;
  if (!executionGenerationIsCurrent(token.executionGeneration, token.projectId)) return false;
  if (state.activeRunId !== token.runId) return false;
  const status = state.executionLifecycle.status;
  return status === EXECUTION_STATES.RUNNING
    || (allowPausing && status === EXECUTION_STATES.PAUSING)
    || (allowPaused && status === EXECUTION_STATES.PAUSED);
}

async function beginCommittedLiveStep(origin = "auto") {
  if (state.livePump.inFlight) return false;
  const token = livePumpToken();
  const allowPaused = origin === "manual";
  if (!livePumpTokenIsCurrent(token, { allowPaused })) return false;
  state.livePump.inFlight = true;
  state.livePump.currentInFlight += 1;
  state.livePump.maxInFlight = Math.max(state.livePump.maxInFlight, state.livePump.currentInFlight);
  state.livePump.stepStartCount += 1;
  state.livePump.lastOrigin = origin;
  if (origin === "auto") {
    state.livePump.previousStartMs = performance.now();
    renderExecutionControls();
  } else {
    renderAll();
  }
  const operation = commitNextLiveStep({ origin, token });
  state.livePump.inFlightPromise = operation;
  try {
    return await operation;
  } finally {
    state.livePump.currentInFlight = Math.max(0, state.livePump.currentInFlight - 1);
    state.livePump.inFlight = false;
    if (state.livePump.inFlightPromise === operation) state.livePump.inFlightPromise = null;
    if (state.executionLifecycle.status === EXECUTION_STATES.PAUSING) {
      applyExecutionEvent(EXECUTION_EVENTS.PAUSE_COMMITTED);
    }
    renderAll();
  }
}

async function runLivePumpTurn(expectedPumpGeneration) {
  if (Number(expectedPumpGeneration) !== Number(state.livePump.generation)) return false;
  if (state.executionLifecycle.status !== EXECUTION_STATES.RUNNING) return false;
  const committed = await beginCommittedLiveStep("auto");
  if (committed && state.executionLifecycle.status === EXECUTION_STATES.RUNNING) {
    scheduleLivePump();
  }
  return committed;
}

function scheduleLivePump() {
  const lifecycle = state.executionLifecycle;
  if (lifecycle.status !== EXECUTION_STATES.RUNNING || lifecycle.mode !== "live") return false;
  if (state.livePump.scheduled || state.livePump.inFlight) return false;
  const expectedPumpGeneration = Number(state.livePump.generation);
  const delayMs = hostMadiDelay(state.livePump.pacing, state.livePump.previousStartMs, performance.now());
  state.livePump.scheduledDelayMs = delayMs;
  state.livePump.scheduled = true;
  state.livePump.timerId = setTimeout(() => {
    state.livePump.timerId = null;
    state.livePump.scheduled = false;
    runLivePumpTurn(expectedPumpGeneration).catch((err) => {
      pushDiagnostic("E_LIVE_PUMP_TURN_FAILED", String(err?.message ?? err), "error");
      renderAll();
    });
  }, delayMs);
  return true;
}

function includesFilter(project, filter) {
  const needle = String(filter ?? "").trim().toLowerCase();
  if (!needle) return true;
  const metadata = project.portableMetadata ?? {};
  const haystack = [
    project.id,
    project.title,
    project.kind,
    project.summary,
    metadata.summary,
    metadata.subject,
    metadata.level,
    metadata.origin_hash_prefix,
    ...(project.tags ?? []),
    ...(metadata.tags ?? []),
    ...(metadata.content_kinds ?? []),
    ...(metadata.required_views ?? []),
    ...(metadata.required_gaji ?? []),
  ]
    .join(" ")
    .toLowerCase();
  return haystack.includes(needle);
}

function projectsForGlobalEntry() {
  if (state.globalEntry === "first-steps") return FIRST_STEPS_PROJECTS;
  if (state.globalEntry === "official-collection") return PROJECTS;
  return allProjects();
}

const { inferContentKinds, inferSubject, defaultPortableMetadata, trimPortableText, portableListFromText, normalizePortableMetadataDraft, metadataDraftFromProject, currentPortableMetadata: readPortableMetadata, currentPortableLineage, loadText, loadProjectFiles } = createProjectMetadata({ currentProject, ONE_FILE_DDN_PROJECT_ID, state, workbenchSourceProfile });

const { displayedProjectTitle, renderGlobalNav, setProjectRailOpen, readMyWorkIndex, writeMyWorkIndex, rememberMyWorkProject, refreshMyWorkIndex, renderMyWork, appendMyWorkRow, renderProjects, renderFileTabs } = createProjectNavigation({ state, els, MY_WORK_INDEX_KEY, localProjectEntryPath, currentProject, openServerProject, readPortableProjectCatalog, projectLink, escapeHtml, projectsForGlobalEntry, includesFilter, DEFERRED_LESSONS, selectProject, selectFile });

const { defaultOneFileDdnSource, readOneFileDraft, writeOneFileDraft, writePortableProjectCatalog, normalizePortableTextArray, localProjectTreePayloadFromSnapshot, projectRunLineageFromPayload, localProjectRunEvidenceFromProject, importedProjectRunEvidenceFromProject, gajiIdsFromLocalProjectPayload, filesFromLocalProjectPayload, portableProjectFromArtifact, loadPortableProjectCatalog, rememberPortableProject, buildOneFileProject, ddnQuotedText, nativeProjectFiles, buildNativeProject, createNativeProject, allProjects } = createWorkbenchProjectRegistry({ nativeSourceAvailable, currentProject, FIRST_STEPS_PROJECTS, localProjectEntryPath, ONE_FILE_DDN_DRAFT_KEY, ONE_FILE_DDN_PROJECT_ID, PORTABLE_PROJECT_CATALOG_KEY, PROJECTS, pushDiagnostic, rememberMyWorkProject, renderAll, selectProject, selectUnversionedDocumentProfile, SOURCE_ANALYSIS_PROFILE_IDENTITY, stableCanonicalJson, stableHash, state, workbenchProjectRegistryState, writeNativeProjectCatalog, readPortableProjectCatalog });

function currentPortableMetadata(project = currentProject()) {
  const metadata = readPortableMetadata(project);
  if (project.id !== state.projectId || state.serverProject.projectId
      || !FIRST_STEPS_PROJECTS.some(lesson => lesson.id === project.id && !lesson.documentOnly)
      || ![...state.loadedFileTexts].some(([path, original]) => state.fileTexts.get(path) !== original)) {
    return metadata;
  }
  const original = metadataDraftFromProject(project);
  // 원본과 헷갈리지 않게 "고친 것"을 붙이되, 무엇을 배우던 중인지는 지우지 않는다.
  if (!metadata.title || metadata.title === original.title) metadata.title = uiMessage('lesson.editedTitle', {title: original.title});
  if (metadata.summary === original.summary) metadata.summary = "";
  return metadata;
}

function sourceMatchesOpenedProject() {
  return state.loadedFileTexts.size === state.fileTexts.size
    && [...state.loadedFileTexts].every(([path, original]) => state.fileTexts.get(path) === original);
}
const lessonReplacement = { original: null, current: null, value: false };
function lessonSourceReplaced() {
  if (sourceMatchesOpenedProject()) return false;
  const original = [...state.loadedFileTexts.values()].join('\n');
  const current = [...state.fileTexts.values()].join('\n');
  if (lessonReplacement.original !== original || lessonReplacement.current !== current) {
    Object.assign(lessonReplacement, { original, current, value: sourceReplaced(original, current) });
  }
  return lessonReplacement.value;
}
function currentLessonMadiLimit() {
  const project = currentProject();
  if (!sourceMatchesOpenedProject()) return null;
  const name = courseProjectName(activeFile().path, project.id);
  // The first lesson follows the source configuration, as the published
  // workbench did. A source without a madi setting still runs once.
  if (project.id.startsWith('r1_course_') && name) {
    if (name.chapter === 1) return null;
    return name.chapter === 3 ? 3 : 1;
  }
  return Number.isSafeInteger(project.lessonRun?.count) ? project.lessonRun.count : null;
}
function currentWorkTitle(project = currentProject()) {
  return currentPortableMetadata(project).title || project.title;
}

function sourceDownloadName(path, project = currentProject(), title = currentWorkTitle(project)) {
  const name = path.split(/[\\/]/u).at(-1);
  const namedProject = title !== metadataDraftFromProject(project).title
    || project.id.startsWith("새작품_") || project.portableArtifact
    || new URLSearchParams(location.search).has("shelf");
  return project.files.length === 1 && namedProject
    ? screenFileName(name, title) : courseProjectName(name, project.id)?.file ?? name;
}

function escapeHtml(value = "") {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function projectLink({ projectId = "", role = "view", capability = "" } = {}) {
  return buildWorkbenchCapabilityLink({
    baseUrl: globalThis.location?.href ?? "",
    projectId,
    role,
    capability,
  });
}

function updateProjectLink(node, { href = "", label = "" } = {}) {
  if (!node) return;
  if (!href) {
    node.href = "#";
    node.textContent = label || "링크 없음";
    node.setAttribute("aria-disabled", "true");
    return;
  }
  node.href = href;
  node.textContent = label;
  node.setAttribute("aria-disabled", "false");
}

const EXECUTION_CONTROL_BINDINGS = Object.freeze([
  ["lifecycle-step", "canStep", "한 마디 앞으로", "최신 마디에서 멈춘 연속 실행만 한 마디 진행할 수 있습니다.", "step", "stepUnavailable"],
  ["lifecycle-stop", "canStop", "중지", "준비 중이거나 활성 상태인 실행이 없습니다.", "stop", "stopUnavailable"],
  ["history-back", "canBack", "한 마디 뒤로 보기", "읽을 수 있는 이전 마디가 없습니다.", "back", "backUnavailable"],
  ["history-branch", "canBranch", "현재 마디에서 갈라 이어가기", "갈라 이어갈 기록 마디가 없습니다.", "branch", "branchUnavailable"],
]);

function observationStatus(value, locale, previous) {
  if (!value) return previous;
  const selected = value.bogae_projection?.candidates?.[0]?.artifact?.view;
  const supply = selected?.kind === 'result_table' ? selected.table_projection : value.public_observation_table_projection;
  const items = [value, value.output_display, supply, ...(Array.isArray(supply?.tables) ? supply.tables : [])];
  const partial = items.some(item => item?.partial === true || item?.cut === true || item?.truncated === true);
  const {workEnded, partialData} = bookWords(locale);
  const base = previous.endsWith(' ' + partialData) ? previous.slice(0, -partialData.length - 1)
    : previous === partialData ? '' : previous;
  const current = value.done === true ? workEnded : base === workEnded ? '' : base;
  return [current, partial ? partialData : ''].filter(Boolean).join(' ');
}

function renderExecutionControls() {
  workbenchLogicalPresentationState.logicalPanel?.logicalExecution.refreshCoursePlay();
  const policy = executionControlPolicy(state.executionLifecycle, executionLifecycleContext());
  const primary = document.querySelector("[data-testid='lifecycle-run']");
  const changed = activeRunSourceChanged() || setupMovedSinceRun();
  const action = policy.canPause ? "pause" : policy.canResume && !changed ? "resume" : "start";
  const locale = document.documentElement.dataset.displayLocale ?? 'ko';
  const labelKey = action === "pause" ? "pause" : action === "resume" ? "resume" : changed && policy.canResume ? "runChanged" : "run";
  const label = displayMessage(labelKey, locale).text;
  let renderedRunLabel = uiMessage(action==="pause"?"pause":"work.run.action",{},locale);
  primary.dataset.action = action;
  primary.title = label;
  primary.setAttribute("aria-label", label);
  primary.disabled = Boolean(state.projectLoadError || state.runtimeBusy || state.sourceAnalysisInFlight)
    || (!policy.canPause && Boolean(state.livePump.inFlight))
    || !(policy.canPause || policy.canResume || policy.canStart || policy.canReturn);
  const blockConcurrentCommand = Boolean(state.runtimeBusy);
  const bogaeEntryInput=document.querySelector('[data-testid="bogae-entry"]');
  if(bogaeEntryInput) bogaeEntryInput.disabled=blockConcurrentCommand || policy.canPause || policy.canResume;
  const stepInFlight = Boolean(state.livePump.inFlight);
  for (const [testId, policyKey, label, unavailable, labelKey, reasonKey] of EXECUTION_CONTROL_BINDINGS) {
    const button = document.querySelector(`[data-testid='${testId}']`);
    if (!button) continue;
    const preparingStop = testId === "lifecycle-stop" && policy.status === EXECUTION_STATES.PREPARING;
    const pumpBoundaryCommand = testId === "lifecycle-pause" || testId === "lifecycle-stop";
    const concurrentBlocked = (blockConcurrentCommand && !preparingStop)
      || (stepInFlight && !pumpBoundaryCommand);
    const enabled = Boolean(policy[policyKey]) && !concurrentBlocked;
    const reasonCode = concurrentBlocked ? "operation_in_flight" : enabled ? "" : `${policy.status}_${policyKey}`;
    const reasonText = concurrentBlocked ? "이전 실행 명령이 완료되는 중입니다." : unavailable;
    button.disabled = !enabled;
    button.dataset.disabledReason = reasonCode;
    const shownLabel = locale === 'ko' ? label : displayMessage(labelKey, locale).text;
    const shownReason = locale === 'ko' ? reasonText : displayMessage(concurrentBlocked ? 'commandPending' : reasonKey, locale).text;
    const visibleKey={'lifecycle-step':'work.run.step','lifecycle-stop':'work.run.stop','history-back':'work.run.back','history-branch':'work.run.branch'}[testId];
    if(visibleKey)button.textContent=uiMessage(visibleKey,{},locale);
    button.title = enabled ? shownLabel : `${shownLabel}: ${shownReason}`;
    button.setAttribute("aria-label", enabled ? shownLabel : `${shownLabel}, ${displayMessage('disabled', locale).text}: ${shownReason}`);
  }
  els.root.dataset.executionState = policy.status;
  els.root.dataset.executionMode = policy.mode;
  els.root.dataset.executionGeneration = String(state.executionLifecycle.generation);
  if (workbenchLogicalPresentationState.logicalPanel && (workbenchLogicalPresentationState.logicalPanel.logicalExecution.ownsCurrentSource() || workbenchLogicalPresentationState.logicalPanel.logicalExecution.status().started)) {
    const logical = workbenchLogicalPresentationState.logicalPanel.logicalExecution.status();
    renderedRunLabel = uiMessage(logical.running?"pause":"work.run.action",{},locale);
    primary.dataset.action = logical.running ? "pause" : logical.started && !logical.failed ? "resume" : "start";
    primary.title = displayMessage(logical.running ? 'pause' : logical.started && !logical.failed ? 'resume' : 'logicalRun', locale).text;
    primary.setAttribute("aria-label", primary.title);
    primary.disabled = logical.busy || state.runtimeBusy || state.sourceAnalysisInFlight;
    for (const id of ["lifecycle-step","lifecycle-stop"]) {
      const node = document.querySelector(`[data-testid="${id}"]`);
      node.disabled = logical.busy || (id === "lifecycle-step"
        ? logical.running || state.runtimeBusy || state.sourceAnalysisInFlight
        : !logical.started);
      node.removeAttribute("data-disabled-reason");
    }
    for (const id of ["history-back","history-branch"]) document.querySelector(`[data-testid="${id}"]`).disabled = true;
    els.root.dataset.executionOwner = "logical_input";
    els.root.dataset.executionState = logical.running ? "running" : logical.started ? "paused" : "idle";
    const committed=currentLogicalPresentation()?.value;
    els.runStatus.textContent=displayMessage(logical.failed ? 'logicalFailed' : logical.running ? 'logicalRunning' : committed ? 'logicalPaused' : 'logicalReady', locale).text;
    els.runStatus.textContent=uiMessage(logical.failed?'work.run.stopped':logical.running?'runRunning':committed?'work.run.done':'work.run.ready',{},locale);
    renderCurrentMadi(committed);
    els.runHash.textContent=`state_hash: ${committed?.state_hash ?? committed?.frame?.state_hash ?? '-'}`;
  } else {
    els.root.dataset.executionOwner = "ordinary";
    if(workbenchLogicalPresentationState.logicalPanel?.logicalExecution.status().busy){
      primary.disabled=true;
      for(const id of ['lifecycle-step','lifecycle-stop'])document.querySelector(`[data-testid="${id}"]`).disabled=true;
    }
  }
  if (temporaryEditorRunning) {
    renderedRunLabel = uiMessage('work.cancel',{},locale);
    primary.dataset.action = 'cancel-temporary';
    primary.title = uiMessage('work.run.cancelTemporary',{},locale);
    primary.setAttribute('aria-label', primary.title);
    primary.disabled = false;
    for (const id of ['lifecycle-step','lifecycle-stop']) {
      document.querySelector(`[data-testid="${id}"]`).disabled = true;
    }
  }
  const progress = readRuntimePrefetchProgress();
  if (progress !== null && firstCourseIds.has(state.projectId) && action === 'start') {
    const preparing = uiMessage('work.run.progress',{progress},locale);
    renderedRunLabel = preparing;
    primary.title = preparing;
    primary.setAttribute('aria-label', preparing);
    primary.disabled = true;
  }
  if (primary.textContent !== renderedRunLabel) primary.textContent = renderedRunLabel;
  if (setupMovedSinceRun()) els.runStatus.textContent = displayMessage('runDirty', locale).text;
  const frame = activeFrame();
  if (els.root.dataset.executionOwner === 'ordinary' && !changed && !temporaryEditorRunning &&
      !state.runtimeBusy && !state.sourceReadinessRunBlocked && !state.projectExecution?.failure &&
      !state.projectExecution?.importedRecord && !workbenchHostExecutionState.hostStopNotice &&
      !workbenchHostExecutionState.pendingBogaeDisplay && !workbenchHostExecutionState.rejectedBogaeDisplay &&
      !state.projectLoadError && !state.sourceAnalysisInFlight && frame &&
      activeRun()?.project_id === state.projectId && ['done','paused'].includes(policy.status)) {
    const message = observationStatus(frame.wasm_state, locale, els.runStatus.textContent);
    if (message !== els.runStatus.textContent) els.runStatus.textContent = message;
  }
  waterLedger?.paintRunStatus();
}

document.addEventListener('ddn-display-locale-change', renderExecutionControls);
document.addEventListener('ddn-display-locale-change', () => renderCurrentMadi(...shownMadi));
onRuntimePrefetchProgress(renderExecutionControls);

// 실행 기록과 이어지지 않은 실패도 엔진이 준 까닭을 그대로 보인다. 새 까닭을 짓지 않는다.
function currentFailedRunDiagnostics() {
  const exact = boundFailedRunDiagnostics();
  if (exact.length) return exact;
  // 고친 원문이라도 방금 실행한 바로 그 글이면 입력 실행이 준 까닭을 숨기지 않는다.
  const opened = sourceMatchesOpenedProject();
  if (!opened && inputAttempt !== inputAttemptKey()) return exact;
  if (opened && state.executionLifecycle.status === 'failed') {
    const failed = state.diagnostics.filter(item => item?.severity === 'error' && item.message);
    if (failed.length) return failed.slice(-1);
  }
  const inputFailure = workbenchLogicalPresentationState.logicalPanel?.logicalExecution?.failureMessage?.()
    || (inputStartFailure?.project === currentProject().id ? inputStartFailure.message : '');
  if (inputFailure && inputFailure === inputStartFailure?.message && inputStartFailure.reason) return [inputStartFailure.reason];
  if (inputFailure) return [{ code: inputFailure.match(/^E_[A-Z0-9_]+/)?.[0] ?? 'E_RUN', severity: 'error', message: inputFailure.replace(/^E_[A-Z0-9_]+:\s*/, '') }];
  const graph = opened ? state.projectGraph?.error : null;
  return graph?.message && state.executionLifecycle.status === 'failed'
    ? [{ ...graph, severity: 'error' }] : [];
}
/** 시작하다 실패한 까닭과 그때의 원문. 원문이나 작품이 바뀌면 쓰지 않는다. */
let startFailure = null;
function startFailureDiagnostics() {
  if (!startFailure || state.executionLifecycle.status !== 'failed' || state.executionLifecycle.reason !== 'prepare_failed'
      || startFailure.projectId !== state.projectId || startFailure.source !== els.sourceEditor.value) return [];
  const { code, message } = startFailure;
  return [{ code, severity: 'error', message: /Maximum call stack|too much recursion|memory access out of bounds|\bunreachable\b/iu.test(message)
    ? uiMessage('work.temp.engineStopped') : message }];
}
function boundFailedRunDiagnostics() {
  const preparationFailure = state.projectExecution.failure;
  if (state.executionLifecycle.status === 'failed' && state.executionLifecycle.reason === 'prepare_failed'
      && preparationFailure?.source_hash && preparationFailure.diagnostic
      && preparationFailure.source_hash === currentVirtualProjectSourceHash(currentProject())) {
    return [{...preparationFailure.diagnostic, severity: 'error'}];
  }
  const context = workbenchHostExecutionState.failedRunDiagnosticContext;
  const run = context?.run;
  if (!run || context.projectId !== state.projectId || context.editEpoch !== coCreationEditEpoch
      || !state.runs.includes(run) || run.project_id !== state.projectId
      || state.executionLifecycle.status !== 'failed' || state.executionLifecycle.run_id !== run.run_id) return startFailureDiagnostics();
  const sourceHash = currentVirtualProjectSourceHash(currentProject())
    || `candidate:fnv1a32:${stableHash(activeRuntimeSourceText(currentProject()))}`;
  return run.source_hash === sourceHash && run.failure ? [{...run.failure, severity: 'error'}] : [];
}

function activeRunSourceChanged() {
  const run = activeRun();
  const sourceHash = currentVirtualProjectSourceHash(currentProject())
    || `candidate:fnv1a32:${stableHash(activeRuntimeSourceText(currentProject()))}`;
  return Boolean(run && run.source_hash !== sourceHash);
}

function isPortableJ1Tree(project, projectSource) {
  return Boolean(project.portableArtifact && workbenchSourceProfile(project) === 'v1-core-v25-ja-base-r1'
    && (projectSource ?? currentVirtualProjectSource(project))?.root_path);
}

// Only a slider moved for this source counts. A reopened run keeps its own values.
function setupMovedSinceRun() {
  const run = activeRun(), model = state.projectControls;
  return Boolean(run && run.project_id === state.projectId && shownSetupControls(currentProject())
    ?.some(({ name, value }) => value !== (run.setup?.values?.[name]
      ?? model.controls.find(control => control.name === name)?.value)));
}

let workCopies = null;
const releaseText = () => document.querySelector('[data-testid="browser-release-notice"]')?.textContent.trim() ?? '';
const pastResult = createPastResult({ projectId: () => state.projectId });
document.addEventListener('ddn-project-changed', pastResult.paint);
document.addEventListener('ddn-display-locale-change', pastResult.paint);
const copyResults = createCopyResults({ version: releaseText, finished: pastResult.finished });
let pastResultIsLive = false;
/** 지난 결과의 칸은 하나다. 지금 보이는 결과가 있는 쪽으로 옮긴다. */
function placePastResult(live) {
  pastResultIsLive = live;
  document.querySelector(live ? '[data-testid="bogae-text-output"]' : '[data-testid="temporary-editor-run"] [data-temp="madi-bar"]')
    ?.[live ? 'after' : 'before'](pastResult.panel);
}
function noteLiveRunDone() {
  const run = activeRun(), project = currentProject();
  if (!run?.frames.length || run.read_only_branch || project.waterLedger || activeRunSourceChanged()) return;
  const projectSource = currentVirtualProjectSource(project);
  const record = { id: run.run_id, completedMadi: run.frames.length,
    frames: run.frames.map(frame => ({ ...frame.wasm_state, state_hash: frame.state_hash, tick_id: frame.madi })),
    context: { projectId: project.id, documentId: activeFile().path, source: els.sourceEditor.value, profile: workbenchSourceProfile(project),
      projectSource: projectSource?.root_path ? projectSource : null,
      controls: Array.isArray(run.setup?.controls) ? run.setup.controls : [] } };
  placePastResult(true);
  copyResults.observe({ ...record, status: 'running' });
  copyResults.observe({ ...record, status: 'completed' });
}
/** 이전 마디를 보거나 원문을 고치면 지난 결과도 그에 맞춘다. */
function syncLivePastResult() {
  if (!pastResultIsLive) return;
  const run = activeRun(), last = (run?.frames.length ?? 0) - 1;
  pastResult.show({ madi: last >= 0 && state.cursorIndex >= 0 && state.cursorIndex < last ? run.frames[state.cursorIndex].madi : null,
    fresh: Boolean(run) && !activeRunSourceChanged() && !setupMovedSinceRun() });
}
async function readWorkForCopy(reason) {
  const project = currentProject();
  const stamp = () => JSON.stringify([state.projectId, state.projectEditGeneration, state.completionDocumentVersion,
    [...state.fileTexts].filter(([path]) => path !== 'ddn.lock'), els.sourceEditor.value]);
  const source = currentVirtualProjectSource(project);
  let lock = { present: Boolean(source?.files.some(file => file.path === 'ddn.lock')), matched: false };
  // 실행할 때 새로 만들 잠금글을 먼저 만들어, 원문과 맞는 짝을 남긴다. 못 만들면 맞는다고 하지 않는다.
  if (lock.present && reason === 'run') {
    const refreshed = await refreshGeneratedProjectLockForRun(source).catch(() => null);
    lock.matched = Boolean(refreshed && refreshed !== source);
  }
  // 지금 원문으로 잠금글을 새로 셈해 글자까지 같을 때만 맞는다고 한다. 여기서는 아무것도 바꾸지 않는다.
  if (lock.present && !lock.matched) {
    const now = currentVirtualProjectSource(project);
    const fresh = await runtimeBridge.projectGajiLock({ ...now, files: now.files.filter(file => file.path !== 'ddn.lock') }, { allowMissing: true }).catch(() => null);
    lock.matched = Boolean(fresh) && fresh.trimEnd() === String(state.fileTexts.get('ddn.lock') ?? '').trimEnd();
  }
  return { projectId: project.id, title: currentWorkTitle(project), profile: workbenchSourceProfile(project),
    root: source?.root_path ?? '', entry: localProjectEntryPath(project),
    files: project.files.map(file => ({ path: file.path, role: file.role, source: String(state.fileTexts.get(file.path) ?? '') })),
    lock, missing: pngProductHost?.state().hasInput ? ['PNG'] : [], version: releaseText(),
    edited: !project.waterLedger && !els.sourceEditor.readOnly && !sourceMatchesOpenedProject(), stamp: stamp() };
}

/** 저장본이 아닌 한 파일 입력 작품. 임시 실행에는 입력이 없으므로, 고친 뒤에도 지금 원문에 입력 계약을 다시 잇는다. */
function usesOpenInputSource() {
  const project = currentProject(), panel = workbenchAuthoredPanelAccess.current;
  return project.files.length === 1 && !currentVirtualProjectSource(project)?.root_path
    && !panel?.hasNativeSourceContext() && !panel?.hasSourceEdits();
}

function useTransportInput() {
  return currentProject().id !== 'ten_madi_transport'
    || /입력사용\s*:\s*참거짓\s*:=\s*참\s*\./u.test(els.sourceEditor.value);
}

/** 그냥 글 안에 {이름}으로 쓰인, 원문에 있는 이름. 없으면 null. */
function nameInPlainText(source) {
  const text = source.replace(/^\s*\/\/.*$/gmu, '');
  const names = new Set([...text.replace(/"(?:[^"\\]|\\.)*"/gu, '""').matchAll(/([\p{L}_][\p{L}\p{N}_]*)\s*(?::\s*[\p{L}_][\p{L}\p{N}_]*\s*)?(?::=|<-)/gu)].map(found => found[1]));
  for (const [, pattern, words] of text.matchAll(/(글무늬\s*\{\s*)?"((?:[^"\\]|\\.)*)"/gu)) {
    if (pattern) continue;
    for (const [, name] of words.matchAll(/\{\s*([\p{L}_][\p{L}\p{N}_]*)\s*\}/gu)) if (names.has(name)) return name;
  }
  return null;
}
/** 채비 밖에서 처음 값을 주고 매마디 안에서 제 값에 이어 쓰는 이름. 엔진은 마디마다 처음 값으로 되돌린다. 없으면 null. */
function nameRestartedEachStep(source) {
  // 글과 덧말을 같은 길이의 빈칸으로 바꿔 괄호만 센다.
  const text = source.replace(/"(?:[^"\\]|\\.)*"|\/\/[^\n]*/gu, found => ' '.repeat(found.length));
  const starts = new Map(), open = [];
  let from = 0;
  for (let at = 0; at < text.length; at += 1) {
    const mark = text[at];
    if (mark === '{') {
      const head = text.slice(from, at).trim();
      open.push(/\(\s*매마디\s*\)\s*마다$/u.test(head) ? 'step' : /(?:^|\s|\}|\))(?:이면|아니면|고르기)$/u.test(head) ? 'branch' : 'other');
      from = at + 1;
    } else if (mark === '}') { open.pop(); from = at + 1; }
    else if (mark === '.' && !/\d/u.test(text[at + 1] ?? '')) {
      const line = text.slice(from, at).trim(); from = at + 1;
      const found = /^([\p{L}_][\p{L}\p{N}_]*)\s*(:\s*[\p{L}\p{N}_]+\s*)?(<-|:=)\s*([\s\S]+)$/u.exec(line);
      if (!found) continue;
      const [, name, kind, , value] = found;
      if (!open.length) { if (/^-?\d+(?:\.\d+)?$/u.test(value)) starts.set(name, { line: `${line}.`, example: `채비 { ${name}${kind?.trim() ?? ''} := ${value}. }.` }); else starts.delete(name); }
      else if (open[0] === 'step' && open.slice(1).every(kind => kind === 'branch') && starts.has(name)
        && new RegExp(`(?<![\\p{L}\\p{N}_.])${name}(?![\\p{L}\\p{N}_])`, 'u').test(value)) return starts.get(name);
    }
  }
  return null;
}
let plainTextNotice = null;
function clearPlainTextNotice() {
  if (plainTextNotice && els.sourceEditor.dataset.completionNotice === plainTextNotice.text) els.sourceEditor.dataset.completionNotice = '';
  plainTextNotice = null;
}
function notePlainTextName() {
  clearPlainTextNotice();
  const source = els.sourceEditor.value, name = nameInPlainText(source), restarted = name ? null : nameRestartedEachStep(source);
  if (restarted) {
    plainTextNotice = { project: currentProject().id, source, text: uiMessage('work.run.restarted', restarted) };
    els.sourceEditor.dataset.completionNotice = plainTextNotice.text;
  }
  if (name) {
    plainTextNotice = { project: currentProject().id, source, text: uiMessage('work.run.plainName', { shown: `{${name}}`, example: `(${name}=${name}) 글무늬{"{${name}}"} 보여주기.` }) };
    els.sourceEditor.dataset.completionNotice = plainTextNotice.text;
  }
  document.dispatchEvent(new CustomEvent('ddn-completion-notice'));
}
// 다른 작품을 못 열어 쓰던 작품으로 되돌아왔을 때 그 까닭. 고치거나 실행하거나 다른 작품을 열면 사라진다.
let openFailure = null;
const currentOpenFailure = () => openFailure?.projectId === state.projectId && openFailure.source === els.sourceEditor.value ? [openFailure.diagnostic] : [];
let inputStartFailure = null, inputAttempt = '';
function inputAttemptKey() { return JSON.stringify([state.projectId, activeFile().path, els.sourceEditor.value]); }
const usesEditorRun=panel=>Boolean(pngProductHost?.state().hasInput||currentProject().directDdnWork||isPortableJ1Tree(currentProject())||(currentProject().sourceOnlyFreshExecution&&!workbenchLogicalPresentationState.logicalPanel?.logicalExecution.ownsCurrentSource())||panel.hasSourceEdits()||(currentProject().nativeSaveOnFirstUse&&!panel.hasNativeSourceContext()));
async function primaryExecutionCommand() {
  const project=currentProject(),player=workbenchLogicalPresentationState.logicalPanel?.logicalExecution;
  const source=activeSourceText();
  const pending=player&&!player.status().running&&!player.status().busy&&project.files.length===1
    ?prepareArrows(source,document.querySelector('[data-testid=lifecycle-run]')):null;
  try{return await executePrimary(pending,project,source);}
  finally{pending?.stop();}
}
async function executePrimary(pending,origin,originalSource) {
  if (cleanupShell && !temporaryEditorRunning && !currentProject().waterLedger && !els.sourceEditor.readOnly && !els.sourceEditor.value.trim()) {
    // 같은 말을 다시 할 때도 보이게 먼저 비운다.
    els.sourceEditor.dataset.completionNotice = '';
    document.dispatchEvent(new CustomEvent('ddn-completion-notice'));
    els.sourceEditor.dataset.completionNotice = uiMessage('work.run.empty');
    document.dispatchEvent(new CustomEvent('ddn-completion-notice'));
    els.sourceEditor.focus({ preventScroll: true });
    return false;
  }
  if(currentProject().waterLedger) return waterLedger?.run() ?? false;
  if(cleanupShell&&temporaryEditorRunning){temporaryEditorRun.cancel();renderExecutionControls();cleanupShell.refresh();return false;}
  openFailure = null;
  if (cleanupShell) notePlainTextName();
  if(workCopies&&!state.runtimeBusy&&state.runtimeStatus!=='running'&&!workbenchLogicalPresentationState.logicalPanel?.logicalExecution.status().running
    &&!await workCopies.before('run'))return false;
  const project=currentProject();
  const player=workbenchLogicalPresentationState.logicalPanel?.logicalExecution;
  const plain=project.files.length===1 && !currentVirtualProjectSource(project)?.root_path
    && workbenchSourceProfile(project)===SOURCE_ANALYSIS_PROFILE_IDENTITY
    && !workbenchAuthoredPanelAccess.current.hasNativeSourceContext()
    && (!project.logicalInput || ['drop','source'].includes(project.logicalInput.trial));
  if(plain && player && !player.status().busy && !player.status().running){
    const source=activeSourceText();
    const trial=await dropInput(source);
    if(currentProject()!==project || activeSourceText()!==source)return false;
    if(trial)project.logicalInput=trial;
    else if(project.logicalInput){
      await player.resetForProject();
      if(currentProject()!==project || activeSourceText()!==source)return false;
      delete project.logicalInput;
    }
  }
  if(useTransportInput()&&currentProject().logicalInput&&workbenchLogicalPresentationState.logicalPanel&&(plain||logicalEditorSourceSnapshot()||usesOpenInputSource())){
    const logical=workbenchLogicalPresentationState.logicalPanel.logicalExecution;
    if(logical.status().busy)return false;
    inputStartFailure=null;inputAttempt=inputAttemptKey();
    if(!logical.ownsCurrentSource()&&!await connectProjectInput(currentProject())){renderExecutionControls();cleanupShell?.refresh();return false;}
    if(pending && (origin!==currentProject()||originalSource!==activeSourceText()))return false;
    pending?.stop();
    return logical.command('primary',pending?.events);
  }
  const logical=workbenchLogicalPresentationState.logicalPanel?.logicalExecution;
  if(useTransportInput()&&logical?.ownsBoundStandaloneSource()){
    if(logical.status().busy||state.runtimeBusy||state.sourceAnalysisInFlight)return false;
    return logical.command('primary');
  }
  if(cleanupShell&&temporaryEditorRun&&!state.runtimeBusy&&state.runtimeStatus!=='running'){
    const panel=workbenchAuthoredPanelAccess.current;
    // A checked saved Native source must use the existing selected-source
    // run owner, not the separate temporary editor VM (which has no Run grant).
    const registeredSource = workbenchSourceProfile(currentProject())==='v1-core-v25-ja-base-r1'
      &&panel.getRegisteredSourceArtifact();
    if(registeredSource){
      const result=await temporaryEditorRun.start(1);
      renderExecutionControls();cleanupShell.refresh();return result;
    }
    let selectedNativeSource=false;
    if(currentProject().sourceOnlyFreshExecution&&panel.hasNativeSourceContext()&&!panel.hasSourceEdits()){
      const artifact=panel.getRunProjectArtifact();
      if(artifact){
      const binding=JSON.stringify([state.projectId,state.projectEditGeneration,els.sourceEditor.value,artifact]);
      const probe=await runtimeBridge.authoredProjectOperation({operation:'source_probe',text:JSON.stringify({artifact_json_utf8:artifact})});
      if(binding!==JSON.stringify([state.projectId,state.projectEditGeneration,els.sourceEditor.value,panel.getRunProjectArtifact()]))return false;
      if(!['true','false'].includes(probe))throw Error('등록 원문의 실행 문맥을 확인하지 못했습니다. 저장본은 유지했습니다.');
      if(state.runtimeBusy||state.runtimeStatus==='running')return false;
      // source_probe says whether registration is required, not whether
      // the protected Native source is selected. Both accepted answers keep
      // the saved source on its Native owner; the host still checks authority.
      selectedNativeSource=true;
      }
    }
    // Other editor-local execution retains its existing A/B/C isolation.
    if(!selectedNativeSource&&usesEditorRun(panel)){
      const lessonRun = sourceMatchesOpenedProject() ? currentProject().lessonRun : null;
      const count = currentLessonMadiLimit() ?? temporaryEditorRun.readRequestedMadi();
      const view = lessonRun?.view ?? temporaryRunRoot.querySelector('[data-temp="view"]').value;
      const result=await temporaryEditorRun.start(count,
        {pending,bogaeEntry:pngProductHost?.state().hasInput?document.querySelector('[data-testid="bogae-entry"]').value.trim():view});
      renderExecutionControls();cleanupShell.refresh();return result;
    }
  }
  if(workbenchLogicalPresentationState.logicalPanel?.logicalExecution.status().busy)return false;
  if(currentProject().nativeSaveOnFirstUse&&!workbenchAuthoredPanelAccess.current.getRunProjectArtifact()) {
    if(!window.confirm('이 공식 작품을 새 ID로 내 작업에 저장하고 실행할까요? 기존 작품과 저장본은 바꾸지 않습니다.'))return false;
    try{await saveProjectSnapshot();}catch{return false;}
  }
  if (workbenchLogicalPresentationState.logicalPanel && (workbenchLogicalPresentationState.logicalPanel.logicalExecution.ownsCurrentSource() || workbenchLogicalPresentationState.logicalPanel.logicalExecution.status().started)) return workbenchLogicalPresentationState.logicalPanel.logicalExecution.command('primary');
  if (state.executionLifecycle.status === EXECUTION_STATES.HISTORY_READONLY && !moveTowardLatest(true)) return false;
  const policy = executionControlPolicy(state.executionLifecycle, executionLifecycleContext());
  if (policy.canPause) return pauseRun();
  if (policy.canResume && !activeRunSourceChanged() && !setupMovedSinceRun()) return resumeRun();
  if (policy.canResume && !await stopRun()) return false;
  return startRun();
}

function renderServerProject() {
  const server = state.serverProject;
  const project = currentProject();
  const projectId = server.projectId || state.capabilitySession?.project_id || "";
  const revisionId = server.headRevisionId || "";
  const role = state.capabilitySession?.role || server.role || "";
  const canEdit = role === "edit" || !projectId;
  const canPortableClone = Boolean(project.portableArtifact?.content_sha256);
  els.projectServerMeta.textContent = projectId
    ? `프로젝트: ${projectId} · 현재 저장: ${revisionId || "-"} · 권한: ${role === "edit" ? "편집" : role === "view" ? "보기" : "미지정"}`
    : "아직 서버에 저장하지 않았습니다.";
  const saveButton = document.querySelector("[data-testid='project-save']");
  saveButton.disabled = Boolean(projectId && !canEdit);
  renderPersistenceFeedback();
  renderExecutionControls();
  if (els.projectClone) {
    els.projectClone.disabled = !canPortableClone && (!projectId || !state.capabilitySession?.capability);
    els.projectClone.dataset.disabledReason = els.projectClone.disabled ? "clone_source_unavailable" : "";
    els.projectClone.textContent = canPortableClone || role === "view" ? "내 버전 만들기" : "복제본 만들기";
  }
  updateProjectLink(els.projectEditLink, {
    href: projectId && server.editCapability
      ? projectLink({ projectId, role: "edit", capability: server.editCapability })
      : "",
    label: "편집 링크",
  });
  updateProjectLink(els.projectViewLink, {
    href: projectId && server.viewCapability
      ? projectLink({ projectId, role: "view", capability: server.viewCapability })
      : "",
    label: "보기 링크",
  });
  const revisions = Array.isArray(server.revisions) ? server.revisions : [];
  els.projectRevisionList.innerHTML = revisions.length
    ? revisions
      .map((row) => {
        const rid = String(row.revision_id ?? "");
        const content = String(row.content_sha256 ?? "").slice(0, 12);
        const pack = String(row.package_hash ?? "").slice(0, 12);
        const isHead = rid === revisionId;
        const restoreButton = isHead || !canEdit
          ? ""
          : `<button type="button" data-testid="project-restore-revision" data-project-restore-revision="${escapeHtml(rid)}" title="이 판을 복원해 최신 저장본으로 만들기">복원</button>`;
        return `<span class="project-revision-item" data-testid="project-revision-item" data-project-revision-id="${escapeHtml(rid)}" data-head="${isHead ? "true" : "false"}"><span>rev ${escapeHtml(rid)} · content ${escapeHtml(content || "-")} · package ${escapeHtml(pack || "-")}</span>${restoreButton}</span>`;
      })
      .join("")
    : "<span>저장 이력 없음</span>";
  const conflict = server.conflict;
  els.projectConflictPanel.classList.toggle("hidden", !conflict);
  if (conflict) {
    els.projectConflictMessage.textContent = conflict.message || "다른 창에서 먼저 저장되었습니다.";
    els.projectConflictServer.textContent = `server: ${conflict.serverRevisionId || "-"} · ${String(conflict.serverContentSha256 || "").slice(0, 16) || "-"}`;
    els.projectConflictLocal.textContent = `local parent: ${conflict.localParentRevisionId || "-"}`;
    els.projectConflictLocalPackage.value = conflict.localPackageJson || "";
  } else {
    els.projectConflictLocalPackage.value = "";
  }
}

function renderPortableLineage(project = currentProject()) {
  if (!els.portableLineageOrigin) return;
  const lineage = project.portableSnapshot?.lineage ?? currentPortableLineage(project);
  const originLabel = project.portableArtifact
    ? String(lineage.source_lesson_id || project.portableSnapshot?.source_lesson_id || "portable")
    : project.id === ONE_FILE_DDN_PROJECT_ID
      ? "custom"
      : project.title;
  const fileHash = project.portableArtifact?.content_sha256
    ? String(project.portableArtifact.content_sha256).slice(0, 12)
    : "-";
  const version = state.serverProject.headRevisionId
    ? `revision ${state.serverProject.headRevisionId}`
    : project.id.includes("_clone_")
      ? project.id
      : "-";
  els.portableLineageOrigin.textContent = `원본: ${originLabel || "-"}`;
  els.portableLineageFile.textContent = `받은 파일: ${fileHash}`;
  els.portableLineageVersion.textContent = `내 버전: ${version}`;
}

function stableHash(text) {
  let hash = 0x811c9dc5;
  for (let i = 0; i < text.length; i += 1) {
    hash ^= text.charCodeAt(i);
    hash = Math.imul(hash, 0x01000193);
  }
  return (hash >>> 0).toString(16).padStart(8, "0");
}

function activeSourceText() {
  return state.fileTexts.get("lesson.ddn") ?? state.fileTexts.get(activeFile().path) ?? "";
}

function localProjectEntryPath(project = currentProject()) {
  const payload = localProjectTreePayloadFromSnapshot(project.portableSnapshot ?? {});
  return String(payload?.entry_path ?? project.files?.[0]?.path ?? "lesson.ddn").trim() || "lesson.ddn";
}

function activeRuntimeSourceText(project = currentProject()) {
  const entryPath = localProjectEntryPath(project);
  return state.fileTexts.get(entryPath) ?? state.fileTexts.get("lesson.ddn") ?? state.fileTexts.get(activeFile(project).path) ?? "";
}

const { sourceReadinessViewOnly, sourceReadinessApplyOutcome, sourceReadinessRunOutcome, refreshPendingSourceReadiness, refreshSourceReadiness, moduleDirectiveRegistryForProject, refreshAuthoritativeSourceReadiness, getSourceReadinessCandidate, sameAuthoritativeRepairCandidate, sourceReadinessSnapshot, applySourceReadinessFixIt } = createSourceReadinessModel({ readNativeProjectArtifact:()=>workbenchAuthoredPanelAccess.current.hasNativeSourceContext()?workbenchAuthoredPanelAccess.current.getRunProjectArtifact():"", state, els, currentProject, activeRuntimeSourceText, localProjectEntryPath, analyzeSourceReadiness, workbenchSourceProfile, currentVirtualProjectSource, SOURCE_ANALYSIS_PROFILE_IDENTITY, runtimeBridge, projectEditDiagnostic, MODULE_DIRECTIVE_ANALYSIS_SNAPSHOT_SCHEMA, projectAuthoritativeSourceAnalysis, projectSourceAnalysisUnavailable, applySourceReadinessFix, SOURCE_READINESS_FIX_ID, pushDiagnostic, renderAll, syncNativeProjectFromState, markCurrentProjectExecutionStale, refreshProjectGraph, ONE_FILE_DDN_PROJECT_ID, writeOneFileDraft });

function currentVirtualProjectSource(project = currentProject()) {
  const payload = localProjectTreePayloadFromSnapshot(project.portableSnapshot ?? {});
  if (!payload) return null;
  const files = [];
  const seen = new Set();
  for (const file of Array.isArray(payload.files) ? payload.files : []) {
    const pathValue = String(file?.path ?? "").trim();
    if (!pathValue || seen.has(pathValue)) continue;
    seen.add(pathValue);
    files.push({
      path: pathValue,
      role: String(file?.role ?? "ddn_source").trim() || "ddn_source",
      utf8_text: String(state.fileTexts.get(pathValue) ?? file?.utf8_text ?? file?.text ?? ""),
    });
  }
  if (!files.length) return null;
  return {
    schema: "ddn.virtual_project_source.v1",
    kind: "seamgrim.local_project_tree.v0",
    root_path: String(payload.root_path ?? "").trim(),
    entry_path: String(payload.entry_path ?? "").trim(),
    files,
  };
}

const { currentProjectDdnSources, declaredActionMapFromProject, refreshProjectControls, scheduleProjectControlsRefresh, setupControlTestId, renderProjectControls } = createProjectControls({ buildProjectControlModel, currentProject, els, emptyProjectControlModel, normalizeActionMap, renderExplorationPresets, runtimeBridge, state });

function currentVirtualProjectSourceHash(project = currentProject()) {
  const source = currentVirtualProjectSource(project);
  return virtualProjectSourceHash(source);
}

function virtualProjectSourceHash(source) {
  if (!source) return "";
  return `candidate:fnv1a32:virtual_project_source:${stableHash(stableCanonicalJson(source))}`;
}

function emptyProjectLockTrust() {
  return {
    schema: "seamgrim.workbench.project_lock_trust.v1",
    verified_source_hash: "",
    verified_lock_sha256: "",
    local_non_lock_edit_after_verified: false,
  };
}

function resetProjectExecutionState({ keepImportedRecord = true } = {}) {
  state.projectExecution = {
    importedRecord: keepImportedRecord ? state.projectExecution?.importedRecord ?? null : null,
    current: null,
    previousSuccess: state.projectExecution?.previousSuccess ?? null,
    failure: null,
    lockManuallyEdited: state.projectExecution?.lockManuallyEdited ?? false,
    lockTrust: emptyProjectLockTrust(),
  };
}

function seedImportedProjectExecutionRecord(project = currentProject()) {
  const evidence = importedProjectRunEvidenceFromProject(project);
  state.projectExecution = {
    importedRecord: evidence
      ? {
          schema: "seamgrim.workbench.imported_project_execution_record.v1",
          state: "imported_record",
          evidence,
          source_hash: currentVirtualProjectSourceHash(project),
        }
      : null,
    current: null,
    previousSuccess: state.projectExecution?.previousSuccess ?? null,
    failure: null,
    lockManuallyEdited: false,
    lockTrust: emptyProjectLockTrust(),
  };
}

function markCurrentProjectExecutionStale(reason = "source_edit") {
  const failedRun = reason === 'step_failed' ? state.runs.find(run =>
    run.run_id === state.executionLifecycle.run_id && run.project_id === state.projectId) : null;
  workbenchHostExecutionState.failedRunDiagnosticContext = failedRun
    ? {run: failedRun, projectId: state.projectId, editEpoch: coCreationEditEpoch} : null;
  // Retire only the active read-only child. Its immutable parent/history
  // stays available; an old Native reply cannot become this edited source.
  if (["source_edit", "edit_recovered"].includes(reason) && state.wasm?.isReadOnlyBranch?.()) {
    cancelLivePump("branch_source_edited");
    runtimeBridge.cancelExecution("원문이 바뀌어 이전 갈래를 닫았습니다.");
    applyExecutionEvent(EXECUTION_EVENTS.SOURCE_EDITED);
    state.wasm = null;
    state.activeRunId = "";
    state.cursorIndex = -1;
    state.runtimeBusy = false;
  }
  // Branch acquisition changes owner, not source; normal source guards remain.
  if (reason !== "native_readonly_branch") invalidateSelectedTableHost(reason);
  temporaryEditorRun?.contextChanged();
  workbenchLogicalPresentationState.logicalPanel?.logicalExecution.contextChanged()?.catch(error=>pushDiagnostic('E_LOGICAL_INPUT_CLOSE',String(error),'error'));
  mathWorkbenchProductHost?.invalidate('원문이 바뀌어 이전 수학 결과와 요청을 폐기했습니다.');
  notebookHost?.invalidate();
  const current = state.projectExecution?.current;
  if (!current) return;
  state.projectExecution.previousSuccess = {
    ...current,
    state: "previous_success",
    stale_reason: reason,
  };
  state.projectExecution.current = null;
}

function outputRowsFromWasmState(wasmState = {}) {
  const outputLog = wasmState?.resources?.value_json?.output_log;
  if (Array.isArray(outputLog) && outputLog.length) {
    return outputLog.map((row)=>String(row?.text ?? row?.value ?? ""));
  }
  if (Array.isArray(wasmState?.row)) {
    return wasmState.row.map((value) => String(value ?? ""));
  }
  return [];
}

function observationRowsFromWasmState(wasmState = {}, outputRows = []) {
  const channels = Array.isArray(wasmState?.channels) ? wasmState.channels : [];
  return outputRows.map((value, index) => {
    const channel = channels[index] && typeof channels[index] === "object" ? channels[index] : {};
    return {
      index,
      observation_id: `project.obs.${index + 1}`,
      name: String(channel.key ?? `output_${index + 1}`),
      value_text: String(value ?? ""),
      unit: "",
      committed_madi: readMadi(wasmState, index === 0 ? 0 : index),
      target_path: "",
      runtime_state_hash: readStateHash(wasmState, ""),
      source: "workbench_current_file_tree_vm",
      state_hash_participation: false,
    };
  });
}

async function buildProjectObservationTraceFromVm({
  prepared,
  wasmState,
  outputRows,
  observationRows,
  vmLifecycle = "updateLogic+reset+runTicks(1)",
} = {}) {
  const trace = {
    schema: "ddn.local_project.observation_trace.v1",
    source: "workbench_current_file_tree_vm",
    row_count: observationRows.length,
    rows: observationRows.map((row) => ({
      ...row,
      target_path: String(prepared?.target_path ?? row.target_path ?? ""),
    })),
    determinism: {
      source: "workbench-current-file-tree",
      frontdoor: "wasm_project_prepare_link_json",
      vm_lifecycle: vmLifecycle,
      requested_ticks: 1,
      committed_madi: readMadi(wasmState, 0),
      runtime_state_hash: readStateHash(wasmState, ""),
      project_graph_sha256: String(prepared?.project_graph?.project_graph_sha256 ?? ""),
      linked_execution_source_sha256: String(prepared?.linked_execution_source_sha256 ?? ""),
      prepare_link_sha256: String(prepared?.prepare_link_sha256 ?? ""),
      output_rows: outputRows,
      state_hash_formula_change: false,
    },
  };
  const traceSha = await sha256HexUtf8(stableCanonicalJson(trace));
  return {
    ...trace,
    trace_sha256: traceSha ? `sha256:${traceSha}` : `candidate:fnv1a32:trace:${stableHash(stableCanonicalJson(trace))}`,
  };
}

function buildProjectRunLineageFromCurrentExecution({
  prepared,
  run,
  frame,
  boundedStateSha256,
  vmLifecycle = "updateLogic+reset+runTicks(1)",
} = {}) {
  const request = {
    frontdoor: "wasm_project_prepare_link_json",
    vm_lifecycle: vmLifecycle,
    requested_ticks: 1,
    target: String(prepared?.target ?? ""),
    target_path: String(prepared?.target_path ?? ""),
    run_id: String(run?.run_id ?? ""),
  };
  const runRequestHash = `candidate:fnv1a32:project_run_request:${stableHash(stableCanonicalJson(request))}`;
  const lineage = {
    schema: "seamgrim.local_project_run_lineage.v0",
    project_graph_hash: String(prepared?.project_graph?.project_graph_sha256 ?? ""),
    lock_hash: String(prepared?.verified_lock?.lock_sha256 ?? ""),
    linked_source_hash: String(prepared?.linked_execution_source_sha256 ?? ""),
    run_request_hash: runRequestHash,
    parent_run_id: String(run?.parent_run_id ?? ""),
    branch_madi: run?.parent_madi === null || run?.parent_madi === undefined ? null : Number(run.parent_madi),
    branch_state_hash: String(run?.parent_state_hash ?? ""),
    final_state_hash: String(frame?.state_hash ?? ""),
    view_artifact_hash: "",
    created_revision: boundedStateSha256,
  };
  return {
    ...lineage,
    lineage_hash: `candidate:fnv1a32:project_run_lineage:${stableHash(stableCanonicalJson(lineage))}`,
  };
}

function projectExecutionPlanFromPrepared(prepared = {}, projectSourceHash = "") {
  return {
    schema: "seamgrim.workbench.project_execution_plan.v1",
    source_hash: String(projectSourceHash ?? ""),
    frontdoor: "wasm_project_prepare_link_json",
    target: String(prepared?.target ?? ""),
    target_path: String(prepared?.target_path ?? ""),
    project_graph: {
      project_graph_sha256: String(prepared?.project_graph?.project_graph_sha256 ?? ""),
    },
    verified_lock: prepared?.verified_lock
      ? {
          lock_sha256: String(prepared.verified_lock.lock_sha256 ?? ""),
        }
      : null,
    linked_execution_source: String(prepared?.linked_execution_source ?? ""),
    linked_execution_source_sha256: String(prepared?.linked_execution_source_sha256 ?? ""),
    prepare_link_sha256: String(prepared?.prepare_link_sha256 ?? ""),
    execution_mode_decision: requireParsedExecutionModeDecision(
      prepared?.runtime_execution_envelope?.execution_mode_decision,
    ),
    state_hash_formula_change: false,
  };
}

function requireParsedExecutionModeDecision(decision = null) {
  const parsed = decision && typeof decision === "object" ? decision : null;
  const mode = String(parsed?.mode ?? "").trim();
  if (
    !parsed
    || String(parsed.authority ?? "") !== "parsed_program"
    || !["oneshot", "live"].includes(mode)
  ) {
    throw new Error("E_EXECUTION_MODE_DECISION_MISSING: Rust parsed_program 실행 모드 판정이 없습니다");
  }
  return { ...parsed, mode };
}

function recordVerifiedProjectLockTrust(projectSourceHash = "", projectExecutionPlan = null) {
  const lockSha = String(projectExecutionPlan?.verified_lock?.lock_sha256 ?? "").trim();
  if (!lockSha) {
    state.projectExecution.lockTrust = emptyProjectLockTrust();
    return;
  }
  state.projectExecution.lockTrust = {
    schema: "seamgrim.workbench.project_lock_trust.v1",
    verified_source_hash: String(projectSourceHash ?? ""),
    verified_lock_sha256: lockSha,
    local_non_lock_edit_after_verified: false,
  };
  state.projectExecution.lockManuallyEdited = false;
}

async function buildCurrentProjectRunEvidence({
  prepared,
  run,
  frame,
  wasmState,
  vmLifecycle = "updateLogic+reset+runTicks(1)",
} = {}) {
  const outputRows = outputRowsFromWasmState(wasmState);
  const observationRows = observationRowsFromWasmState(wasmState, outputRows);
  const trace = await buildProjectObservationTraceFromVm({
    prepared,
    wasmState,
    outputRows,
    observationRows,
    vmLifecycle,
  });
  const boundedInput = {
    schema: "ddn.local_project_run_summary.bounded_state.v1",
    state_hash: readStateHash(wasmState, ""),
    output_rows: outputRows,
  };
  const boundedSha = await sha256HexUtf8(stableCanonicalJson(boundedInput));
  const boundedStateSha256 = boundedSha
    ? `sha256:${boundedSha}`
    : `candidate:fnv1a32:bounded_state:${stableHash(stableCanonicalJson(boundedInput))}`;
  return {
    schema: "seamgrim.approved_workbench.local_project_run_evidence.v1",
    frontdoor: "wasm_project_prepare_link_json",
    runtime_lifecycle: "workbench_vm_update_reset_tick",
    bounded_state_sha256: boundedStateSha256,
    runtime_state_hash: readStateHash(wasmState, ""),
    summary_sha256: String(prepared?.prepare_link_sha256 ?? ""),
    trace_sha256: trace.trace_sha256,
    run_lineage: buildProjectRunLineageFromCurrentExecution({
      prepared,
      run,
      frame,
      boundedStateSha256,
      vmLifecycle,
    }),
    output_rows: outputRows,
    observation_rows: trace.rows,
    project_observation_trace: trace,
    execution_preparation: {
      schema: "ddn.local_project.execution_preparation.v1",
      source: "workbench_current_file_tree",
      frontdoor: "wasm_project_prepare_link_json",
      prepare_link_sha256: String(prepared?.prepare_link_sha256 ?? ""),
      project_graph_sha256: String(prepared?.project_graph?.project_graph_sha256 ?? ""),
      lock_sha256: String(prepared?.verified_lock?.lock_sha256 ?? ""),
      linked_execution_source_sha256: String(prepared?.linked_execution_source_sha256 ?? ""),
      target: String(prepared?.target ?? ""),
      target_path: String(prepared?.target_path ?? ""),
      state_hash_formula_change: false,
    },
  };
}

function projectDiagnosticFromError(err, fallbackCode = "E_PROJECT_RUN_FAILED") {
  const message = String(err?.message ?? err ?? "");
  try {
    const typed = JSON.parse(message);
    if (typeof typed?.code === "string" && typeof typed?.message === "string") {
      return { ...typed, severity: "error" };
    }
  } catch { /* Older/non-runtime transport errors keep the fallback below. */ }
  const match = message.match(/\b(E_[A-Z0-9_]+)\b/u);
  return {
    code: String(err?.code ?? match?.[1] ?? fallbackCode),
    message: message || fallbackCode,
    severity: "error",
  };
}

function recipeHash() {
  const project = currentProject();
  const sourceHash = currentVirtualProjectSourceHash(project) || `candidate:fnv1a32:${stableHash(activeRuntimeSourceText(project))}`;
  const payload = JSON.stringify({
    project_id: state.projectId,
    source_hash: sourceHash,
    recipe_version: state.recipeVersion,
    setup: state.pendingRecipe ?? {},
  });
  return `candidate:fnv1a32:${stableHash(payload)}`;
}

function buildRunId(prefix = "run") {
  state.runSeq += 1;
  return `${prefix}_${String(state.runSeq).padStart(3, "0")}`;
}

function readMadi(wasmState, fallback = 0) {
  const candidates = [
    wasmState?.tick_id,
    wasmState?.madi,
    wasmState?.tick,
    wasmState?.state?.tick_id,
  ];
  for (const candidate of candidates) {
    const value = Number(candidate);
    if (Number.isFinite(value)) return Math.max(0, Math.trunc(value));
  }
  return fallback;
}

function readStateHash(wasmState, fallback = "-") {
  const value = wasmState?.state_hash ?? wasmState?.stateHash ?? wasmState?.state?.state_hash;
  const text = String(value ?? "").trim();
  return text || fallback;
}

function logicalInputRequired(code, message) {
  return code === "E_LOGICAL_INPUT_PROFILE_REQUIRED" || String(message).includes("E_LOGICAL_INPUT_PROFILE_REQUIRED");
}
let space3RunNotice = null;
function pushDiagnostic(code, message, severity = "warning") {
  if (severity === 'error' && state.executionLifecycle.status === 'failed' && state.executionLifecycle.reason === 'prepare_failed') {
    startFailure = { projectId: state.projectId, source: els.sourceEditor.value, code, message: String(message) };
  }
  if (logicalInputRequired(code, message)) {
    message += "\n이 글은 키나 단추 입력이 필요합니다. 입력 기록에서 쓸 입력을 선택하고 현재 원문으로 다시 시작하세요.";
    const panel = document.querySelector('#logical-input-panel');
    if (panel) {
      panel.open = true;
      const feedback=panel.querySelector('[data-field="feedback"]');
      if (feedback) feedback.textContent=message;
      panel.scrollIntoView({block: "center"});
    }
  }
  state.diagnostics = [
    {
      code,
      message,
      severity,
      at: new Date().toISOString(),
    },
    ...state.diagnostics,
  ].slice(0, 8);
  if (code === 'E_PROJECT_RUNTIME_SPACE3_DURABILITY_UNSUPPORTED' || code === 'E_SPACE3_PREVIEW_READONLY') {
    space3RunNotice = {diagnostic: state.diagnostics[0], projectId: state.projectId,
      sourceHash: currentVirtualProjectSourceHash()};
  }
  renderDiagnostics();
}

function clearDiagnostics() {
  state.diagnostics = [];
  renderDiagnostics();
}

const { canShowSpace3Run, resizeCanvasToDisplaySize, setPrimaryAspect, drawProjectRunEvidence, buildCommittedFrameCanonicalViewPayloads, buildCommittedCanonicalViewHistory, drawPreview } = createCanvasPresentation({ activeFrame, activeRun, activeRunSourceChanged, authoredCompositionHost, buildCanonicalViewPayloadSet, buildCommittedSemanticViewPayload, buildCommittedSpace2dOverlay, committedLogicalSpace2d, currentLogicalPresentation, currentProject, displayedProjectTitle, els, EXECUTION_STATES, extractCanonicalViewAuthorityInputsFromState, localProjectRunEvidenceFromProject, overlayViewInstances, primaryViewInstance, reconcileViewWorkspace, renderAuthoredBogae, renderCommittedSemanticView, renderSpace2dCanvas2d, selectCommittedOutputView, spatialView, stableCanonicalJson, stableHash, stableSemanticJson, state, updateSpatialView, workbenchHostExecutionState, workbenchSpatialPresentationState });

const readSourceAdmissionContext = () => JSON.stringify([state.projectId, state.projectEditGeneration, coCreationEditEpoch, state.activeFilePath]);

const { renderMode, buildViewInstanceSemanticPayload, setViewActionState, renderSideViewInstances, initialDragPoint, renderViewPolicy, selectPrimaryCanvasTarget, renderSemanticObservations, renderRunMetadata, renderPersistenceFeedback, renderDiagnostics } = createViewPresentation({ readInspection:()=>currentRunNoticeMatches()?runNotices:null, activeFrame, activeRun, activeRuntimeSourceText, applyExplorationPreset, applySourceReadinessFixIt, authoredCompositionHost, buildCommittedCanonicalViewHistory, buildCommittedFrameCanonicalViewPayloads, buildCommittedSemanticViewPayload, canShowSpace3Run, currentLogicalPresentation, currentProject, currentVirtualProjectSourceHash, describePersistenceStatus, els, escapeHtml, EXECUTION_STATES, executionStatusLabel, extractObservationOutputRowsFromState, formatNumber, getSourceReadinessCandidate, loadLocalFallbackSnapshot, localProjectRunEvidenceFromProject, overlayViewInstances, primaryViewInstance, pushDiagnostic, reconcileViewWorkspace, renderAll, renderCommittedSemanticView, renderCurrentMadi, resizeCanvasToDisplaySize, selectCommittedOutputView, selectViewTarget, sideViewInstances, sourceReadinessViewOnly, sourceAdmissionPending:()=>state.sourceAnalysisInFlight===readSourceAdmissionContext(), stableHash, state, viewRoleCapabilities, workbenchHostExecutionState });

const { inputSnapshotRequestBinding, inputSnapshotRequestHash, queuedInputBindingValid, makeSnapshot, buildFrame, appendFrame, runtimeStateSignalsDone, runReachedDone, editableProjectSession, renderRunArchiveHistory, openRunArchiveDetail, refreshRunArchives, createServerRunArchive, persistRunCheckpoint, finalizeRunRecord, finalizeActiveRun, finalizeFailedRunArchive } = createWorkbenchRunArchive({ activeRun, activeRuntimeSourceText, appendRunCheckpoint, buildCheckpointPayload, buildRunArchiveDraft, claimRunFinalization, createRunArchive, currentProject, currentVirtualProjectSourceHash, els, finalizeRunArchive, getRunArchive, listRunArchives, localProjectEntryPath, primaryViewInstance, pushDiagnostic, readMadi, readStateHash, readWorkbenchCapabilitySession, stableCanonicalJson, stableHash, state, workbenchSourceProfile });

const { renderPortableExportStatus, renderPortableImportPreview, renderPortableMetadataEditor, triggerPortableDownload, tapeStatus, exportCurrentInputTape, checkInputTapeFile, buildCurrentPortableProjectArtifact, exportPortableProject, previewPortableProjectFile, openPendingPortableProject, updatePortableMetadataDraftFromInputs, updateServerStateFromPayload } = createPortableActions({ activeRun, activeRuntimeSourceText, buildPortableProjectArtifact, buildPortableProjectInput, currentLocalProjectTreePayload, currentPortableMetadata, currentProject, currentVirtualProjectSource, els, gajiIdsFromLocalProjectPayload, hostBridge, localProjectEntryPath, localProjectTreePayloadFromSnapshot, normalizePortableMetadataDraft, normalizePortableTextArray, parsePortableProjectArtifactBytes, portableListFromText, portableProjectDiagnostic, portableProjectFromArtifact, pushDiagnostic, readPortableProjectCatalog, rememberMyWorkProject, rememberPortableProject, renderAll, runtimeBridge, seedImportedProjectExecutionRecord, selectProject, selectUnversionedDocumentProfile, SOURCE_ANALYSIS_PROFILE_IDENTITY, state, workbenchProjectRegistryState, workbenchSourceProfile, writeWorkbenchCapabilitySession });

function blocksReadOnlyFirstFrame() {
  if (!temporaryEditorRun || activeFrame()) return false;
  const panel = workbenchAuthoredPanelAccess.current;
  if (!panel.hasNativeSourceContext() || panel.hasSourceEdits()) return false;
  const options = panel.nativeSourceRunOptions();
  if (!options.nativeSourceFirstRetry
    && (options.nativeSourceNewRun || state.persistenceStatus?.mode !== 'source_only')) return false;
  if (!temporaryEditorRun.hasReadOnlyFirstFrame(panel.getRunProjectArtifact())) return false;
  pushDiagnostic('E_SPACE3_PREVIEW_READONLY',
    '현재 원문의 첫 3D 보기는 읽기 전용입니다. Native 세계 실행을 시작하지 않았습니다. 더보기에서 저장 없이 실행을 선택하세요.',
    'warning');
  renderAll();
  return true;
}

const { clearFailedExecutionOutput, startRun:executeStartRun, commitNextLiveStep, stepForward:executeStepForward, pauseRun, resumeRun, stopRun, backOneMadi, branchFromCursor } = createExecutionController({ activeFrame, activeRun, activeRuntimeSourceText, activeSourceText, alpha2HostPacing, appendFrame, applyExecutionEvent, applyRunRecipeToWasm, assertExecutionGeneration, beginCommittedLiveStep, buildCurrentProjectRunEvidence, buildFrame, buildRunId, cancelLivePump, clearDiagnostics, createServerRunArchive:archiveRunWithComparisonContext, currentProject, currentVirtualProjectSource, els, EXECUTION_EVENTS, EXECUTION_STATES, executionControlPolicy, executionGenerationIsCurrent, executionLifecycleContext, finalizeActiveRun, finalizeFailedRunArchive, finalizeRunRecord, inputSnapshotRequestBinding, livePumpToken, livePumpTokenIsCurrent, localProjectEntryPath, logicalInputRequired, makeSnapshot, markCurrentProjectExecutionStale, openProgressiveDialog, persistRunCheckpoint, prepareCurrentProjectLink, projectDiagnosticFromError, projectExecutionPlanFromPrepared, pushDiagnostic, queuedInputBindingValid, readStateHash, recipeHash, recordVerifiedProjectLockTrust, refreshAuthoritativeSourceReadiness, refreshGeneratedProjectLockForRun, readSourceAdmissionContext, renderSourceAdmission:()=>{renderRunMetadata(currentProject());renderExecutionControls();}, renderAll, requireParsedExecutionModeDecision, resetLivePumpMetricsForRun, runReachedDone, runtimeBridge, scheduleLivePump, sha256HexUtf8, sharedRunSummaryBindingValid, SOURCE_READINESS_DIAGNOSTIC_CODE, sourceReadinessRunOutcome, stableHash, state, stepWithHostStop, virtualProjectSourceHash, workbenchAuthoredPanelAccess, workbenchHostExecutionState, workbenchSourceProfile, blocksReadOnlyFirstFrame });

const { captureRuntimeStorageContext, restoredRuntimeCandidate, saveCurrentRuntimeProject, reopenCurrentRuntimeProject, exportCurrentRuntimeProject } = createRuntimePersistence({ activeFrame, activeRun, activeRunSourceChanged, alpha2HostPacing, buildFrame, buildRunId, commitRuntimeProject, currentProject, currentVirtualProjectSource, drawPreview, EXECUTION_EVENTS, hostBridge, loadRuntimeProject, nativeSourceAvailable, nativeSourceRequest, newRuntimeRevisionHex, projectExecutionPlanFromPrepared, readStateHash, recipeHash, renderAll, runtimeBridge, runtimeStorageRecord, state, syncExecutionLifecycleCompatibility, transitionExecutionLifecycle, virtualProjectSourceHash, workbenchAuthoredPanelAccess, workbenchHostExecutionState, workbenchLogicalPresentationState, workbenchSourceProfile });

const { beginPersistenceOperation, completePersistenceOperation, saveProjectSnapshot, reopenProjectSnapshot, readPersistenceDiagnostic } = createProjectPersistence({ activeRun, appendServerRevision, applyExecutionEvent, applySetupRecipe, authoredCompositionHost, backOneMadi, branchFromCursor, buildProjectSnapshot, buildServerProjectArtifact, cancelLivePump, closeAllSideViews, closeViewInstance, createServerProject, currentProject, describePersistenceStatus, downloadWebProject, editRecoveryGuard, els, EXECUTION_EVENTS, finalizeRunRecord, hydrateProductViewWorkspace, isPortableJ1Tree, loadLocalFallbackSnapshot, nativeSourceAvailable, openProjectFromServerSession, primaryExecutionCommand, pushDiagnostic, readWorkbenchCapabilitySession, recordServerConflict, refreshServerRevisions, rememberMyWorkProject, renderAll, renderPersistenceFeedback: presentation=>{renderPersistenceFeedback(presentation);if(state.persistenceOperation?.phase!=="saving"){try{cleanupShell?.refresh();}catch{/* A presentation refresh cannot change the completed save result. */}}}, renderServerProject, saveCurrentRuntimeProject, saveLocalFallbackSnapshot, selectProjectInputContract: connectProjectInput, setNextAction, sourceStorageErrorMessage, state, stepForward, stopRun, updateServerStateFromPayload, workbenchAuthoredPanelAccess, workbenchLogicalPresentationState });

const { renderFileDrawer, projectDiagnosticFix, renderProjectGraph, renderSource, completionPosition, completionOffset, closeCompletionPopup, renderCompletionPopup, selectCompletion, requestCompletion, renderProjectMeta, renderFirstSteps } = createEditorPresentation({ activeFile, currentProject, displayedProjectTitle, els, escapeHtml, FIRST_STEPS_PROJECTS, localProjectTreePayloadFromSnapshot, runtimeBridge, selectFile, SOURCE_ANALYSIS_PROFILE_IDENTITY, state, workbenchProjectRegistryState, workbenchSourceProfile });

const { closeGajiBundleDialog, openGajiBundleDialog, previewGajiBundle, publishGajiBundle, currentCapabilityIsViewOnly, selectedShelfProfiles, refreshGajiShelf, reportGajiShelfError, previewShelfInstall, applyShelfInstall, removeShelfInstall, startShelfRemix, publishShelfRemix, openGajiShelf, exportSelectedGajiArtifact, importGajiArtifactFile } = createGajiController({ activeFile, applyVirtualProjectSource, currentProject, currentVirtualProjectSource, ddnQuotedText, els, exportLocalGotganArtifact, hostBridge, importLocalGotganArtifact, loadLocalGotganStore, publishToLocalGotgan, pushDiagnostic, refreshProjectGraph, renderAll, runtimeBridge, searchLocalGotgan, state, triggerPortableDownload, workbenchGajiPresentationState, workbenchProjectRegistryState });

workerInitializationUi=mountWorkerInitializationUi({runtimeBridge,
  readContext:()=>JSON.stringify([coCreationEditEpoch,currentProject().id,activeFile().path,
    workbenchSourceProfile(currentProject()),currentProject().authoredArtifact?.authored_identity?.logical_dependency_id??'',
    currentVirtualProjectSource(currentProject())]),
  syncControls:()=>renderExecutionControls(),
  isBusy:()=>Boolean(state.runtimeBusy||state.livePump?.in_flight||state.runtimeStatus==='running'),
});
window.addEventListener('pagehide',()=>workerInitializationUi.dispose(),{once:true});

async function startRun(options) {
  if(state.projectLoadError||state.runtimeBusy||state.sourceAnalysisInFlight)return false;
  if(workerInitializationUi&&!await workerInitializationUi.beforeExplicitRun())return false;
  const model=state.projectControls;
  if(shownSetupControls(currentProject())){
    state.recipeVersion+=1;
    state.pendingRecipe=buildSetupRecipe(model,model.control_values);
  }
  setupMoves={};
  const started=await executeStartRun(options);
  // A started run puts the sliders back to the source values. Show the values it used.
  const kept={...activeRun()?.setup?.values,...setupMoves};
  if(started&&Object.keys(kept).length&&state.projectControls===model&&model.project_id===state.projectId){
    // A slider moved while the run was starting keeps its new value for the next run.
    model.control_values={...model.control_values,...kept};
    movedSetupEpoch=coCreationEditEpoch;
    renderAll();
  }
  return started;
}

let refreshGuideLine = () => {};
function renderAll() {
  // Publish the current editor source before any observer reads strict context.
  const project = currentProject();
  renderSource(project);
  if(worldNamesRow)showWorldNames(worldNamesRow, currentRunNoticeMatches() ? runNotices.line??'' : '');
  refreshGuideLine();
  if (plainTextNotice && (plainTextNotice.project !== project.id || plainTextNotice.source !== els.sourceEditor.value)) clearPlainTextNotice();
  syncLivePastResult();
  pictureValues?.paint();
  refreshOwnedSourceMenu();
  pngProductHost?.contextChanged();
  syncPngSelector();
  temporaryEditorRun?.contextChanged();
  mathWorkbenchProductHost?.observe();
  const hostNotice = document.querySelector('[data-testid="host-stop-notice"]');
  hostNotice.textContent = workbenchHostExecutionState.hostStopNotice;
  hostNotice.hidden = !workbenchHostExecutionState.hostStopNotice;
  if(!project.waterLedger) refreshSourceReadiness(project);
  renderGlobalNav();
  renderProjects();
  renderProjectMeta(project);
  renderFileTabs(project);
  renderFileDrawer(project);
  const proofSource = state.fileTexts.get(activeFile().path);
  const plainFirstCourse = (!globalThis.location?.search || firstCourseProjectId === project.id)
    && !state.capabilitySession?.project_id
    && isBundledFirstCourse(project) && (proofSource === undefined || isOriginalText(activeFile().path));
  // This fixed source has no conditional proof. Any edit still uses shared source analysis.
  if (plainFirstCourse) proofSourceInspection.invalidate();
  else void proofSourceInspection.observe();
  renderMode();
  // Metadata below consumes semanticRenderModel. Derive it from this committed
  // frame before laying out its observations, then repaint at the final size.
  // Both passes display the same frame; neither executes/advances the world.
  drawPreview();
  renderViewPolicy(project);
  renderSemanticObservations(project);
  renderRunMetadata(project);
  renderRunArchiveHistory();
  renderProjectControls();
  showSetupPresentation();
  renderServerProject();
  renderPortableLineage(project);
  renderPortableExportStatus();
  renderPortableImportPreview();
  renderPortableMetadataEditor();
  renderDiagnostics();
  els.root.dataset.projectId = project.id;
  els.root.dataset.singleFile = project.files.length === 1 ? "true" : "false";
  // Authored side docks change the available width. Resize and paint only
  // after their layout and all mode controls have been installed.
  drawPreview();
  // Logical execution owns these labels; ordinary metadata must not overwrite them.
  renderExecutionControls();
  notifySelectedTableHost();
  cleanupShell?.refresh();
  workerInitializationUi?.refresh();
  waterLedger?.refresh();
}

function logicalEditorSourceSnapshot() {
  const project=currentProject(),panel=workbenchAuthoredPanelAccess.current;
  const options=panel.nativeSourceRunOptions();
  let selection=null;try{selection=JSON.parse(options.nativeSourceSelectionJson??'null');}catch{}
  const edited=panel.hasSourceEdits();
  // Clean protected source selections keep Native admission for restore or a new run.
  if(!edited&&(selection?.kind===1
      ||(selection?.kind===0&&options.nativeSourceNewRun&&panel.hasNativeSourceContext())))return null;
  if(!(edited||project.directDdnWork||project.sourceOnlyFreshExecution
      ||(project.nativeAuthoredFiles&&!panel.hasNativeSourceContext())))return null;
  const projectSource=currentVirtualProjectSource(project);
  if(!projectSource?.root_path)return null;
  return {projectId:project.id,documentId:activeFile().path,profile:workbenchSourceProfile(project),projectSource,
    original:project.directDdnArtifactText??(project.authoredArtifact?.source_snapshot?.root_path?JSON.stringify(project.authoredArtifact):null)};
}
function logicalEditorSourceKey(){
  const snapshot=logicalEditorSourceSnapshot();
  if(snapshot)return JSON.stringify(snapshot);
  const project=currentProject(),panel=workbenchAuthoredPanelAccess.current;
  if(project.directDdnWork&&!panel.hasNativeSourceContext()&&!panel.getRunProjectArtifact()
      &&!currentVirtualProjectSource(project)?.root_path){
    return 'direct-ddn:'+JSON.stringify([coCreationEditEpoch,project.id,activeFile().path]);
  }
  return 'null';
}
async function prepareLogicalEditorSource() {
  const captured=logicalEditorSourceSnapshot();if(!captured)return null;
  const key=JSON.stringify(captured),snapshot={root_path:captured.projectSource.root_path,entry_path:captured.projectSource.entry_path,
    files:captured.projectSource.files.map(file=>({path:file.path,text:file.utf8_text}))};
  const operation=captured.original?'update':'create';
  const input=captured.original?{original_json:captured.original,source_snapshot:snapshot}
    :{source_profile:captured.profile,module_name:'',source_snapshot:snapshot};
  const artifact=await runtimeBridge.authoredProjectOperation({operation,text:JSON.stringify(input)});
  if(logicalEditorSourceKey()!==key)throw new Error('E_LOGICAL_INPUT_BINDING_CHANGED: 편집판 준비 중 작품·원문이 바뀌었습니다.');
  return {contextKey:key,authoredProjectJson:artifact};
}

async function selectProjectInputContract(project) {
  if(!project.logicalInput||!workbenchLogicalPresentationState.logicalPanel||!useTransportInput())return;
  const readContract=async name=>{
    const response=await fetch(new URL(`../../samples/${name}`,import.meta.url));
    if(!response.ok)throw new Error(`E_LOGICAL_INPUT_CONTRACT_LOAD: ${name} (${response.status})`);
    return response.text();
  };
  if (['drop','source'].includes(project.logicalInput.trial)) {
    const source = activeSourceText();
    const trial = await dropInput(source);
    if (!trial || currentProject() !== project || activeSourceText() !== source)
      throw new Error('놀이 글이 바뀌었거나 입력사상이 없습니다. 현재 글을 확인하고 다시 실행하세요.');
    await workbenchLogicalPresentationState.logicalPanel.logicalExecution.selectContract({...trial,reveal:false});
    return;
  }
  const [bindingJson,actionsJson]=await Promise.all([readContract(project.logicalInput.binding),readContract(project.logicalInput.actions)]);
  await workbenchLogicalPresentationState.logicalPanel.logicalExecution.selectContract({bindingJson,actionsJson,capacity:project.logicalInput.capacity,reveal:false});
}

// 입력 실행이 "결속 실패"라고만 할 때, 같은 원문을 살펴 엔진이 말하는 까닭과 자리를 얻는다. 새 까닭을 짓지 않는다.
async function projectSourceFailure() {
  const source = currentVirtualProjectSource();
  if (!source) return null;
  try { await prepareCurrentProjectLink(source); return null; }
  catch (error) { return { ...projectEditDiagnostic(error), severity: 'error' }; }
}

// 원문을 열거나 저장하는 일과 입력 실행을 잇는 일은 따로다. 잇지 못해도 글과 저장은 그대로 두고 까닭만 남긴다. ▶가 다시 잇는다.
async function connectProjectInput(project) {
  inputStartFailure = null;
  try { await selectProjectInputContract(project); return true; }
  catch (error) {
    if (state.projectId === project.id) {
      inputAttempt = inputAttemptKey();
      const failure = { project: project.id, message: String(error?.message ?? error) };
      const reason = await projectSourceFailure();
      if (state.projectId === project.id && inputAttempt === inputAttemptKey()) inputStartFailure = { ...failure, reason };
    }
    return false;
  }
}

// 목록이 쥔 옛 글로 열지 못하면 저장소의 가장 새 글로 연다.
async function reopenNewestNativeSource(locator, options) {
  const panel = workbenchAuthoredPanelAccess.current;
  try { return await panel.reopenNativeLocator(locator, options); }
  catch (error) {
    const id = options?.expectedNativeProjectId;
    if (!id || !String(error?.message ?? error).includes('E_NATIVE_SOURCE_SOURCE_CHANGED')) throw error;
    const read = await nativeSourceRequest('open_saved_source', undefined, { project_hex: id });
    if (read?.kind !== 'native_saved_source_open' || read.source?.project_hex !== id || typeof read.source.locator !== 'string') throw error;
    const result = await panel.reopenNativeLocator(read.source.locator, options);
    rememberMyWorkProject({ projectId: id, title: options.title, source: 'native_source', nativeLocator: read.source.locator, logicalInput: options.logicalInput });
    return result;
  }
}

async function selectProject(projectId, { preserveServerSession = false, selectedFilePath = "", deferFirstCourseAnalysis = false, copied = false, openDraft = true } = {}) {
  // Only built-in lesson metadata may open a document. Imported projects do
  // not obtain navigation behavior, and the active execution remains intact.
  const documentLesson = FIRST_STEPS_PROJECTS.find(item => item.id === projectId && item.documentOnly === true);
  if (documentLesson) {
    const target = new URL(documentLesson.course.asset_root + documentLesson.course.student_doc, window.location.href);
    if (target.origin !== window.location.origin) throw new Error("E_COURSE_DOCUMENT_ORIGIN");
    window.open(target.href, "_blank", "noopener");
    return;
  }
  if(projectId!==state.projectId)leaveComposition();
  if(!copied&&workCopies&&projectId!==state.projectId&&!await workCopies.before('open'))return;
  if(projectId!==state.projectId){
    temporaryEditorRun?.retireForContextChange();
    invalidateCoCreation('context');
  }
  state.projectEditGeneration += 1;
  openFailure = null;
  closeProjectEditDialog();
  closeCompletionPopup();
  runtimeBridge.cancelExecution("프로젝트를 바꿔 이전 실행을 중지했습니다.");
  workbenchHostExecutionState.hostStopNotice = "";
  const project = allProjects().find((item) => item.id === projectId) ?? PROJECTS[0];
  const supersededRun = activeRun();
  const inFlightStep = state.livePump.inFlightPromise;
  clearTimeout(state.projectControlsRefreshTimer);
  cancelLivePump("project_switch");
  applyExecutionEvent(EXECUTION_EVENTS.PROJECT_SWITCHED);
  state.runtimeBusy = true;
  renderAll();
  // 편집기의 글은 이 한 자리에서 지킨다: 새 글을 다 읽었으면 그 글을, 다 읽지 못했으면 쓰던 작품으로 되돌아가 그 글을 남긴다.
  const kept = state.fileTexts.size ? { projectId: state.projectId, path: state.activeFilePath } : null;
  let textsLoaded = false;
  try {
    if (workbenchLogicalPresentationState.logicalPanel) await workbenchLogicalPresentationState.logicalPanel.logicalExecution.resetForProject();
    if (inFlightStep) await inFlightStep.catch(() => false);
    try {
      await finalizeRunRecord(supersededRun, "stopped");
    } catch (archiveErr) {
      pushDiagnostic("E_RUN_ARCHIVE_FINALIZE_FAILED", String(archiveErr?.message ?? archiveErr), "error");
    }
    notebookHost?.invalidate();
    const changed = state.projectId !== project.id;
    state.projectId = project.id;
    if (changed) document.dispatchEvent(new CustomEvent('ddn-project-changed'));
    clearDiagnostics();
    state.projectControlsGeneration += 1;
    state.projectControls = emptyProjectControlModel(project.id, "loading");
    state.activeFilePath = project.files.some(file => file.path === selectedFilePath)
      ? selectedFilePath : localProjectEntryPath(project);
    state.fileFilter = "";
    els.fileSearch.value = "";
    state.projectLoadError = "";
    if(project.nativeAuthoredFiles&&await nativeSourceAvailable()) {
      // Reuse the already authored project files verbatim. Do not wrap or
      // rewrite a one-file learner program in JavaScript.
      const declaredSource=localProjectTreePayloadFromSnapshot(project.portableSnapshot ?? {});
      project.files=project.nativeAuthoredFiles;project.nativeSaveOnFirstUse=true;
      project.portableSnapshot={source_profile_identity:workbenchSourceProfile(project),local_package_payload:{
        kind:'seamgrim.local_project_tree.v0',root_path:declaredSource?.root_path ?? 'root.ddn',entry_path:declaredSource?.entry_path ?? 'main.ddn',
        files:project.files.map(file=>({path:file.path,role:file.role}))}};
      state.activeFilePath=project.files.some(file=>file.path===selectedFilePath)
        ?selectedFilePath:localProjectEntryPath(project);
    }
    await loadProjectFiles(project);
    textsLoaded = true;
    state.pendingRecipe = null;
    state.nextInput = null;
    state.selectedRunArchive = null;
    state.runs = [];
    state.activeRunId = "";
    state.cursorIndex = -1;
    state.wasm = null;
    resetProjectExecutionState({ keepImportedRecord: false });
    state.projectExecution.lockManuallyEdited = false;
    const portableControls = project.portableSnapshot?.controls_snapshot;
    state.viewWorkspace = portableControls && typeof portableControls === "object"
      ? hydrateProductViewWorkspace(
          project,
          portableControls.view_workspace,
          portableControls.selected_view ?? portableControls.view_role ?? "",
          "portable_project",
        )
      : createViewWorkspace(project);
    state.persistenceStatus = null;
    state.lastPortableExport = null;
    state.portableMetadataDraft = metadataDraftFromProject(project);
    if (!preserveServerSession) {
      state.capabilitySession = null;
      clearWorkbenchCapabilitySession();
      state.serverProject = emptyServerProjectState();
      state.runArchives = [];
    }
    // The bundled original has no adjustable values. Edits still refresh the control plan.
    const sideAnalysisDeferred = deferFirstCourseAnalysis && isBundledFirstCourse(project)
      && !currentVirtualProjectSource(project)
      && isOriginalText(state.activeFilePath);
    if (sideAnalysisDeferred || project.waterLedger) {
      state.projectControls = emptyProjectControlModel(project.id);
    } else {
      await refreshProjectControls(project);
    }
    await connectProjectInput(project);
  } catch (error) {
    const loadError = String(error?.message ?? error);
    // loadProjectFiles는 다 읽은 뒤에만 글을 바꾸므로 여기서 쓰던 글은 아직 그대로다.
    const goBack = !textsLoaded && kept && allProjects().some(item => item.id === kept.projectId);
    if (goBack) {
      const changed = state.projectId !== kept.projectId;
      state.projectId = kept.projectId;
      state.activeFilePath = kept.path;
      if (changed) document.dispatchEvent(new CustomEvent('ddn-project-changed'));
      openDraft = false;
    } else if (!textsLoaded) state.fileTexts.clear();
    state.projectLoadError = textsLoaded || goBack ? "" : loadError;
    state.runs = [];
    state.activeRunId = "";
    state.cursorIndex = -1;
    state.wasm = null;
    state.projectControls = emptyProjectControlModel(state.projectId, "error");
    if (goBack) {
      await refreshProjectControls(currentProject()).catch(() => {});
      openFailure = { projectId: state.projectId, source: state.fileTexts.get(state.activeFilePath) ?? '', diagnostic: { code: 'E_PROJECT_FILE_LOAD', severity: 'warning', message: loadError } };
    }
    pushDiagnostic("E_PROJECT_FILE_LOAD", loadError, "error");
    if (!cleanupShell && !els.projectVerificationDrawer.open) els.projectVerificationDrawer.showModal();
  } finally {
    state.runtimeBusy = false;
    renderAll();
  }
  if(openDraft) await editRecoveryGuard.reopen();
  if(!project.waterLedger) setTimeout(() => refreshProjectGraph().catch(() => {}), 0);
}

async function createOneFileDdnProject() {
  const draft = readOneFileDraft();
  workbenchProjectRegistryState.customOneFileProject = buildOneFileProject(draft);
  await selectProject(ONE_FILE_DDN_PROJECT_ID);
  const source = state.fileTexts.get("lesson.ddn") ?? defaultOneFileDdnSource();
  writeOneFileDraft(source);
  state.persistenceStatus = {
    schema: "seamgrim.workbench.persistence_status.v1",
    mode: "local_recovery",
    server_saved: false,
    local_saved: true,
    user_label: "새 DDN local recovery 준비",
  };
  pushDiagnostic(
    draft ? "W_ONE_FILE_DDN_RECOVERED" : "W_ONE_FILE_DDN_CREATED",
    draft ? "이 기기의 임시 원문을 복구했습니다." : "새 한 파일 DDN을 만들었습니다.",
  );
  renderAll();
}

function selectFile(path) {
  if(path!==state.activeFilePath)invalidateCoCreation('context');
  closeCompletionPopup();
  state.activeFilePath = path;
  renderAll();
}

document.querySelectorAll("[data-global-entry]").forEach((button) => {
  button.addEventListener("click", () => {
    state.globalEntry = button.dataset.globalEntry;
    if (["first-steps", "official-collection", "my-work"].includes(state.globalEntry)) {
      state.projectFilter = "";
      els.projectSearch.value = "";
      setProjectRailOpen(true);
    }
    renderGlobalNav();
    renderProjects();
    if (state.globalEntry === "my-work") {
      refreshMyWorkIndex().catch((err) => {
        pushDiagnostic("E_MY_WORK_REFRESH_FAILED", String(err?.message ?? err), "error");
        renderAll();
      });
    }
  });
});

els.projectRailToggle?.addEventListener("click", () => {
  setProjectRailOpen(els.root.dataset.projectRailOpen !== "true");
});

for (const [name, offset] of [["previous", -1], ["next", 1]]) {
  document.querySelector(`[data-testid='first-steps-${name}']`)?.addEventListener("click", () => {
    const index = FIRST_STEPS_PROJECTS.findIndex(project => project.id === state.projectId);
    const next = FIRST_STEPS_PROJECTS[index + offset];
    if (index >= 0 && next) void selectProject(next.id);
  });
}

document.querySelectorAll("button[data-mode]").forEach((button) => {
  button.addEventListener("click", () => {
    state.mode = button.dataset.mode;
    els.layout.style.removeProperty("--source-width");
    els.layout.style.removeProperty("--bogae-width");
    document.querySelector("[data-testid='panel-divider']").setAttribute("aria-valuenow", state.mode === "bogae-main" ? "40" : "60");
    renderAll();
  });
});

document.querySelectorAll("[data-view-action]").forEach((button) => {
  button.addEventListener("click", () => {
    const project = currentProject();
    const capabilities = viewRoleCapabilities(project, state.semanticViewPayload, state.semanticRenderModel);
    const action = button.dataset.viewAction;
    if (action === "focus-primary") state.viewWorkspace = focusPrimaryView(state.viewWorkspace);
    if (action === "add-side") state.viewWorkspace = openSideView(state.viewWorkspace, project, capabilities);
    if (action === "toggle-overlay") state.viewWorkspace = toggleOverlayView(state.viewWorkspace, project, capabilities);
    if (action === "open-magnifier") state.viewWorkspace = openMagnifierView(state.viewWorkspace, project, capabilities);
    renderAll();
  });
});

document.querySelector('[data-testid="authored-side-chip"]').addEventListener('click',()=>authoredCompositionHost.toggleSides());
els.canvas?.addEventListener("click", (event) => selectPrimaryCanvasTarget(event));
els.bogaeSourceAccess?.addEventListener("click", () => {
  state.mode = "ddn-main";
  renderAll();
  els.sourceEditor?.focus();
});

els.projectSearch.addEventListener("input", () => {
  state.projectFilter = els.projectSearch.value;
  renderProjects();
  if (state.globalEntry === "my-work") renderMyWork();
});

document.querySelector("[data-testid='new-ddn-project']")?.addEventListener("click", () => {
  els.projectCreateDialog?.showModal();
  els.projectCreateName?.focus();
});

function closeProjectCreateDialog() {
  els.projectCreateDialog?.close();
}

document.querySelector("[data-testid='project-create-close']")?.addEventListener("click", closeProjectCreateDialog);
document.querySelector("[data-testid='project-create-cancel']")?.addEventListener("click", closeProjectCreateDialog);
els.projectCreateForm?.addEventListener("submit", (event) => {
  event.preventDefault();
  const data = new FormData(els.projectCreateForm);
  const name = String(data.get("project-name") ?? "").trim();
  const template = String(data.get("project-template") ?? "physics");
  if (!name) {
    els.projectCreateName?.focus();
    return;
  }
  createNativeProject(name, template)
    .then(closeProjectCreateDialog)
    .catch((err) => {
      pushDiagnostic("E_NATIVE_PROJECT_CREATE_FAILED", String(err?.message ?? err), "error");
      renderAll();
    });
});

els.fileSearch.addEventListener("input", () => {
  state.fileFilter = els.fileSearch.value;
  renderFileDrawer(currentProject());
});

function reportProjectEditError(err) {
  const diagnostic = projectEditDiagnostic(err);
  pushDiagnostic(diagnostic.code || "E_PROJECT_EDIT_FAILED", diagnostic.message || String(err), "error");
  renderAll();
}

document.querySelector("[data-testid='file-add']")?.addEventListener("click", () => {
  const path = globalThis.prompt?.("추가할 DDN 파일 경로", "app/새파일.ddn");
  if (!path) return;
  requestProjectEdit({ kind: "add_file", path, utf8_text: "# 새 DDN 파일\n", role: "ddn_source" }).catch(reportProjectEditError);
});

document.querySelector("[data-testid='module-add']")?.addEventListener("click", () => {
  const path = globalThis.prompt?.("추가할 모듈 경로", "lib/새모듈.ddn");
  if (!path) return;
  const moduleName = globalThis.prompt?.("모듈 이름", path.split("/").at(-1)?.replace(/\.ddn$/u, "") || "새모듈");
  if (!moduleName) return;
  requestProjectEdit({ kind: "add_module", path, module_name: moduleName }).catch(reportProjectEditError);
});
document.querySelector("[data-testid='gaji-bundle-open']")?.addEventListener("click", openGajiBundleDialog);
document.querySelector("[data-testid='gaji-bundle-close']")?.addEventListener("click", closeGajiBundleDialog);
document.querySelector("[data-testid='gaji-bundle-cancel']")?.addEventListener("click", closeGajiBundleDialog);
els.gajiBundleForm?.addEventListener("submit", (event) => {
  event.preventDefault();
  previewGajiBundle().catch((err) => {
    workbenchGajiPresentationState.pendingGajiBundle = null;
    els.gajiBundlePublish.disabled = true;
    els.gajiBundleStatus.textContent = String(err?.message ?? err);
    pushDiagnostic("E_GAJI_EXTRACTION_PLAN", String(err?.message ?? err), "error");
  });
});
els.gajiBundlePublish?.addEventListener("click", () => {
  publishGajiBundle().catch((err) => {
    els.gajiBundleStatus.textContent = String(err?.message ?? err);
    pushDiagnostic("E_GAJI_PUBLISH", String(err?.message ?? err), "error");
    renderAll();
  });
});
document.querySelector("[data-testid='gaji-shelf-open']")?.addEventListener("click", () => {
  const menu = document.querySelector("[data-testid='project-more-menu']");
  if (menu) menu.open = false;
  openGajiShelf().catch(reportGajiShelfError);
});
document.querySelector("[data-testid='gaji-shelf-close']")?.addEventListener("click", () => els.gajiShelfDialog?.close?.());
els.gajiShelfSearch?.addEventListener("input", () => refreshGajiShelf().catch(reportGajiShelfError));
document.querySelectorAll("[data-testid='gaji-profile-filters'] input").forEach((node) => {
  node.addEventListener("change", () => refreshGajiShelf().catch(reportGajiShelfError));
});
connectComparison(document.querySelector('[data-testid="gaji-comparison"]'));
els.gajiInstallAlias?.addEventListener("input", () => {
  if (!workbenchGajiPresentationState.pendingGajiInstall) return;
  const rowButton = document.querySelector(`.gaji-shelf-row[data-gaji-package-sha256="${workbenchGajiPresentationState.pendingGajiInstall.row.package_sha256}"]`);
  previewShelfInstall(workbenchGajiPresentationState.pendingGajiInstall.row, rowButton).catch(reportGajiShelfError);
});
els.gajiInstallApply?.addEventListener("click", () => applyShelfInstall().catch(reportGajiShelfError));
els.gajiInstallRemove?.addEventListener("click", () => removeShelfInstall().catch(reportGajiShelfError));
els.gajiRemixStart?.addEventListener("click", () => {
  try { startShelfRemix(); } catch (err) { reportGajiShelfError(err); }
});
els.gajiRemixPublish?.addEventListener("click", () => publishShelfRemix().catch(reportGajiShelfError));
document.querySelector("[data-testid='gaji-store-export']")?.addEventListener("click", () => {
  try { exportSelectedGajiArtifact(); } catch (err) { reportGajiShelfError(err); }
});
document.querySelector("[data-testid='gaji-store-import']")?.addEventListener("click", () => document.querySelector("[data-testid='gaji-store-import-input']")?.click());
document.querySelector("[data-testid='gaji-store-import-input']")?.addEventListener("change", (event) => {
  importGajiArtifactFile(event.target.files?.[0]).catch(reportGajiShelfError).finally(() => { event.target.value = ""; });
});

els.fileList.addEventListener("click", (event) => {
  const button = event.target?.closest?.("[data-file-action]");
  if (!button) return;
  event.preventDefault();
  event.stopPropagation();
  const path = String(button.dataset.filePath || "");
  const action = String(button.dataset.fileAction || "");
  let operation = null;
  if (action === "rename") {
    const toPath = globalThis.prompt?.("바꿀 파일 경로", path);
    if (toPath && toPath !== path) operation = { kind: "rename_file", from_path: path, to_path: toPath };
  } else if (action === "duplicate") {
    const toPath = globalThis.prompt?.("복제할 파일 경로", path.replace(/\.ddn$/u, "_복사.ddn"));
    if (toPath) operation = { kind: "duplicate_file", from_path: path, to_path: toPath };
  } else if (action === "set_entry") {
    operation = { kind: "set_entry", path };
  } else if (action === "delete") {
    operation = { kind: "delete_file", path };
  }
  if (operation) requestProjectEdit(operation).catch(reportProjectEditError);
});

document.querySelector("[data-testid='project-edit-undo']")?.addEventListener("click", async () => {
  const index = state.projectEditUndo.findIndex((entry) => entry.projectId === state.projectId);
  const previous = state.projectEditUndo[index];
  if (!previous) {
    pushDiagnostic("W_PROJECT_EDIT_UNDO_EMPTY", "되돌릴 구조 변경이 없습니다.");
    renderAll();
    return;
  }
  try { await applyVirtualProjectSource(previous.source, { rememberUndo: false }); }
  catch(error) { reportProjectEditError(error); return; }
  state.projectEditUndo.splice(index, 1);
  pushDiagnostic("W_PROJECT_EDIT_UNDONE", "최근 구조 변경을 되돌렸습니다.");
  renderAll();
});

function closeProjectEditDialog() {
  state.pendingProjectEdit = null;
  els.projectEditDialog?.close();
}
document.querySelector("[data-testid='project-edit-close']")?.addEventListener("click", closeProjectEditDialog);
document.querySelector("[data-testid='project-edit-cancel']")?.addEventListener("click", closeProjectEditDialog);
document.querySelector("[data-testid='project-edit-apply']")?.addEventListener("click", () => {
  applyPendingProjectEdit().catch(reportProjectEditError);
});

// 글판을 알 수 없는 글을 글자 모양으로 판별하지 않는다.
function pastedSourceProfile(text) {
  const header = /^#!([^\r\n]+)(?:\r?\n|$)/u.exec(text)?.[1];
  if (header === '日本語') return japaneseFileProfile;
  if (header === '한국어') return SOURCE_ANALYSIS_PROFILE_IDENTITY;
  return header ? 'unsupported' : null;
}

function handleSourcePaste(event) {
  if (event.defaultPrevented || els.sourceEditor.readOnly) return;
  const source = event.clipboardData?.getData('text/plain') ?? '';
  const profile = pastedSourceProfile(source);
  if (!profile || profile === workbenchSourceProfile(currentProject())) return;
  event.preventDefault();
  if (profile === 'unsupported') {
    tellNotOpened('첫 줄에 적힌 글판(실행 규칙)을 지원하지 않습니다. 지금 원문은 바꾸지 않았습니다.');
    return;
  }
  if (!openStandaloneSource || state.runtimeBusy || temporaryEditorRunning || state.livePump?.in_flight || state.runtimeStatus === 'running') {
    tellNotOpened('지금은 다른 실행 규칙을 쓰는 사본을 열 수 없습니다. 실행이 끝난 뒤 다시 붙여 넣으세요.');
    return;
  }
  const language = profile === japaneseFileProfile ? '일본어' : '한국어';
  if (!window.confirm(language + ' 글입니다. 지금 원문은 그대로 두고 새 작품으로 열까요?')) return;
  const path = '붙여넣은글.또니';
  openStandaloneSource(language + ' 글 사본', {
    profile, root: '', entry: path, files: [{ path, role: 'main', source }],
  }).catch(error => tellNotOpened(String(error?.message ?? error)));
}
els.sourceEditor.addEventListener('paste', handleSourcePaste);

function applyEditorInput(){
  if(state.completionComposing)return;
  const editedPath = activeFile().path;
  const exactEdit = coCreationApplying ? coCreationExactEdit : null;
  if (exactEdit && (exactEdit.projectId !== state.projectId || exactEdit.documentId !== editedPath
      || coCreationDisplayText(exactEdit.source) !== els.sourceEditor.value)) return;
  coCreationExactEdit = null;
  const nextSource = exactEdit ? exactEdit.source : sourceFromTextarea(state.fileTexts.get(editedPath)??'',els.sourceEditor.value);
  // 다중행 붙여넣기가 같은 전체 값을 여러 input 이벤트로 전달해도
  // 실제 변경 한 번만 처리한다. 게시 이력·세계 입력은 바꾸지 않는다.
  if (state.fileTexts.get(editedPath) === nextSource) return;
  invalidateCoCreation();
  state.completionDocumentVersion += 1;
  state.completionGeneration += 1;
  closeCompletionPopup();
  state.fileTexts.set(editedPath, nextSource);
  waterLedger?.refresh();
  if (editedPath === "ddn.lock") {
    state.projectExecution.lockManuallyEdited = true;
    state.projectExecution.lockTrust = emptyProjectLockTrust();
  } else if (state.projectExecution?.lockTrust?.verified_lock_sha256) {
    state.projectExecution.lockTrust = {
      ...state.projectExecution.lockTrust,
      local_non_lock_edit_after_verified: true,
    };
  }
  state.lastPortableExport = null;
  renderPortableExportStatus();
  syncNativeProjectFromState();
  state.projectControlsGeneration += 1;
  state.projectControls = emptyProjectControlModel(state.projectId, "loading");
  state.pendingRecipe = null;
  renderProjectControls();
  if(!currentProject().waterLedger) {
    scheduleProjectControlsRefresh();
    clearTimeout(state.projectGraphRefreshTimer);
    state.projectGraphRefreshTimer = setTimeout(() => refreshProjectGraph().catch(() => {}), 250);
  }
  markCurrentProjectExecutionStale("source_edit");
  if (state.projectExecution?.failure) {
    state.projectExecution.failure = null;
  }
  if (currentProject().id === ONE_FILE_DDN_PROJECT_ID && activeFile().path === "lesson.ddn") {
    writeOneFileDraft(els.sourceEditor.value);
    state.persistenceStatus = {
      schema: "seamgrim.workbench.persistence_status.v1",
      mode: "local_recovery",
      server_saved: false,
      local_saved: true,
      user_label: "새 DDN local recovery 저장됨",
    };
  } else if (workbenchProjectRegistryState.nativeProjects.some((project) => project.id === currentProject().id)) {
    state.persistenceStatus = {
      schema: "seamgrim.workbench.persistence_status.v1",
      mode: "local_recovery",
      server_saved: false,
      local_saved: true,
      user_label: `${currentProject().title} local recovery 저장됨`,
    };
  }
  if(!currentProject().waterLedger) refreshSourceReadiness(currentProject());
  renderProjectMeta(currentProject());
  renderDiagnostics();
  for (const text of activeFrame()?.wasm_state?.promise_alerts ?? []) {
    const line = document.createElement('li');
    line.dataset.severity = 'warning';
    line.textContent = text;
    els.diagnostics.append(line);
  }
  renderSemanticObservations(currentProject());
  renderRunMetadata(currentProject());
  renderExecutionControls();
  if(activeFrame()?.wasm_state?.bogae_projection?.candidates?.[0]?.artifact?.view?.spatial_profile==='space3')
    renderViewPolicy(currentProject());
  drawPreview();
  cleanupShell?.refresh();
  // Suggestions are explicit only; ordinary edits never reopen the popup.
}
els.sourceEditor.addEventListener("input", applyEditorInput);

els.sourceEditor.addEventListener("blur", (event) => {
  // A completion button keeps its pending click. Other controls and project
  // changes invalidate the request as well as the already displayed menu.
  if (!els.completionPopup?.contains(event.relatedTarget)) closeCompletionPopup();
});

let composingDraft;
// An unfinished composition is not an edit. Keep the last confirmed text on the old owner.
function leaveComposition(){
  const draft=composingDraft;
  if(!draft)return;
  composingDraft=null;
  state.completionComposing=false;
  if(draft.project!==state.projectId||draft.path!==state.activeFilePath)return;
  if(els.sourceEditor.value!==draft.text)els.sourceEditor.value=draft.text;
  if(state.fileTexts.get(draft.path)!==draft.text){
    saveEditorDraft();
    applyEditorInput();
  }
}
window.addEventListener('pagehide',leaveComposition,{capture:true});
window.addEventListener('beforeunload',leaveComposition,{capture:true});
document.addEventListener('pointerdown',event=>{
  if(event.target.closest?.('[data-testid="cleanup-title"],[data-testid="cleanup-new"],[data-testid="cleanup-browse"],[data-testid="cleanup-open-work"]'))leaveComposition();
},true);
els.sourceEditor.addEventListener("beforeinput",event=>{
  if(state.completionComposing&&event.inputType==="insertLineBreak"&&event.cancelable)event.preventDefault();
});
els.sourceEditor.addEventListener("compositionstart", () => {
  if(state.fileTexts.get(state.activeFilePath)!==els.sourceEditor.value){
    saveEditorDraft();
    applyEditorInput();
  }
  composingDraft={project:state.projectId,path:state.activeFilePath,text:els.sourceEditor.value};
  state.completionComposing = true;
  closeCompletionPopup();
});
els.sourceEditor.addEventListener("compositionend", () => {
  state.completionComposing = false;
  closeCompletionPopup();
  const draft=composingDraft;
  composingDraft=null;
  if(draft&&draft.project===state.projectId&&draft.path===state.activeFilePath&&draft.text!==els.sourceEditor.value){
    saveEditorDraft();
    applyEditorInput();
  }
});
document.querySelector('[data-testid="completion-request"]')?.addEventListener("click", () => {
  els.sourceEditor.focus();
  requestCompletion();
});
els.sourceEditor.addEventListener("scroll", closeCompletionPopup);
window.addEventListener("resize", closeCompletionPopup);
els.sourceEditor.addEventListener("keydown", (event) => {
  if (event.isComposing || event.keyCode === 229 || state.completionComposing) {
    closeCompletionPopup();
    return;
  }
  if ((event.ctrlKey || event.metaKey) && !event.altKey && event.code === "Space") {
    event.preventDefault();
    requestCompletion();
    return;
  }
  if (event.key === "Escape") {
    if (!els.completionPopup?.hidden) event.preventDefault();
    closeCompletionPopup();
    return;
  }
  if (["Enter", "Tab"].includes(event.key) && !(event.ctrlKey || event.metaKey)) {
    if(completionAcceptsKey(event,!els.completionPopup?.hidden,Boolean(state.completionItems[state.completionSelectedIndex]),state.completionComposing)){event.preventDefault();selectCompletion();return;}
    closeCompletionPopup();
    return;
  }
  if (els.completionPopup?.hidden || !state.completionItems.length) return;
  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    const delta = event.key === "ArrowDown" ? 1 : -1;
    state.completionSelectedIndex = (state.completionSelectedIndex + delta + state.completionItems.length)
      % state.completionItems.length;
    renderCompletionPopup();
  } else if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
    event.preventDefault();
    selectCompletion();
  } else if (["ArrowLeft", "ArrowRight", "Home", "End", "PageUp", "PageDown"].includes(event.key)) {
    closeCompletionPopup();
  }
});

document.querySelector("[data-testid='spatial-fit']")?.addEventListener("click", () => {
  fitSpatialHistory(spatialView);
  drawPreview();
});
document.querySelector("[data-testid='spatial-reset']")?.addEventListener("click", () => {
  resetSpatialRange(spatialView);
  drawPreview();
});
document.querySelector("[data-testid='spatial-trail']").addEventListener("click", (event) => {
  workbenchSpatialPresentationState.showSpatialTrail = !workbenchSpatialPresentationState.showSpatialTrail;
  event.currentTarget.setAttribute("aria-pressed", String(workbenchSpatialPresentationState.showSpatialTrail));
  drawPreview();
});

stageNavigation=installStageNavigation({canvas:els.canvas,resetButton:document.querySelector('[data-testid="cleanup-reset-view"]'),view:spatialView,draw:()=>drawPreview()});
const panelDivider = document.querySelector("[data-testid='panel-divider']");
const panelLayout = panelDivider.parentElement;
function setSourcePanelWidth(percent) {
  const width = Math.max(25, Math.min(75, percent));
  panelLayout.style.setProperty("--source-width", `${width}fr`);
  panelLayout.style.setProperty("--bogae-width", `${100 - width}fr`);
  panelDivider.setAttribute("aria-valuenow", String(Math.round(width)));
  els.ratioLabel.textContent = `원문 ${Math.round(width)} / 보개 ${Math.round(100 - width)}`;
  drawPreview();
}
panelDivider.addEventListener("pointerdown", (event) => {
  if (event.button !== 0) return;
  event.preventDefault();
  panelDivider.setPointerCapture(event.pointerId);
});
panelDivider.addEventListener("pointermove", (event) => {
  if (!panelDivider.hasPointerCapture(event.pointerId)) return;
  const rect = panelLayout.getBoundingClientRect();
  if (rect.width > 0) setSourcePanelWidth(100 * (event.clientX - rect.left) / rect.width);
});
panelDivider.addEventListener("pointerup", (event) => {
  if (panelDivider.hasPointerCapture(event.pointerId)) panelDivider.releasePointerCapture(event.pointerId);
});
panelDivider.addEventListener("keydown", (event) => {
  if (!["ArrowLeft", "ArrowRight", "Home"].includes(event.key)) return;
  event.preventDefault();
  const current = 100 * panelLayout.querySelector(".source-panel").getBoundingClientRect().width
    / panelLayout.getBoundingClientRect().width;
  setSourcePanelWidth(event.key === "Home" ? (state.mode === "bogae-main" ? 40 : 60)
    : current + (event.key === "ArrowRight" ? 5 : -5));
});
window.addEventListener("resize", () => drawPreview());
// Side docks and wrapped controls can resize the canvas without a window
// resize. Repaint the committed frame at the settled display dimensions;
// never advance the world or rerun source in response to layout changes.
let bogaeCanvasResizeFrame = null;
const bogaeCanvasResizeObserver = new ResizeObserver(() => {
  if (bogaeCanvasResizeFrame !== null) return;
  // Wait until the observer delivery is over before changing canvas layout.
  bogaeCanvasResizeFrame = requestAnimationFrame(() => {
    bogaeCanvasResizeFrame = null;
    const rect = els.canvas.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const width = Math.max(1, Math.floor(rect.width));
    const height = Math.max(1, Math.floor(rect.height));
    if (els.canvas.width !== width || els.canvas.height !== height) drawPreview();
  });
});
bogaeCanvasResizeObserver.observe(els.canvas);

loadNativeProjectCatalog();
loadPortableProjectCatalog();
state.capabilitySession = captureWorkbenchCapabilitySession() ?? readWorkbenchCapabilitySession();
const directFirstCourse = !state.capabilitySession?.project_id && firstCourseProjectId
  && FIRST_STEPS_PROJECTS.some(project => project.id === firstCourseProjectId
    && isBundledFirstCourse(project) && !currentVirtualProjectSource(project));
performance.mark('seamgrim:initial-project-start');
await selectProject(directFirstCourse ? firstCourseProjectId : state.projectId, {
  openDraft: !directFirstCourse && !location.search,
  preserveServerSession: Boolean(state.capabilitySession?.project_id),
  deferFirstCourseAnalysis: (!globalThis.location?.search || directFirstCourse) && !state.capabilitySession?.project_id,
});
performance.mark('seamgrim:initial-project-ready');
try {
  await openProjectFromServerSession();
} catch (err) {
  pushDiagnostic(err?.payload?.code ?? "E_PROJECT_SERVER_OPEN", err?.message ?? "서버 프로젝트 열기 실패", "error");
  renderAll();
}

async function refreshProjectGraph() {
  const source = currentVirtualProjectSource();
  if (!source) {
    state.projectGraph = null;
    renderProjectGraph();
    return null;
  }
  try {
    const graph = await runtimeBridge.projectGraph(source);
    const symbols = await runtimeBridge.projectSymbols(source);
    state.projectGraph = {
      graph,
      symbols,
      lockStatus: source.files.some((file) => file.path === "ddn.lock") ? "있음/실행 시 검증" : "없음",
      error: null,
    };
  } catch (err) {
    state.projectGraph = { graph: null, symbols: null, lockStatus: "확인 실패", error: projectEditDiagnostic(err) };
  }
  renderProjectGraph();
  return state.projectGraph;
}

async function prepareCurrentProjectLink(projectSource) {
  return runtimeBridge.prepareProjectLink(projectSource, "", true, true);
}

function projectEditDiagnostic(err) {
  const text = String(err?.message ?? err ?? "project edit 실패");
  const start = text.indexOf("{");
  if (start >= 0) {
    try { return JSON.parse(text.slice(start)); } catch (_) { /* use fallback */ }
  }
  return { code: "E_PROJECT_EDIT_FAILED", message: text };
}

function requireProjectEditContext(context) {
  if (context.projectId !== state.projectId || context.generation !== state.projectEditGeneration
      || context.sourceJson !== JSON.stringify(currentVirtualProjectSource())) {
    throw new Error("E_PROJECT_EDIT_SOURCE_CONFLICT: 작품이나 원문이 바뀌어 구조 변경을 취소했습니다");
  }
}

async function requestProjectEdit(operation) {
  const source = currentVirtualProjectSource();
  if (!source || !workbenchProjectRegistryState.nativeProjects.some((item) => item.id === state.projectId)) {
    throw new Error("네이티브 로컬 프로젝트에서만 구조를 편집할 수 있습니다");
  }
  const context = {
    projectId: state.projectId,
    generation: ++state.projectEditGeneration,
    sourceJson: JSON.stringify(source),
  };
  closeProjectEditDialog();
  const beforeHash = await runtimeBridge.projectSourceSha256(source);
  requireProjectEditContext(context);
  const plan = await runtimeBridge.planProjectEdit({
    schema: "ddn.local_project_edit_plan.v1",
    source,
    operation,
    expected_source_sha256: beforeHash,
  });
  requireProjectEditContext(context);
  state.pendingProjectEdit = { ...context, plan };
  els.projectEditSummary.textContent = `${plan.operation} · 파일 ${plan.affected_files?.length ?? 0}개 · 참조 ${plan.affected_references?.length ?? 0}개 · lock ${plan.lock_stale ? "stale→적용 시 갱신" : "유지"}`;
  els.projectEditPreview.textContent = (plan.patches ?? []).map((patch) => (
    `${patch.path} [${patch.reason}]\n- ${patch.before || "(없음)"}\n+ ${patch.after || "(삭제)"}`
  )).join("\n\n") || "변경 patch 없음";
  els.projectEditDialog?.showModal();
  document.querySelector("[data-testid='project-edit-apply']")?.focus();
  return plan;
}

async function applyVirtualProjectSource(source, { rememberUndo = true } = {}) {
  if(workCopies){
    // 묻거나 남기는 동안 원문이 바뀌었으면, 앞서 세운 계획으로 덮지 않는다.
    const planned=()=>JSON.stringify([state.projectId,state.projectEditGeneration,[...state.fileTexts]]),before=planned();
    if(!await workCopies.before('change'))throw new Error(uiMessage('copies.stopped'));
    if(planned()!==before)throw new Error(uiMessage('copies.changed'));
  }
  invalidateCoCreation();
  const currentProjectValue=currentProject();
  const authored=Boolean(currentProjectValue.authoredArtifact?.source_snapshot?.root_path);
  const context={projectId:state.projectId,generation:state.projectEditGeneration,sourceJson:JSON.stringify(currentVirtualProjectSource())};
  if(authored) {
    const { prepareAuthoredGajiDraft } = await import('./authored_gaji_draft.js');
    requireProjectEditContext(context);
    source=await prepareAuthoredGajiDraft({artifact:currentProjectValue.authoredArtifact,source,bridge:runtimeBridge,
      assertCurrent:()=>requireProjectEditContext(context)});
    requireProjectEditContext(context);
  }
  const projects=authored?workbenchProjectRegistryState.receivedPortableProjects:workbenchProjectRegistryState.nativeProjects;
  const index=projects.findIndex(item=>item.id===state.projectId);
  if(index<0)throw new Error("현재 편집할 프로젝트를 찾지 못했습니다");
  if (rememberUndo) {
    state.projectEditUndo = [{ projectId: state.projectId, source: currentVirtualProjectSource() }, ...state.projectEditUndo].slice(0, 10);
  }
  state.projectEditGeneration += 1;
  closeProjectEditDialog();
  const current = projects[index];
  const files = source.files.map((file) => ({ path: file.path, role: file.role, fallback: file.utf8_text }));
  const updated = {
    ...current,
    files,
    portableSnapshot: {
      ...current.portableSnapshot,
      local_package_payload: {
        ...current.portableSnapshot.local_package_payload,
        root_path: source.root_path,
        entry_path: source.entry_path,
        files: source.files,
      },
    },
  };
  projects[index] = updated;
  state.fileTexts = new Map(source.files.map((file) => [file.path, file.utf8_text]));
  if (!source.files.some((file) => file.path === state.activeFilePath)) state.activeFilePath = source.entry_path;
  if(!authored)writeNativeProjectCatalog();
  state.lastPortableExport = null;
  state.pendingRecipe = null;
  state.nextInput = null;
  state.selectedRunArchive = null;
  state.projectControlsGeneration += 1;
  state.projectControls = emptyProjectControlModel(state.projectId, "loading");
  if(authored) {
    state.completionDocumentVersion+=1;state.completionGeneration+=1;closeCompletionPopup();
    markCurrentProjectExecutionStale("source_edit");proofSourceInspection.invalidate();
    refreshSourceReadiness(currentProject());
  }else resetProjectExecutionState({ keepImportedRecord: false });
  state.persistenceStatus = {
    schema: "seamgrim.workbench.persistence_status.v1",
    mode: "local_recovery",
    server_saved: false,
    local_saved: !authored,
    user_label: authored?"가지 변경을 적용했습니다. 원문을 저장한 뒤 새 실행을 시작하세요.":"프로젝트 구조 변경 local recovery 저장됨",
  };
  renderAll();
  scheduleProjectControlsRefresh();
  refreshProjectGraph().catch(() => {});
}

async function applyPendingProjectEdit() {
  const pending = state.pendingProjectEdit;
  const plan = pending?.plan;
  if (!plan?.atomic_apply) throw new Error("원자 적용 가능한 계획이 아닙니다");
  requireProjectEditContext(pending);
  const currentHash = await runtimeBridge.projectSourceSha256(currentVirtualProjectSource());
  requireProjectEditContext(pending);
  if (currentHash !== plan.before_source_sha256) {
    throw new Error("E_PROJECT_EDIT_SOURCE_CONFLICT: 미리보기 뒤 원문이 바뀌어 적용을 취소했습니다");
  }
  let sourceToApply = plan.project_source;
  if (plan.lock_stale && sourceToApply.files.some((file) => file.path === "ddn.lock")) {
    const sourceWithoutLock = {
      ...sourceToApply,
      files: sourceToApply.files.filter((file) => file.path !== "ddn.lock"),
    };
    const lockText = `${(await runtimeBridge.projectGajiLock(sourceWithoutLock)).trimEnd()}\n`;
    sourceToApply = {
      ...sourceToApply,
      files: sourceToApply.files.map((file) => file.path === "ddn.lock"
        ? { path: "ddn.lock", role: "lock", utf8_text: lockText }
        : file),
    };
  }
  requireProjectEditContext(pending);
  if (state.pendingProjectEdit !== pending) {
    throw new Error("E_PROJECT_EDIT_SOURCE_CONFLICT: 구조 변경 미리보기가 바뀌어 적용을 취소했습니다");
  }
  await applyVirtualProjectSource(sourceToApply);
  state.pendingProjectEdit = null;
  els.projectEditDialog?.close();
  pushDiagnostic("W_PROJECT_EDIT_APPLIED", "검토한 구조 변경을 원자적으로 적용했습니다.");
  renderAll();
}

async function refreshGeneratedProjectLockForRun(projectSource) {
  if (!projectSource || state.projectExecution?.lockManuallyEdited) return projectSource;
  const files = Array.isArray(projectSource.files) ? projectSource.files : [];
  const lockIndex = files.findIndex((file) => String(file?.path ?? "") === "ddn.lock");
  if (lockIndex < 0) return projectSource;
  const lockTrust = state.projectExecution?.lockTrust ?? emptyProjectLockTrust();
  if (!lockTrust.local_non_lock_edit_after_verified || !lockTrust.verified_lock_sha256) {
    return projectSource;
  }
  const currentLockText = String(files[lockIndex]?.utf8_text ?? "");
  if (!currentLockText.includes(String(lockTrust.verified_lock_sha256))) {
    return projectSource;
  }
  const sourceWithoutLock = {
    ...projectSource,
    files: files.filter((file) => String(file?.path ?? "") !== "ddn.lock"),
  };
  const lockPayload = await runtimeBridge.projectGajiLock(sourceWithoutLock, { allowMissing: true });
  if (lockPayload === null) return projectSource;
  const lockText = `${lockPayload.trimEnd()}\n`;
  const nextFiles = files.map((file, index) => index === lockIndex
    ? {
        path: "ddn.lock",
        role: "lock",
        utf8_text: lockText,
      }
    : file);
  state.fileTexts.set("ddn.lock", lockText);
  state.projectExecution.lockTrust = emptyProjectLockTrust();
  return {
    ...projectSource,
    files: nextFiles,
  };
}

function renderExplorationPresets(project) {
  const panel=document.querySelector('[data-testid="exploration-presets"]');
  const spec=project.exploration;
  panel.hidden=!spec;
  if(!spec)return;
  const initialSource=activeRuntimeSourceText(project);
  const buttons=panel.querySelector('[data-testid="exploration-preset-buttons"]');
  if(buttons.dataset.projectId!==project.id) {
    buttons.replaceChildren();buttons.dataset.projectId=project.id;
    for(const preset of spec.presets) {
      const button=document.createElement('button');button.type='button';button.textContent=preset.label;
      button.addEventListener('click',()=>{
        if(els.sourceEditor.readOnly)return;
        try{
          const source=applyExplorationPreset(els.sourceEditor.value,spec.parameters,preset.values);
          els.sourceEditor.value=source;els.sourceEditor.dispatchEvent(new Event('input',{bubbles:true}));
          pushDiagnostic('W_EXPLORATION_SOURCE_EDIT','상황의 초기값을 원문에 반영했습니다. ▶로 다시 계산하세요.');
        }catch(error){pushDiagnostic('E_EXPLORATION_PRESET',String(error.message),'error');renderAll();}
      });
      buttons.append(button);
    }
    // Initial-condition authoring only (A3-P5). Sliding edits the visible
    // source; it does not advance a madi or inject a hidden live event.
    for (const [name,rule] of Object.entries(spec.parameters)) {
      if(rule.hidden)continue;
      const label=document.createElement('label');label.style.cssText='display:inline-flex;align-items:center;gap:4px;margin:4px 8px 4px 0';
      const value=document.createElement('output'), slider=document.createElement('input');slider.type='range';
      slider.min=String(rule.min);slider.max=String(rule.max);slider.step=String(rule.integer?1:(rule.step ?? 0.001));
      slider.dataset.explorationParameter=name;slider.setAttribute('aria-label',`${name} 초기값`);
      const escaped=name.replace(/[.*+?^${}()|[\]\\]/g,'\\$&');
      const match=new RegExp(`^${escaped}\\s*:=\\s*(-?[0-9]+(?:\\.[0-9]+)?)\\s*\\.`,'m').exec(initialSource);
      slider.value=match?.[1] ?? String(rule.min);value.textContent=slider.value;
      slider.addEventListener('input',()=>{
        if(els.sourceEditor.readOnly)return;
        try {
          const source=applyExplorationPreset(els.sourceEditor.value,spec.parameters,{[name]:Number(slider.value)});
          value.textContent=slider.value;els.sourceEditor.value=source;
          els.sourceEditor.dispatchEvent(new Event('input',{bubbles:true}));
        } catch(error){pushDiagnostic('E_EXPLORATION_PRESET',String(error.message),'error');renderAll();}
      });
      label.append(document.createTextNode(name),slider,value);buttons.append(label);
    }
  }
  for(const button of buttons.querySelectorAll('button'))button.disabled=els.sourceEditor.readOnly;
  for(const slider of buttons.querySelectorAll('input')) {
    slider.disabled=els.sourceEditor.readOnly;
    const name=slider.dataset.explorationParameter;
    const escaped=name.replace(/[.*+?^${}()|[\]\\]/g,'\\$&');
    const match=new RegExp(`^${escaped}\\s*:=\\s*(-?[0-9]+(?:\\.[0-9]+)?)\\s*\\.`,'m').exec(initialSource);
    if(match && document.activeElement!==slider) {
      slider.value=match[1];
      slider.nextElementSibling.textContent=slider.value;
    }
  }
  panel.querySelector('p').textContent=spec.guide;
}

function applySetupRecipe() {
  const model = state.projectControls;
  if (model?.project_id !== state.projectId || !Array.isArray(model.controls) || !model.controls.length) {
    pushDiagnostic("E_SETUP_CONTROL_UNAVAILABLE", "현재 프로젝트가 선언한 매김 조절이 없습니다.", "error");
    renderAll();
    return null;
  }
  const values = { ...model.control_values };
  for (const input of els.setupControlList?.querySelectorAll?.("input[data-control-name]") ?? []) {
    const value = Number(input.value);
    if (Number.isFinite(value)) values[String(input.dataset.controlName)] = value;
  }
  const recipe = buildSetupRecipe(model, values);
  if (!recipe) return null;
  state.recipeVersion += 1;
  state.projectControls.control_values = { ...recipe.values };
  state.pendingRecipe = recipe;
  pushDiagnostic("W_SETUP_NEW_RECIPE", "저장한 조절값은 다음 실행부터 적용됩니다.");
  renderAll();
  return recipe;
}

function setNextAction(actionId) {
  const action = actionById(state.projectControls, actionId);
  if (!action || state.projectControls?.project_id !== state.projectId) return null;
  const input = action.input_snapshot;
  const binding = inputSnapshotRequestBinding();
  state.actionSeq += 1;
  state.nextInput = {
    input_id: `input_${String(state.actionSeq).padStart(6, "0")}`,
    project_id: state.projectId,
    action_id: action.action_id,
    action_map_hash: String(state.projectControls.action_map?.action_map_hash ?? ""),
    intent: input.intent,
    keys: input.keys,
    lastKey: input.last_key,
    px: input.pointer_x,
    py: input.pointer_y,
    dt: input.dt,
    dtText: input.dt_text,
    ...binding,
    input_binding_hash: inputSnapshotRequestHash(binding),
  };
  renderAll();
  return state.nextInput;
}

document.addEventListener("keydown", (event) => {
  if (event.altKey || event.ctrlKey || event.metaKey || event.repeat) return;
  const target = event.target;
  if (!(target instanceof Element) || !target.closest("#canvas-bogae, [data-testid='action-controls']")) return;
  const action = state.projectControls?.actions?.find((candidate) => candidate.input_snapshot?.last_key === event.key);
  if (!action) return;
  event.preventDefault();
  setNextAction(action.action_id);
});

async function applyRunRecipeToWasm(wasm, recipe = null) {
  const controls = Array.isArray(recipe?.controls) ? recipe.controls : [];
  for (const control of controls) {
    await wasm.setParam({ key: control.name, value: control.value });
  }
  return controls.length;
}

function attemptOverwriteActiveRun() {
  pushDiagnostic("E_RUN_IMMUTABLE_OVERWRITE_REJECTED", "기존 run record는 덮어쓸 수 없습니다.", "error");
  return false;
}

function attemptReuseRunId(runId = state.activeRunId) {
  const exists = state.runs.some((run) => run.run_id === runId);
  if (exists) {
    pushDiagnostic("E_RUN_ID_REUSE_REJECTED", "같은 run id는 다시 쓸 수 없습니다.", "error");
    return false;
  }
  return true;
}

function attemptMutateParentHash() {
  const run = activeRun();
  if (run?.parent_run_id) {
    pushDiagnostic("E_PARENT_HASH_MUTATION_REJECTED", "parent state_hash는 branch 생성 뒤 바꿀 수 없습니다.", "error");
    return false;
  }
  pushDiagnostic("W_PARENT_HASH_MUTATION_NO_PARENT", "parent가 없는 run입니다.");
  return false;
}

function buildProjectSnapshot() {
  const project = currentProject();
  const payload = {
    schema: "seamgrim.approved_workbench.project_snapshot.v1",
    project_id: project.id,
    source_profile_identity: workbenchSourceProfile(project),
    active_file_path: state.activeFilePath,
    mode: state.mode,
    view_role: legacySelectedView(state.viewWorkspace),
    view_workspace: serializeViewWorkspace(state.viewWorkspace),
    recipe_version: state.recipeVersion,
    files: project.files.map((file) => ({
      path: file.path,
      role: file.role,
      text: state.fileTexts.get(file.path) ?? "",
    })),
    virtual_project_source_hash: currentVirtualProjectSourceHash(project),
    project_execution: {
      current_state: state.projectExecution?.current?.state ?? "",
      current_source_hash: state.projectExecution?.current?.source_hash ?? "",
      previous_success_source_hash: state.projectExecution?.previousSuccess?.source_hash ?? "",
      failure_source_hash: state.projectExecution?.failure?.source_hash ?? "",
      imported_record_source_hash: state.projectExecution?.importedRecord?.source_hash ?? "",
    },
    runs: state.runs.map((run) => ({
      run_id: run.run_id,
      parent_run_id: run.parent_run_id,
      parent_madi: run.parent_madi,
      parent_state_hash: run.parent_state_hash,
      frame_count: run.frames.length,
      latest_state_hash: run.frames.at(-1)?.state_hash ?? "",
      recipe_hash: run.recipe_hash,
      source_hash: run.source_hash,
    })),
  };
  const canonical = stableCanonicalJson(payload);
  return {
    ...payload,
    canonical_hash: `candidate:fnv1a32:${stableHash(canonical)}`,
  };
}

function hydrateProductViewWorkspace(project, snapshot, legacySelection, sourceLabel) {
  const result = hydrateViewWorkspaceWithMigration(project, snapshot, legacySelection);
  if (result.migration) {
    pushDiagnostic(
      result.migration.code,
      `${result.migration.message} (${sourceLabel})`,
    );
  }
  return result.workspace;
}

function workbenchProjectFiles(project = currentProject()) {
  return project.files.map((file) => ({
    path: file.path,
    role: file.role,
    text: state.fileTexts.get(file.path) ?? "",
  }));
}

async function sha256HexUtf8(text = "") {
  const subtle = globalThis?.crypto?.subtle;
  if (!subtle || typeof subtle.digest !== "function") return "";
  const digest = await subtle.digest("SHA-256", new TextEncoder().encode(String(text ?? "")));
  return Array.from(new Uint8Array(digest))
    .map((byte) => byte.toString(16).padStart(2, "0"))
    .join("");
}

async function currentLocalProjectTreePayload(project = currentProject()) {
  const payload = localProjectTreePayloadFromSnapshot(project.portableSnapshot ?? {});
  if (!payload) return null;
  const files = [];
  for (const file of Array.isArray(payload.files) ? payload.files : []) {
    const pathValue = String(file?.path ?? "").trim();
    if (!pathValue) continue;
    const text = String(state.fileTexts.get(pathValue) ?? file?.utf8_text ?? file?.text ?? "");
    files.push({
      ...file,
      path: pathValue,
      role: String(file?.role ?? "ddn_source").trim() || "ddn_source",
      utf8_text: text,
      byte_length: new TextEncoder().encode(text).length,
      sha256: await sha256HexUtf8(text),
    });
  }
  const evidence = localProjectRunEvidenceFromProject(project);
  if (evidence) {
    const projectGraphSha256 = String(evidence.execution_preparation?.project_graph_sha256 || payload.project_graph_sha256 || "");
    const lockSha256 = String(evidence.execution_preparation?.lock_sha256 || evidence.run_lineage?.lock_hash || payload.lock_sha256 || "");
    return {
      ...payload,
      files,
      project_graph_sha256: projectGraphSha256,
      lock_sha256: lockSha256,
      bounded_state_sha256: evidence.bounded_state_sha256,
      runtime_state_hash: evidence.runtime_state_hash,
      summary_sha256: evidence.summary_sha256,
      output_rows: evidence.output_rows,
      project_observation_trace: evidence.project_observation_trace ?? {
        schema: "ddn.local_project.observation_trace.v1",
        trace_sha256: evidence.trace_sha256,
        rows: evidence.observation_rows,
      },
      execution_preparation: evidence.execution_preparation,
      run_lineage: evidence.run_lineage,
      frontdoor: evidence.frontdoor,
      state_hash_formula_change: false,
    };
  }
  return {
    ...payload,
    files,
  };
}

function currentProjectControlSnapshot() {
  const model = state.projectControls?.project_id === state.projectId
    ? state.projectControls
    : emptyProjectControlModel(state.projectId);
  return {
    authoring_plan_hash: String(model.authoring_plan_hash ?? ""),
    authoring_source: String(model.source ?? ""),
    controls: (Array.isArray(model.controls) ? model.controls : []).map((control) => ({
      name: control.name,
      value: Number(model.control_values?.[control.name] ?? control.value),
    })),
    action_map: model.action_map
      ? {
          schema: model.action_map.schema,
          project_id: model.action_map.project_id,
          actions: model.action_map.actions.map((action) => ({
            action_id: action.action_id,
            label: action.label,
            glyph: action.glyph,
            input_snapshot: { ...action.input_snapshot },
          })),
        }
      : null,
  };
}

async function buildServerProjectArtifact() {
  const project = currentProject();
  const metadata = currentPortableMetadata(project);
  const localProjectTreePayload = await currentLocalProjectTreePayload(project);
  return buildWorkbenchProjectArtifact({
    projectId: project.id,
    projectName: metadata.title || project.title,
    files: workbenchProjectFiles(project),
    controlsSnapshot: {
      selected_view: legacySelectedView(state.viewWorkspace),
      view_workspace: serializeViewWorkspace(state.viewWorkspace),
      run_mode: state.mode,
      recipe_version: state.recipeVersion,
      ...currentProjectControlSnapshot(),
    },
    localPackagePayload: localProjectTreePayload ?? project.portableSnapshot?.local_package_payload ?? null,
    lineage: currentPortableLineage(project),
    metadata,
    sourceProfileIdentity: workbenchSourceProfile(project),
  });
}

const selectedBookPages=new Set();
function buildPortableProjectInput(project = currentProject()) {
  const metadata = currentPortableMetadata(project);
  const sourceText = activeSourceText();
  if (selectedBookPages.has(project.id)) {
    if(project.files.length!==1 || currentVirtualProjectSource(project)?.root_path)
      throw Error('선택한 쪽이 참조하는 파일과 시작 경로를 확인해 주세요.');
    const visible=sourceText.replace(/"(?:\\.|[^"\\])*"|\/\/[^\n]*|\/\*[\s\S]*?\*\//gu,' ');
    if(/(?:얽음|가져오기|가지만|파일읽기|자료파일|그림파일|잠금|ddn\.lock)/u.test(visible))
      throw Error('이 쪽에 필요한 파일이나 가지를 확인하지 못했습니다. 원문과 참조 파일을 함께 열어 주세요.');
    const model=currentProjectControlSnapshot();
    return {
      projectName:project.title, ddnText:sourceText, sourceLessonId:'custom',
      metadata:{title:project.title,source_profile_identity:workbenchSourceProfile(project)},
      controlsSnapshot:{selected_view:legacySelectedView(state.viewWorkspace),run_mode:state.mode,
        controls:model.controls,view_authoring:{primary_view:project.primaryView,view_grade:project.viewGrade}},
    };
  }
  return {
    projectName: metadata.title || project.title,
    ddnText: sourceText,
    lessonPlanText: String(project.lessonPlanText ?? project.portableSnapshot?.lesson_plan_text ?? ""),
    sourceLessonId: project.id === ONE_FILE_DDN_PROJECT_ID ? "custom" : project.id,
    controlsSnapshot: {
      selected_view: legacySelectedView(state.viewWorkspace),
      view_workspace: serializeViewWorkspace(state.viewWorkspace),
      run_mode: state.mode,
      recipe_version: state.recipeVersion,
      ...currentProjectControlSnapshot(),
      view_authoring: {
        primary_view: project.primaryView,
        view_grade: project.viewGrade,
      },
    },
    localPackagePayload: project.portableSnapshot?.local_package_payload ?? null,
    curriculumInquiryArtifact: project.portableSnapshot?.curriculum_inquiry_artifact ?? null,
    curriculumArtifactBundle: project.portableSnapshot?.curriculum_artifact_bundle ?? null,
    curriculumModelComparison: project.portableSnapshot?.curriculum_model_comparison ?? null,
    curriculumSemanticScene: project.portableSnapshot?.curriculum_semantic_scene ?? null,
    lineage: {
      ...(project.portableSnapshot?.lineage ?? {}),
      ...currentPortableLineage(project),
    },
    metadata,
  };
}

function applyProjectSnapshot(snapshot = {}) {
  const sourceLessonId = String(snapshot.source_lesson_id ?? "").trim();
  const localProjectPayload = localProjectTreePayloadFromSnapshot(snapshot);
  const known = allProjects().find((project) => project.id === sourceLessonId);
  let project = known ?? currentProject();
  if (!localProjectPayload) {
    // A saved document cannot borrow the built-in lesson's version merely
    // because its source_lesson_id happens to name that lesson.
    project = portableProjectFromArtifact({ project_snapshot: snapshot }, {
      catalogId: `server_document_${sourceLessonId || "custom"}`,
    });
    workbenchProjectRegistryState.receivedPortableProjects = [project, ...workbenchProjectRegistryState.receivedPortableProjects.filter((row) => row.id !== project.id)];
  }
  if (localProjectPayload) {
    const hashSource = String(snapshot.project_graph_sha256 ?? localProjectPayload.project_graph_sha256 ?? sourceLessonId ?? "").trim() || "server";
    const hashPrefix = hashSource.slice(0, 12) || "server";
    project = {
      id: sourceLessonId && sourceLessonId !== "custom" ? sourceLessonId : `server_local_project_${hashPrefix}`,
      title: String(snapshot.project_name ?? "저장된 로컬 프로젝트"),
      kind: "저장된 로컬 프로젝트",
      summary: "서버 snapshot에서 복원한 여러 파일 DDN 프로젝트입니다.",
      tags: ["저장", "로컬 프로젝트"],
      primaryView: known?.primaryView ?? "line",
      viewGrade: "portable-verified",
      viewPolicy: known?.viewPolicy ?? {
        primary: "복원된 DDN 보개",
        side: "복원된 관찰값",
        overlay: "복원된 보기 후보",
        magnifier: "복원된 보기 확대",
      },
      portableMetadata: snapshot.metadata ?? {},
      portableSnapshot: snapshot,
      portableArtifact: null,
      files: filesFromLocalProjectPayload(localProjectPayload, snapshot),
    };
    workbenchProjectRegistryState.receivedPortableProjects = [
      project,
      ...workbenchProjectRegistryState.receivedPortableProjects.filter((row) => row.id !== project.id),
    ];
  }
  const supersededRun = activeRun();
  cancelLivePump("project_snapshot_replaced");
  applyExecutionEvent(EXECUTION_EVENTS.PROJECT_SWITCHED);
  state.runtimeBusy = false;
  state.runs = [];
  state.activeRunId = "";
  state.cursorIndex = -1;
  state.wasm = null;
  finalizeRunRecord(supersededRun, "stopped").catch((archiveErr) => {
    pushDiagnostic("E_RUN_ARCHIVE_FINALIZE_FAILED", String(archiveErr?.message ?? archiveErr), "error");
  });
  notebookHost?.invalidate();
  state.projectId = project.id;
  state.activeFilePath = localProjectPayload
    ? String(localProjectPayload.entry_path ?? project.files[0]?.path ?? "lesson.ddn")
    : "lesson.ddn";
  state.fileTexts.clear();
  for (const file of project.files) {
    state.fileTexts.set(
      file.path,
      localProjectPayload
        ? String(file.fallback ?? "")
        : file.path === "lesson.ddn"
          ? String(snapshot.ddn_text ?? "")
          : String(file.fallback ?? ""),
    );
  }
  state.loadedFileTexts = new Map(state.fileTexts);
  state.mode = ["ddn-main", "bogae-main", "bogae-full"].includes(snapshot.controls_snapshot?.run_mode)
    ? snapshot.controls_snapshot.run_mode
    : "ddn-main";
  state.viewWorkspace = hydrateProductViewWorkspace(
    project,
    snapshot.controls_snapshot?.view_workspace,
    snapshot.controls_snapshot?.selected_view ?? snapshot.controls_snapshot?.view_role ?? "",
    "project_snapshot",
  );
  state.pendingRecipe = null;
  state.nextInput = null;
  state.projectControlsGeneration += 1;
  state.projectControls = emptyProjectControlModel(project.id, "loading");
  scheduleProjectControlsRefresh();
  resetProjectExecutionState({ keepImportedRecord: false });
  seedImportedProjectExecutionRecord(project);
}

async function refreshServerRevisions(isCurrent = () => true) {
  const session = state.capabilitySession ?? readWorkbenchCapabilitySession();
  const projectId = state.serverProject.projectId || session?.project_id || "";
  const capability = session?.capability || state.serverProject.editCapability || state.serverProject.viewCapability || "";
  if (!projectId || !capability) {
    state.serverProject.revisions = [];
    renderServerProject();
    return [];
  }
  const payload = await listServerRevisions({ projectId, capability });
  if (!isCurrent()) return [];
  state.serverProject.revisions = Array.isArray(payload.revisions) ? payload.revisions : [];
  state.serverProject.role = String(payload.capability_role ?? state.serverProject.role ?? "");
  renderServerProject();
  return state.serverProject.revisions;
}

async function recordServerConflict(err, artifact, isCurrent = () => true) {
  const session = state.capabilitySession ?? readWorkbenchCapabilitySession();
  const projectId = state.serverProject.projectId || session?.project_id || "";
  let head = null;
  if (projectId && session?.capability) {
    try {
      head = await openServerProject({ projectId, capability: session.capability });
      if (!isCurrent()) return null;
      updateServerStateFromPayload(head, {
        editCapability: session.role === "edit" ? session.capability : "",
        viewCapability: session.role === "view" ? session.capability : "",
      });
      await refreshServerRevisions(isCurrent);
    } catch (_) {
      // The original conflict diagnostic remains the user-facing result.
    }
  }
  if (!isCurrent()) return null;
  state.serverProject.conflict = {
    schema: "seamgrim.workbench.project_conflict.v1",
    message: err?.message || "다른 창에서 먼저 저장되었습니다.",
    serverRevisionId: String(head?.head_revision_id ?? state.serverProject.headRevisionId ?? ""),
    serverContentSha256: String(head?.content_sha256 ?? state.serverProject.contentSha256 ?? ""),
    localParentRevisionId: String(state.persistenceStatus?.revision_id ?? state.serverProject.headRevisionId ?? ""),
    localPackageJson: stableCanonicalJson(artifact),
  };
  state.persistenceStatus = {
    schema: "seamgrim.workbench.persistence_status.v1",
    mode: "server_conflict",
    server_saved: false,
    local_saved: false,
    revision_id: state.serverProject.headRevisionId,
    user_label: "다른 창에서 먼저 저장됨",
  };
  els.saveStatus.textContent = "다른 창에서 먼저 저장됨";
  pushDiagnostic(err?.payload?.code ?? "E_PROJECT_REVISION_CONFLICT", state.serverProject.conflict.message, "error");
  renderAll();
  return state.serverProject.conflict;
}

async function restoreProjectRevision(sourceRevisionId = "") {
  const session = state.capabilitySession ?? readWorkbenchCapabilitySession();
  const projectId = state.serverProject.projectId || session?.project_id || "";
  if (!projectId || !session?.capability || session.role !== "edit") {
    pushDiagnostic("E_PROJECT_RESTORE_PERMISSION", "편집 권한이 있어야 저장한 판을 복원할 수 있습니다.", "error");
    return null;
  }
  const payload = await restoreServerRevision({
    projectId,
    capability: session.capability,
    sourceRevisionId,
    expectedParentRevisionId: state.serverProject.headRevisionId,
  });
  updateServerStateFromPayload(payload, { editCapability: session.capability });
  state.serverProject.conflict = null;
  if (payload.project_snapshot) {
    applyProjectSnapshot(payload.project_snapshot);
  }
  state.persistenceStatus = {
    schema: "seamgrim.workbench.persistence_status.v1",
    mode: "server_restore",
    server_saved: true,
    local_saved: false,
    revision_id: state.serverProject.headRevisionId,
    user_label: `복원됨 ${state.serverProject.headRevisionId}`,
  };
  els.saveStatus.textContent = `복원됨 ${state.serverProject.headRevisionId}`;
  await refreshServerRevisions();
  pushDiagnostic("W_PROJECT_REVISION_RESTORED", `${sourceRevisionId} 새 revision으로 복원 완료`);
  renderAll();
  return payload;
}

async function cloneCurrentServerProject() {
  const session = state.capabilitySession ?? readWorkbenchCapabilitySession();
  const projectId = state.serverProject.projectId || session?.project_id || "";
  if (!projectId || !session?.capability) {
    pushDiagnostic("E_PROJECT_CLONE_NO_CAPABILITY", "복제할 서버 프로젝트 권한이 없습니다.", "error");
    return null;
  }
  const payload = await cloneServerProject({
    projectId,
    capability: session.capability,
    title: `${currentProject().title} 복제본`,
  });
  updateServerStateFromPayload(payload, {
    editCapability: payload.edit_capability,
    viewCapability: payload.view_capability,
  });
  state.serverProject.conflict = null;
  state.runArchives = [];
  if (payload.project_snapshot) {
    applyProjectSnapshot(payload.project_snapshot);
  }
  state.persistenceStatus = {
    schema: "seamgrim.workbench.persistence_status.v1",
    mode: "server_project",
    server_saved: true,
    local_saved: false,
    revision_id: state.serverProject.headRevisionId,
    user_label: `복제본 저장 ${state.serverProject.headRevisionId}`,
  };
  els.saveStatus.textContent = describePersistenceStatus(state.persistenceStatus);
  renderAll();
  await refreshServerRevisions();
  await refreshRunArchives();
  pushDiagnostic("W_PROJECT_CLONED", `복제본 ${state.serverProject.projectId} 생성 완료`);
  renderAll();
  return payload;
}

async function cloneCurrentPortableProject() {
  const source = currentProject();
  if (!source.portableArtifact?.content_sha256) {
    pushDiagnostic("E_PORTABLE_CLONE_NO_ORIGIN", "복제할 받은 프로젝트가 없습니다.", "error");
    return null;
  }
  const hashPrefix = String(source.portableArtifact.content_sha256).slice(0, 12);
  const cloneId = `portable_${hashPrefix}_clone_${String(Date.now()).slice(-6)}`;
  const snapshot = {
    ...(source.portableSnapshot ?? {}),
    lineage: {
      ...(source.portableSnapshot?.lineage ?? {}),
      origin_kind: "portable_clone",
      origin_content_sha256: source.portableArtifact.content_sha256,
    },
  };
  const clone = {
    ...source,
    id: cloneId,
    title: `${source.title} 내 버전`,
    kind: "내 작업",
    tags: Array.from(new Set([...(source.tags ?? []), "내 작업", "리믹스"])),
    portableSnapshot: snapshot,
    portableMetadata: {
      ...(source.portableMetadata ?? {}),
      title: `${source.title} 내 버전`,
      origin_hash_prefix: hashPrefix,
      trust_badge: "local_remix",
    },
  };
  workbenchProjectRegistryState.receivedPortableProjects = [clone, ...workbenchProjectRegistryState.receivedPortableProjects];
  await selectProject(clone.id);
  seedImportedProjectExecutionRecord(clone);
  state.persistenceStatus = {
    schema: "seamgrim.workbench.persistence_status.v1",
    mode: "portable_local_clone",
    server_saved: false,
    local_saved: true,
    user_label: `받은 프로젝트 내 버전 ${hashPrefix}`,
  };
  pushDiagnostic("W_PORTABLE_PROJECT_CLONED", "받은 프로젝트의 내 버전을 만들었습니다.");
  renderAll();
  return clone;
}

async function openProjectFromServerSession() {
  const session = state.capabilitySession ?? readWorkbenchCapabilitySession();
  if (!session?.project_id || !session?.capability) return null;
  if (!/^sgp_[A-Za-z0-9]{12,24}$/.test(session.project_id)) return null;
  const payload = await openServerProject({
    projectId: session.project_id,
    capability: session.capability,
  });
  updateServerStateFromPayload(payload, {
    editCapability: session.role === "edit" ? session.capability : "",
    viewCapability: session.role === "view" ? session.capability : "",
  });
  if (payload.project_snapshot) {
    applyProjectSnapshot(payload.project_snapshot);
  }
  state.persistenceStatus = {
    schema: "seamgrim.workbench.persistence_status.v1",
    mode: "server_project",
    server_saved: true,
    local_saved: false,
    revision_id: state.serverProject.headRevisionId,
    user_label: `서버 프로젝트 다시 열림 ${state.serverProject.headRevisionId}`,
  };
  els.saveStatus.textContent = describePersistenceStatus(state.persistenceStatus);
  await refreshServerRevisions();
  await refreshRunArchives();
  pushDiagnostic("W_PROJECT_SERVER_OPENED", `server project ${state.serverProject.projectId} 다시 열림`);
  renderAll();
  return payload;
}

function openProgressiveDialog(dialog) {
  const menu = document.querySelector("[data-testid='project-more-menu']");
  // 누른 단추는 더보기가 닫히면 사라진다. 창을 닫을 때 돌아올 자리로 더보기를 남긴다.
  if (menu?.open && menu.contains(document.activeElement)) menu.querySelector('summary')?.focus();
  if (menu) menu.open = false;
  if (dialog && !dialog.open) dialog.showModal();
}

document.querySelector("[data-testid='project-storage-open']")?.addEventListener("click", () => openProgressiveDialog(els.projectStorageDrawer));

document.querySelector("[data-testid='authored-project-open']")?.addEventListener("click", () => {
  // The opener is hidden when More closes. Let the modal restore visible focus.
  document.querySelector('[data-testid="project-more-menu"] > summary')?.focus();
  openProgressiveDialog(document.querySelector('[data-testid="authored-project-drawer"]'));
});
document.querySelector('[data-authored-close]')?.addEventListener('click',()=>{
  const dialog=document.querySelector('[data-testid="authored-project-drawer"]');
  if(workbenchLogicalPresentationState.logicalPanel?.logicalExecution.status().started)workbenchLogicalPresentationState.logicalPanel.logicalExecution.closeViewDialog(dialog);
  else dialog.close();
});
const authoredProjectPanel = installAuthoredProjectPanel({
  onAdmittedModelSelectionChanged:()=>temporaryEditorRun?.contextChanged(),
  root:document.querySelector('[data-testid="authored-project-drawer"]'),bridge:runtimeBridge,host:hostBridge,
  saveRuntime:saveCurrentRuntimeProject,
  reopenRuntime:reopenCurrentRuntimeProject,
  ownsLogicalSource:()=>Boolean(workbenchLogicalPresentationState.logicalPanel?.logicalExecution.ownsCurrentSource()),
  exportRuntime:exportCurrentRuntimeProject,
  saveProject:saveProjectSnapshot,
  reopenProject:reopenProjectSnapshot,
  // 저장본이 그사이 다른 창에서 바뀌었으면 덮어 보이지 않고 묻기만 한다.
  onActionSettled:async()=>{
    if(!authoredDraftDue)return;
    authoredDraftDue=false;
    await editRecoveryGuard.reopen({strict:true});
    void keepBrowserOnlySave().catch(()=>{});
  },
  onSourceReopened:()=>{
    const message='저장 원문을 다시 열었습니다.';
    state.persistenceStatus={schema:'seamgrim.workbench.persistence_status.v1',mode:'source_only',
      server_saved:false,local_saved:true,user_label:message};
    renderPersistenceFeedback({phase:'source_reopened',original:message});
    refreshOwnedSourceMenu();
  },
  capture:()=>({
    selected_project:state.projectId,
    source_profile:workbenchSourceProfile(currentProject()),
    source_snapshot:{entry_path:localProjectEntryPath(currentProject()),files:currentProject().files.map(file=>({path:file.path,text:state.fileTexts.get(file.path)??''})),
      ...((currentProject().authoredArtifact?.source_snapshot.root_path ?? localProjectTreePayloadFromSnapshot(currentProject().portableSnapshot ?? {})?.root_path)
        ? {root_path:currentProject().authoredArtifact?.source_snapshot.root_path ?? localProjectTreePayloadFromSnapshot(currentProject().portableSnapshot ?? {}).root_path}:{}),
    },
  }),
  apply:async (artifact,projectContext={})=>{
    for (const changed of projectMathSourceListeners) changed();
    const id=`authored_${artifact.authored_identity.logical_dependency_id}`;
    // Display context only. The admitted artifact remains the sole source of
    // authored identity, source bytes and registration; never infer them here.
    const savedTitle=readMyWorkIndex().find(row=>row.project_id===artifact.authored_identity.logical_dependency_id)?.title;
    const previous=workbenchProjectRegistryState.receivedPortableProjects.find(row=>row.id===id);
    const title=[projectContext.title,savedTitle,previous?.title].find(value=>typeof value==='string'&&value.trim())??'명시 작품';
    const snapshot=artifact.source_snapshot;
    let files;
    if(snapshot.root_path) {
      // Read the same Rust-owned role projection used by saved-source admission.
      // This JSON supplies no execution or storage permit; those gates still run.
      const context=()=>JSON.stringify([state.projectId,state.projectEditGeneration,
        state.sourceAnalysisGeneration,state.completionGeneration,state.activeFilePath,workbenchSourceProfile(currentProject())]);
      const expectedContext=context();
      const projected=JSON.parse(await runtimeBridge.authoredProjectOperation({
        operation:'source_project',text:JSON.stringify(artifact),
      }));
      if(context()!==expectedContext)throw new Error('E_PROJECT_EDIT_SOURCE_CONFLICT: 작품이나 원문이 바뀌어 구조 변경을 취소했습니다');
      if(projected.schema!=='ddn.virtual_project_source.v1'||projected.root_path!==snapshot.root_path
        ||projected.entry_path!==snapshot.entry_path||!Array.isArray(projected.files)
        ||projected.files.length!==snapshot.files.length
        ||!projected.files.every((file,index)=>file.path===snapshot.files[index].path
          &&file.utf8_text===snapshot.files[index].text&&typeof file.role==='string'&&file.role.length>0)) {
        throw new Error('E_PROJECT_RUNTIME_SOURCE_SUPPLY: 원자료와 파일 역할 공급이 다릅니다');
      }
      files=projected.files.map(file=>({path:file.path,role:file.role,fallback:file.utf8_text}));
    }else files=snapshot.files.map(file=>({path:file.path,role:'main',fallback:file.text}));
    const project={id,title,kind:'내 작업',summary:'고유 번호가 있는 작품입니다. 등록한 보개짜임은 저장된 번호를 사용해 실행합니다.',tags:['내 작업'],primaryView:'line',viewGrade:'output-only',viewPolicy:{primary:'원문 결과',side:'',overlay:'',magnifier:''},sourceProfileIdentity:artifact.source_profile,files,authoredArtifact:artifact,sourceOnlyFreshExecution:projectContext.sourceOnlyFreshExecution===true};
    // A saved edit of the same work keeps its input contract, like its title.
    const logicalInput=projectContext.logicalInput??previous?.logicalInput;
    if(logicalInput) {project.logicalInput={...logicalInput};}
    if(snapshot.root_path) project.portableSnapshot={source_profile_identity:artifact.source_profile,local_package_payload:{kind:'seamgrim.local_project_tree.v0',root_path:snapshot.root_path,entry_path:snapshot.entry_path,files:files.map(file=>({path:file.path,role:file.role,utf8_text:file.fallback}))}};
    workbenchProjectRegistryState.receivedPortableProjects=[project,...workbenchProjectRegistryState.receivedPortableProjects.filter(row=>row.id!==id)];
    // An acknowledged update of this same work must not navigate from the
    // edited source to the start file. A different work still opens its entry.
    const selectedFilePath = state.projectId === id ? state.activeFilePath : "";
    // 패널이 저장본을 견주는 동안 쓰던 글을 먼저 넣으면 원문이 바뀐 것으로 보고 멈춘다. 견준 뒤 onActionSettled에서 넣는다.
    authoredDraftDue = true;
    await selectProject(id, { selectedFilePath, openDraft: false });
    // A restored source owns a fresh check context even when its bytes match.
    proofSourceInspection.invalidate();
    document.querySelector('[data-testid="bogae-entry"]').value='';
    // Derive expected state from admitted bytes, never from the mutable editor
    // after selectProject's awaits. The panel verifies before publishing.
    return {selected_project:id,source_profile:artifact.source_profile,source_snapshot:artifact.source_snapshot};
  },
});
document.querySelector("[data-testid='first-steps-close']")?.addEventListener("click", () => {
  const guide = document.querySelector("[data-testid='first-steps-guide']");
  if (guide) guide.open = false;
  document.querySelector("[data-testid='first-steps-open']")?.focus();
});
document.addEventListener("keydown", (event) => {
  const guide = document.querySelector("[data-testid='first-steps-guide']");
  if (event.key === "Escape" && guide?.open) {
    guide.open = false;
    document.querySelector("[data-testid='first-steps-open']")?.focus();
  }
});
document.querySelector("[data-testid='project-history-open']")?.addEventListener("click", () => {
  openProgressiveDialog(els.projectHistoryDrawer);
  refreshRunArchives().catch((err) => {
    pushDiagnostic("E_RUN_ARCHIVE_LIST_FAILED", String(err?.message ?? err), "error");
  });
});
document.querySelector("[data-testid='project-verification-open']")?.addEventListener("click", () => openProgressiveDialog(els.projectVerificationDrawer));
document.querySelector("[data-testid='portable-project-settings']")?.addEventListener("click", () => openProgressiveDialog(els.portableDialog));
document.querySelector("[data-testid='project-name-edit']")?.addEventListener("click", () => {
  document.querySelector("[data-testid='cleanup-title-menu']").open = false;
  renderPortableMetadataEditor();
  openProgressiveDialog(els.portableDialog);
  els.portableMetaTitle.focus();
});
document.querySelector("[data-testid='project-storage-close']")?.addEventListener("click", () => els.projectStorageDrawer?.close());
document.querySelector("[data-testid='project-history-close']")?.addEventListener("click", () => els.projectHistoryDrawer?.close());
document.querySelector("[data-testid='project-verification-close']")?.addEventListener("click", () => els.projectVerificationDrawer?.close());
document.querySelector("[data-testid='portable-project-dialog-close']")?.addEventListener("click", () => els.portableDialog?.close());
els.runArchiveList?.addEventListener("click", (event) => {
  const button = event.target?.closest?.("button[data-server-run-id]");
  if (!button) return;
  openRunArchiveDetail(String(button.dataset.serverRunId)).catch((err) => {
    pushDiagnostic("E_RUN_ARCHIVE_OPEN_FAILED", String(err?.message ?? err), "error");
  });
});
document.querySelector("[data-testid='project-save']")?.addEventListener("click", () => {
  if (state.persistenceOperation?.phase === "saving") return;
  saveProjectSnapshot({allowBrowserDownload:true}).catch(() => renderAll());
});
document.addEventListener("click", (event) => {
  const target = event.target?.nodeType === Node.TEXT_NODE ? event.target.parentElement : event.target;
  if (!target?.closest?.("[data-testid='portable-project-export']")) return;
  event.preventDefault();
  exportPortableProject().catch(() => renderAll());
});
document.querySelector("[data-testid='portable-project-export-confirm']")?.addEventListener("click", () => {
  exportPortableProject().catch(() => renderAll());
});
els.portableImport?.addEventListener("click", () => {
  els.portableImportInput?.click();
});
const sourceFileInput=document.querySelector('[data-testid="source-file-input"]');
const japaneseFileProfile = 'v1-core-v25-ja-base-r1';
let sourceFileProfile = SOURCE_ANALYSIS_PROFILE_IDENTITY;
document.addEventListener('ddn-water-file-failed', event => { pushDiagnostic('E_SOURCE_FILE_OPEN', event.detail, 'error'); renderAll(); tellNotOpened(event.detail); });
mountOpenAnyFile({
  opener: document.querySelector('[data-testid="source-file-open"]'),
  openSource: (language, hand) => {
    sourceFileProfile = language === 'ja' ? japaneseFileProfile : SOURCE_ANALYSIS_PROFILE_IDENTITY;
    hand(sourceFileInput);
  },
  openMany: () => { ddnWorkOpen.open(); return document.querySelector('[data-testid="ddn-work-open"] [data-work="input"]'); },
  openShelfFile: async file => {
    const row = await importShelfFile(file);
    await openStandaloneSource(row.name, row.snapshot, id => rememberShelfRow(id, row));
  },
  openCopyFile: file => workCopies.openFile(file),
  waterInput: () => document.querySelector('[data-water-file-input="reopen"]'),
  projectInput: els.portableImportInput,
  fail: error => {
    const text = error.copyCode ? uiMessage('copies.fileBroken') : String(error?.message ?? error);
    pushDiagnostic('E_SOURCE_FILE_OPEN', text, 'error'); renderAll(); tellNotOpened(text);
  },
});
function downloadCurrentSource() {
  const c=coCreationAdapter.read();
  const name=c.documentId.split(/[\\/]/u).at(-1);
  if(!/\.(ddn|또니)$/iu.test(name))throw Error('현재 DDN 파일의 이름을 확인하세요.');
  const filename=sourceDownloadName(c.documentId);
  const url=URL.createObjectURL(new Blob([sourceForDownload(c.source)],{type:'text/plain;charset=utf-8'})),a=document.createElement('a');
  a.href=url;a.download=filename;document.body.append(a);a.click();a.remove();
  setTimeout(()=>URL.revokeObjectURL(url),1000);
  return filename;
}
async function downloadWebProject(isCurrent){
  if(!isCurrent())throw Error('E_PROJECT_SAVE_CONTEXT_CHANGED');
  if(currentProject().files.length===1)return downloadCurrentSource();
  const result=await buildCurrentPortableProjectArtifact();
  if(!isCurrent())throw Error('E_PROJECT_SAVE_CONTEXT_CHANGED');
  triggerPortableDownload({jsonText:result.file.json_text,filename:result.file.filename});
  return result.file.filename;
}
document.querySelector('[data-testid="source-file-save"]').onclick=()=>{
  const notice=document.querySelector('[data-testid="source-file-save-status"]');
  try {
    downloadCurrentSource();
    notice.textContent=currentProject().directDdnWork?'원문 파일 하나를 내려받아요. 다른 원문과 실행 결과·진행 상태는 담지 않아요. 브라우저에서 완료를 확인해 주세요.':'원문 파일을 내려받아요. 실행 결과·진행 상태는 담지 않아요. 브라우저에서 완료를 확인해 주세요.';
  }catch(error){notice.textContent=String(error.message??error);}
};
let sourceFileRequest=0;
let openingSourceVisibility=null;
sourceFileInput?.addEventListener('change',async()=>{
  const file=sourceFileInput.files?.[0];if(!file)return;
  const profile=sourceFileProfile;
  sourceFileProfile=SOURCE_ANALYSIS_PROFILE_IDENTITY;
  const request=++sourceFileRequest;
  const editor=els.sourceEditor;
  // Keep the previous text intact for stale checks, but do not show it during the switch.
  openingSourceVisibility ??= editor.style.visibility;
  editor.style.visibility='hidden';
  const prior={project:state.projectId,generation:state.sourceAnalysisGeneration,text:els.sourceEditor.value};
  try{
    const opened=await readDdnSourceFile(file);
    const drop = profile === SOURCE_ANALYSIS_PROFILE_IDENTITY ? await dropInput(opened.source) : null;
    if(request!==sourceFileRequest || state.projectId!==prior.project
      || state.sourceAnalysisGeneration!==prior.generation || els.sourceEditor.value!==prior.text)
      throw new Error('E_SOURCE_FILE_STALE: 파일을 읽는 동안 원문이 바뀌었습니다. 다시 여세요.');
    // This ID is an in-memory UI locator, never a permanent authored identity.
    const id=`opened_v25_source_${Date.now().toString(36)}_${request}`;
    const project={...buildOneFileProject(opened.source),id,title:opened.name,
      kind:(profile===japaneseFileProfile?'일본어 J1':'한국어 v25')+' 한 파일',
      nativeStandaloneSource:true,nativeSaveOnFirstUse:true,directDdnWork:true,sourceOnlyFreshExecution:true,
      summary:'파일을 열었습니다. 실행을 누르면 시작합니다.',standaloneFileNotice:true,
      sourceProfileIdentity:profile,
      files:[{path:opened.name,role:'main',fallback:opened.source}]};
    if (drop) project.logicalInput = drop;
    workbenchProjectRegistryState.receivedPortableProjects=[project,...workbenchProjectRegistryState.receivedPortableProjects.filter(row=>row.id!==id)];
    await selectProject(id);
    const anchor=document.querySelector('[data-testid="cleanup-source-notice"]');
    const still=()=>request===sourceFileRequest&&state.projectId===id&&editor.value===opened.source;
    const clear=()=>anchor.parentElement.querySelector('[data-legacy-upgrade]')?.remove();
    clear();
    if(profile===SOURCE_ANALYSIS_PROFILE_IDENTITY)await offerUpgrade({
      anchor,lang:document.documentElement.dataset.displayLocale??'ko',pages:[{글:opened.source}],still,oldEdition:opened.madeWith==="v1.12.0",
      open:async ([page],status)=>{
        clear();
        await openStandaloneSource(status+' · '+opened.name,{profile,root:'',entry:opened.name,files:[{path:opened.name,role:'main',source:page.글}]});
      }
    });
    if(still()){
      editor.addEventListener('input',clear,{once:true});
      const hint=versionHint(opened.madeWith,document.documentElement.dataset.displayLocale??'ko');
      if(hint){
        editor.dataset.completionNotice=hint;
        document.dispatchEvent(new CustomEvent('ddn-completion-notice'));
      }
    }
  }catch(error){
    const diagnostic=projectDiagnosticFromError(error,'E_SOURCE_FILE_OPEN');
    pushDiagnostic(diagnostic.code,diagnostic.message,'error');renderAll();
  }finally{
    if(request===sourceFileRequest){
      editor.style.visibility=openingSourceVisibility;
      openingSourceVisibility=null;
      sourceFileInput.value='';
    }
  }
});
const ddnWorkOpen=installDdnWorkOpen({bridge:runtimeBridge,
  readContext:()=>coCreationAdapter.read(),
  apply:async(projected,expected,opened)=>{
    if(JSON.stringify(coCreationAdapter.read())!==expected)throw Error('작품·원문이 바뀌어 열기를 취소했습니다.');
    const id=`opened_v25_work_${Date.now().toString(36)}_${++sourceFileRequest}`;
    const files=projected.files.map(f=>({path:f.path,role:f.role,fallback:f.utf8_text}));
    const project={...buildOneFileProject(' '),id,title:opened.folder||projected.root_path,kind:'직접 연 DDN 작품',directDdnWork:true,
      summary:'선택한 DDN 원문을 공통 검사기로 확인했습니다. 열기만으로 실행·저장하지 않습니다.',files,
      sourceProfileIdentity:opened.profile,directDdnArtifactText:opened.artifactText??null,
      portableSnapshot:{source_profile_identity:opened.profile,local_package_payload:{
        kind:'seamgrim.local_project_tree.v0',root_path:projected.root_path,entry_path:projected.entry_path,
        files:projected.files}}};
    workbenchProjectRegistryState.receivedPortableProjects=[project,...workbenchProjectRegistryState.receivedPortableProjects.filter(p=>p.id!==id)];
    await selectProject(id,{selectedFilePath:projected.entry_path});
  }});
window.addEventListener('pagehide',()=>ddnWorkOpen.dispose(),{once:true});
async function readSavedRuntimeSources(text, openAuthored) {
  const saved = JSON.parse(text);
  const invalid = () => new Error('저장 실행 파일의 원문이나 확인값이 맞지 않습니다.');
  const match = async (value, expected) => {
    if (typeof value !== 'string' || typeof expected !== 'string') throw invalid();
    const bytes = new TextEncoder().encode(value);
    const digest = await crypto.subtle.digest('SHA-256', bytes);
    const hex = Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, '0')).join('');
    if (hex !== expected) throw invalid();
    return bytes.length;
  };
  const compact = saved.schema === 'seamgrim.project_snapshot_artifact.v3';
  const keys = ['schema', 'project_snapshot', 'runtime_attachment', ...(compact ? [] : ['canonical_json']),
    'content_sha256', 'canonical_byte_length', 'reproduction_manifest_json_utf8', 'reproduction_manifest_sha256'];
  const canonical = JSON.stringify({project_snapshot: saved.project_snapshot, runtime_attachment: saved.runtime_attachment});
  if ((!compact && saved.schema !== 'seamgrim.project_snapshot_artifact.v2') ||
      saved.project_snapshot?.schema !== 'ddn.saved_runtime_project.v1' ||
      saved.runtime_attachment?.schema !== 'ddn.workbench.project_runtime_attachment.v1' ||
      Object.keys(saved).join(',') !== keys.join(',') || JSON.stringify(saved) !== text ||
      (!compact && canonical !== saved.canonical_json) ||
      await match(canonical, saved.content_sha256) !== saved.canonical_byte_length) throw invalid();
  await match(saved.reproduction_manifest_json_utf8, saved.reproduction_manifest_sha256);
  if (JSON.parse(saved.reproduction_manifest_json_utf8).checkpoint_payload_sha256 !== saved.content_sha256) throw invalid();
  const raw = saved.project_snapshot.authored_project_json_utf8;
  const verified = await openAuthored(raw);
  if (verified !== raw) throw invalid();
  const {files, entry_path} = JSON.parse(verified).source_snapshot;
  if (!Array.isArray(files) || !files.some(file => file.path === entry_path)) throw invalid();
  return {files, entry_path, raw, saved, match};
}

// Replay in a separate VM. Never import the old world or overwrite its file.
async function replaySavedRuntime({raw, saved, match}, bridge, active, onDifference = () => {}) {
  const attachment = saved.runtime_attachment;
  const length = await match(attachment.runtime_state_json_utf8, attachment.runtime_state_sha256);
  const manifest = JSON.parse(saved.reproduction_manifest_json_utf8);
  if (length !== attachment.runtime_state_byte_length || manifest.checkpoint_payload_sha256 !== saved.content_sha256)
    throw new Error('저장된 실행 기록이 원문과 맞지 않습니다.');
  const old = JSON.parse(attachment.runtime_state_json_utf8);
  const snapshot = old.state?.snapshot_v2;
  const frames = snapshot?.public_observation_frames;
  const last = old.committed_madi;
  const rows = old.saved_output_presentation?.rows?.map(row => row.structured);
  if (!Number.isSafeInteger(last) || last < 0 || !Array.isArray(frames) || frames.length !== last + 1 ||
      snapshot.next_tick_id !== frames.length || old.state.committed_madi !== last || !Array.isArray(rows) ||
      Object.keys(snapshot.param_overrides ?? {}).length ||
      rows.some(row => !Number.isInteger(row?.madi) || row.madi < 0 || row.madi > last || typeof row.text !== 'string'))
    throw new Error('저장한 마디와 기록을 확인할 수 없습니다. 원문은 그대로 열려 있습니다.');
  const inputs = frames.map((frame, index) => {
    const input = frame.input_snapshot;
    if (frame.committed_madi !== index || !Array.isArray(frame.public_observations) || !input ||
        input.input_encoding !== 'ddn.input_snapshot.exact_u64_text.v2' || input.frame_source_code !== 0 ||
        input.ai_injections?.length !== 0 || input.net_events?.length !== 0 ||
        !Number.isInteger(input.keys_pressed) || input.keys_pressed < 0 || input.keys_pressed > 0xffffffff ||
        typeof input.last_key_name !== 'string' ||
        ![input.pointer_x_i32, input.pointer_y_i32].every(v => Number.isInteger(v) && v === (v | 0)) ||
        !/^[0-9]+$/.test(input.rng_base_seed) || input.rng_base_seed !== frames[0].input_snapshot.rng_base_seed ||
        !/^[0-9]+(?:[.][0-9]+)?$/.test(input.dt))
      throw new Error((index + 1) + '번째 마디의 입력을 그대로 다시 넣을 수 없습니다.');
    const [whole, fraction = ''] = input.dt.split('.');
    const scale = 10n ** BigInt(fraction.length);
    const scaled = BigInt(whole + fraction) << 32n;
    const dt = scaled / scale;
    if (scaled % scale || dt <= 0n || dt > 0x7fffffffffffffffn || BigInt(input.rng_base_seed) > 0xffffffffffffffffn)
      throw new Error((index + 1) + '번째 마디의 입력 범위를 확인하세요.');
    return {keys: input.keys_pressed, lastKey: input.last_key_name,
      px: input.pointer_x_i32, py: input.pointer_y_i32, dtText: input.dt};
  });
  if (!active()) return null;
  const seed = frames[0].input_snapshot.rng_base_seed;
  const session = await bridge.createSession({projectRuntimeArtifactText: raw,
    ...(seed === '0' ? {} : {seedU64: seed})});
  try {
    let firstDifference = null, cursor = 0, previousLength = 0;
    for (let index = 0; index < frames.length; index++) {
      if (!active()) return null;
      await session.step({n: 1, input: inputs[index]});
      if (!active()) return null;
      const {frame, texts: current} = await session.getStateJson({replayFrame: index});
      if (!active()) return null;
      if (frame?.committed_madi !== index || !Array.isArray(current) ||
          frame.input_snapshot_sha256 !== frames[index].input_snapshot_sha256)
        throw new Error((index + 1) + '번째 마디의 입력과 실행 결과를 확인할 수 없습니다.');
      const expected = [];
      while (cursor < rows.length && rows[cursor].madi === index) expected.push(rows[cursor++].text);
      const actual = current.slice(index === 0 ? 0 : previousLength);
      previousLength = current.length;
      if (firstDifference === null && (JSON.stringify(expected) !== JSON.stringify(actual) ||
          JSON.stringify(frame.public_observations) !== JSON.stringify(frames[index].public_observations)))
        { firstDifference = index; onDifference(index); }
      if (index % 16 === 15) await new Promise(resolve => setTimeout(resolve, 0));
    }
    if (cursor !== rows.length) throw new Error('저장한 출력 순서를 확인하세요.');
    return {firstDifference, count: frames.length};
  } finally { await session.close(); }
}

function showSavedRuntimeSources(sources) {
  const {files, entry_path} = sources;
  const dialog = document.createElement('dialog');
  dialog.setAttribute('aria-label', '저장 실행 파일 원문');
  Object.assign(dialog.style, {maxWidth:'calc(100% - 2rem)', maxHeight:'85dvh',
    overflow:'auto', overflowWrap:'anywhere', boxSizing:'border-box'});
  const notice = document.createElement('p');
  notice.textContent = '저장된 원문만 보여 드립니다. 실행 상태는 복원하지 않았습니다. 시작 파일은 ' + entry_path + '입니다.';
  const close = document.createElement('button');
  close.type = 'button';
  close.textContent = '닫기';
  close.autofocus = true;
  close.addEventListener('click', () => dialog.close());
  const result = document.createElement('p');
  result.setAttribute('role', 'status');
  const replay = document.createElement('button');
  replay.type = 'button';
  replay.textContent = '새 판에서 처음부터 다시 돌리기';
  replay.addEventListener('click', async () => {
    if (!dialog.open || replay.disabled) return;
    close.focus({preventScroll:true});
    replay.disabled = true;
    result.textContent = '저장한 마디까지 다시 돌리고 있습니다.';
    let notice = '';
    try {
      const report = await replaySavedRuntime(sources, runtimeBridge, () => dialog.open, index => {
        notice = (index + 1) + '번째 마디에서 처음 달라졌습니다. ';
        result.textContent = notice + '다시 돌리고 있습니다.';
      });
      if (report && dialog.open) result.textContent = report.firstDifference === null
        ? report.count + '마디의 출력과 관찰이 같습니다.'
        : (report.firstDifference + 1) + '번째 마디에서 처음 달라졌습니다. 원본은 그대로입니다.';
    } catch (error) {
      if (dialog.open) result.textContent = notice + '다시 돌리기를 멈췄습니다. ' + String(error?.message ?? error);
    } finally { replay.disabled = false; }
  });
  dialog.append(notice, replay, result, close);
  for (const file of files) {
    const label = document.createElement('label');
    label.textContent = file.path;
    const source = document.createElement('textarea');
    source.readOnly = true;
    source.rows = 6;
    source.cols = 48;
    Object.assign(source.style, {display:'block', width:'100%', boxSizing:'border-box'});
    source.value = file.text;
    label.append(source);
    dialog.append(label);
  }
  dialog.addEventListener('close', () => dialog.remove(), {once: true});
  document.body.append(dialog);
  dialog.showModal();
}

els.portableImportInput?.addEventListener("change", async () => {
  const file = els.portableImportInput.files?.[0] ?? null;
  if(!file)return;
  try {
    if(file.size>64*1024*1024)throw new Error('저장 자료가 64MiB를 넘습니다.');
    const text=new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(await file.arrayBuffer());
    const schema=JSON.parse(text)?.schema;
    if (schema === 'seamgrim.project_snapshot_artifact.v2' || schema === 'seamgrim.project_snapshot_artifact.v3') {
      const sources = await readSavedRuntimeSources(text, raw =>
        runtimeBridge.authoredProjectOperation({operation: 'open', text: raw}));
      if (els.portableImportInput.files?.[0] !== file) return;
      els.portableImportInput.value = '';
      showSavedRuntimeSources(sources);
      return;
    }
    if(schema==='ddn.authored_project_artifact.v1'||schema==='ddn.authored_project_artifact.v2') {
      await workbenchAuthoredPanelAccess.current.importFile(file);
      els.saveStatus.textContent='작품 자료를 열었습니다. 저장·다시 열기는 위쪽 단추를 사용하세요. 실행은 직접 시작하세요.';
      els.portableImportInput.value='';return;
    }
  }catch(error) {
    els.portableImportInput.value='';
    const text=sourceStorageErrorMessage(error);pushDiagnostic('E_PROJECT_IMPORT',text,'error');renderAll();tellNotOpened(text);return;
  }
  openProgressiveDialog(els.portableDialog);
  previewPortableProjectFile(file).catch(() => renderAll());
});
els.portableOpen?.addEventListener("click", () => {
  openPendingPortableProject()
    .then(() => els.portableDialog?.close())
    .catch(() => renderAll());
});
els.portableCancel?.addEventListener("click", () => {
  state.pendingPortableImport = null;
  renderPortableImportPreview();
  els.portableImport?.focus?.();
});
[
  els.portableMetaTitle,
  els.portableMetaSummary,
  els.portableMetaTags,
  els.portableMetaSubject,
  els.portableMetaLevel,
  els.portableMetaRequiredViews,
  els.portableMetaRequiredGaji,
].forEach((node) => {
  node?.addEventListener("input", () => {
    updatePortableMetadataDraftFromInputs();
    if (node === els.portableMetaTitle) cleanupShell?.refresh();
  });
});
els.portableMetaContentKind?.addEventListener("change", updatePortableMetadataDraftFromInputs);
els.projectRevisionList?.addEventListener("click", (event) => {
  const button = event.target?.closest?.("[data-project-restore-revision]");
  if (!button) return;
  restoreProjectRevision(button.dataset.projectRestoreRevision).catch((err) => {
    pushDiagnostic(err?.payload?.code ?? "E_PROJECT_RESTORE_FAILED", err?.message ?? "저장한 판을 복원하지 못했습니다.", "error");
    renderAll();
  });
});
document.querySelector("[data-testid='project-conflict-copy-local']")?.addEventListener("click", async () => {
  const text = String(state.serverProject.conflict?.localPackageJson ?? "");
  try {
    await hostBridge.writeClipboardText(text);
  } catch (_) {
    // Clipboard is optional in headless and local file contexts.
  }
  els.saveStatus.textContent = "이 기기에 변경 내용 보존됨";
  pushDiagnostic("W_PROJECT_LOCAL_PACKAGE_PRESERVED", "충돌한 로컬 패키지를 화면에 보존했습니다.");
});
els.projectClone?.addEventListener("click", () => {
  const project = currentProject();
  const action = project.portableArtifact?.content_sha256
    ? cloneCurrentPortableProject()
    : cloneCurrentServerProject();
  action.catch((err) => {
    pushDiagnostic(err?.payload?.code ?? "E_PROJECT_CLONE_FAILED", err?.message ?? "프로젝트 복제 실패", "error");
    renderAll();
  });
});
let nativeCatalogOpenSequence=0;
els.myWorkList?.addEventListener("click", (event) => {
  const visibility = event.target?.closest?.("[data-my-work-visibility]");
  if (visibility) {
    event.preventDefault();
    const store = visibility.dataset.myWorkVisibility;
    if (store === "toggle") state.showHiddenMyWork = !state.showHiddenMyWork;
    else {
      const projectId = visibility.dataset.projectId;
      const rows = store === "portable" ? readPortableProjectCatalog() : readMyWorkIndex();
      let row = rows.find((item) => String(item.project_id || "") === projectId);
      if(!row&&store==='index') {
        const discovered=state.myWorkRows.find(item=>item.project_id===projectId&&item.native_source_discovered);
        if(discovered){row={...discovered,schema:'seamgrim.workbench.my_work_entry.v1'};rows.unshift(row);}
      }
      if (!row) return;
      row.hidden_from_list = !row.hidden_from_list;
      if (store === "portable") writePortableProjectCatalog(rows);
      else { writeMyWorkIndex(rows); state.myWorkRows=state.myWorkRows.map(item=>item.project_id===projectId?{...item,hidden_from_list:row.hidden_from_list}:item); }
    }
    renderMyWork();
    return;
  }
  const link = event.target?.closest?.("[data-testid='my-work-item']");
  if (!link) return;
  event.preventDefault();
  const portableProjectId = String(link.dataset.portableProjectId || "");
  if (portableProjectId) {
    selectProject(portableProjectId).then(() => {
      if (state.projectId !== portableProjectId) return;
      state.persistenceStatus = {
        schema: "seamgrim.workbench.persistence_status.v1",
        mode: "portable_catalog_reopen",
        server_saved: false,
        local_saved: true,
        user_label: `받은 프로젝트 다시 열림 ${portableProjectId}`,
      };
      pushDiagnostic("W_PORTABLE_PROJECT_CATALOG_OPENED", "내 작업에서 받은 프로젝트를 다시 열었습니다.");
      renderAll();
    }).catch((err) => {
      pushDiagnostic("E_PORTABLE_PROJECT_CATALOG_OPEN_FAILED", String(err?.message ?? err), "error");
      renderAll();
    });
    return;
  }
  const projectId = String(link.dataset.projectId || "");
  const openingSequence=++nativeCatalogOpenSequence;
  const row = (state.myWorkRows.length?state.myWorkRows:readMyWorkIndex()).find((item) => String(item.project_id || "") === projectId
    &&(!link.dataset.originKind||item.origin_kind===link.dataset.originKind));
  if(row?.origin_kind==='native_source') {
    if(row.native_discovery_error)return;
    const openingContext=()=>JSON.stringify([state.projectId,coCreationEditEpoch,activeFile().path,els.sourceEditor.value]);
    const capturedOpening=openingContext();
    const locator=async()=>{
      if(!row.native_source_discovered)return row.native_source_locator;
      const read=await nativeSourceRequest('open_saved_source',undefined,{project_hex:projectId});
      if(openingContext()!==capturedOpening)return null;
      if(read?.kind!=='native_saved_source_open'||read.source?.project_hex!==projectId||typeof read.source.locator!=='string')
        throw new Error('E_NATIVE_SOURCE_DISCOVERY_READBACK: 선택한 저장 원문을 확인하지 못했습니다.');
      return read.source.locator;
    };
    locator().then(async value=>{
      if(value===null||openingSequence!==nativeCatalogOpenSequence||openingContext()!==capturedOpening)return null;
      const selected=JSON.parse(value);
      const saved=typeof selected?.authored_project_json_utf8==='string'?JSON.parse(selected.authored_project_json_utf8):null;
      if(saved?.schema==='ddn.authored_project_artifact.v4'){
        if(selected.native_source_project_id!==projectId||saved.authored_identity?.logical_dependency_id!==projectId)
          throw new Error('E_NATIVE_WORK_LOCATOR_MISMATCH: 목록과 저장 위치의 작품 ID가 다릅니다.');
        const stillCurrent=()=>openingSequence===nativeCatalogOpenSequence
          &&openingContext()===capturedOpening&&!state.runtimeBusy&&!state.livePump?.in_flight
          &&state.runtimeStatus!=='running';
        if(!stillCurrent())return null;
        if(!multilangDialog.open)multilangDialog.show();
        let closed=false;
        const markClosed=()=>{closed=true;};
        multilangDialog.addEventListener('close',markClosed,{once:true});
        try{
          await (await loadLanguagePanel()).openSavedDdlEdition(projectId,()=>!closed&&stillCurrent()&&multilangDialog.open);
        }finally{
          multilangDialog.removeEventListener('close',markClosed);
        }
        return null;
      }
      return reopenNewestNativeSource(value,{title:row.title,logicalInput:row.native_input_profile,expectedNativeProjectId:projectId});
    }).then(async result=>{
      if(!result)return;
      await connectProjectInput(currentProject());
      // A project switch during input-contract resolution invalidates this UI completion.
      if(currentProject().authoredArtifact?.authored_identity?.logical_dependency_id!==projectId)return;
      // Refresh this row only from the panel's actual protected readback.
      // The global last locator may belong to a different open work.
      try {
        const nativeLocator=workbenchAuthoredPanelAccess.current.getNativeSourceLocator();
        if(nativeLocator&&JSON.parse(nativeLocator).native_source_project_id===projectId)
          rememberMyWorkProject({projectId,title:currentProject().title,
            source:'native_source',nativeLocator,logicalInput:row.native_input_profile});
      } catch(error) {
        pushDiagnostic('W_NATIVE_WORK_LIST_NOT_UPDATED','Native 저장 원문은 열었지만 내 작업 목록을 갱신하지 못했습니다. 현재 편집을 보관하세요.');
      }
      state.persistenceStatus={schema:'seamgrim.workbench.persistence_status.v1',mode:'source_only',server_saved:false,local_saved:true,user_label:result.message};
      renderAll();
    }).catch(error=>{pushDiagnostic('E_NATIVE_WORK_REOPEN_FAILED',sourceStorageErrorMessage(error),'error');renderAll();});
    return;
  }
  const localProject = workbenchProjectRegistryState.nativeProjects.find((item) => item.id === projectId);
  if (localProject) {
    selectProject(projectId).then(() => {
      if (state.projectId !== projectId) return;
      state.persistenceStatus = {
        schema: "seamgrim.workbench.persistence_status.v1",
        mode: "local_recovery",
        server_saved: false,
        local_saved: true,
        user_label: `로컬 프로젝트 다시 열림 ${projectId}`,
      };
      pushDiagnostic("W_NATIVE_PROJECT_REOPENED", "내 작업에서 로컬 프로젝트를 다시 열었습니다.");
      renderAll();
    });
    return;
  }
  const capability = String(row?.edit_capability || row?.view_capability || "");
  if (!row || !capability) {
    pushDiagnostic("E_MY_WORK_CAPABILITY_MISSING", "내 작업 항목의 권한 정보를 찾지 못했습니다.", "error");
    renderAll();
    return;
  }
  state.capabilitySession = writeWorkbenchCapabilitySession({
    projectId,
    role: row.edit_capability ? "edit" : "view",
    capability,
  }) ?? state.capabilitySession;
  openProjectFromServerSession().catch((err) => {
    pushDiagnostic(err?.payload?.code ?? "E_MY_WORK_OPEN_FAILED", err?.message ?? "내 작업 열기 실패", "error");
    renderAll();
  });
});

window.__SEAMGRIM_APPROVED_WORKBENCH__ = createApprovedWorkbenchApi({ activeFrame, analyzeSourceReadiness, applySourceReadinessFixIt, attemptMutateParentHash, attemptOverwriteActiveRun, attemptReuseRunId, branchFromCursor, buildCurrentPortableProjectArtifact, buildProjectSnapshot, buildServerProjectArtifact, cloneCurrentPortableProject, currentPortableLineage, currentProject, els, exportPortableProject, getSourceReadinessCandidate, openPendingPortableProject, openRunArchiveDetail, pauseRun, previewPortableProjectFile, projectStorageKey, readMyWorkIndex, readPortableProjectCatalog, reopenProjectSnapshot, resumeRun, saveProjectSnapshot, sourceReadinessSnapshot, startRun, state, stepForward, stopRun, summarizeRunArchiveBoundary, workbenchProjectRegistryState, readProjectLanguageSupport:()=>languageSupport.getState(), refreshProjectLanguageSupport:()=>languageSupport.refresh() });
const multilangDialog = document.querySelector('[data-testid="multilang-dialog"]');
function readNotebookEquationContext() {
  return { projectId: currentProject().id, path: activeFile().path,
    generation: state.sourceAnalysisGeneration, sourceText: els.sourceEditor.value };
}
function assertNotebookEquationContext(expected) {
  const current = readNotebookEquationContext();
  if (!expected || ['projectId', 'path', 'generation', 'sourceText'].some(key => current[key] !== expected[key])) {
    throw new Error('작품이나 파일, 글이 바뀌어 풀이를 적용하지 않았습니다.');
  }
  if (els.sourceEditor.readOnly) throw new Error('현재 원문은 편집할 수 없습니다.');
  return current;
}
function applyNotebookEquationSource(expected, sourceText) {
  assertNotebookEquationContext(expected);
  if (typeof sourceText !== 'string') throw new TypeError('전체 DDN 원문이 필요합니다.');
  if (sourceText !== expected.sourceText) {
    els.sourceEditor.value = sourceText;
    els.sourceEditor.dispatchEvent(new Event('input', { bubbles: true }));
  }
  return readNotebookEquationContext();
}
async function saveNotebookEquationSource(expected) {
  assertNotebookEquationContext(expected);
  await saveProjectSnapshot();
  const current = readNotebookEquationContext();
  if (current.path !== expected.path || current.sourceText !== expected.sourceText
      || state.persistenceOperation?.phase !== 'saved' || state.persistenceOperation?.outcome !== 'source_only') {
    throw new Error('현재 풀이 원문의 Native 저장 완료를 확인하지 못했습니다.');
  }
  const artifactText = workbenchAuthoredPanelAccess.current.getArtifactText();
  const artifact = JSON.parse(artifactText || 'null');
  const locator = localStorage.getItem('ddn.authored_project.last.v1');
  const owner = JSON.parse(locator || 'null');
  const file = artifact?.source_snapshot?.files?.find(item => item.path === current.path);
  if (file?.text !== current.sourceText || !owner?.native_source_project_id
      || artifact?.authored_identity?.logical_dependency_id !== owner.native_source_project_id
      || currentProject().authoredArtifact?.authored_identity?.logical_dependency_id !== owner.native_source_project_id) {
    throw new Error('저장한 글, 작품 번호 또는 저장 위치가 맞지 않습니다.');
  }
  return { context: current, artifactText, locator };
}
let webNotebookSource = null;
function captureWebNotebookSource() {
  const project = currentProject();
  const virtual = currentVirtualProjectSource(project);
  if (!virtual?.root_path || !virtual.entry_path || els.sourceEditor.readOnly
      || state.serverProject.projectId || state.capabilitySession?.project_id
      || project.authoredArtifact || workbenchAuthoredPanelAccess.current.hasNativeSourceContext()) return null;
  const snapshot = {root_path:virtual.root_path,entry_path:virtual.entry_path,
    files:virtual.files.map(file=>({path:file.path,text:file.utf8_text}))};
  return {projectId:project.id,profile:workbenchSourceProfile(project),revision:state.completionDocumentVersion,snapshot};
}
function readWebNotebookSource() {
  const live=captureWebNotebookSource(), bound=webNotebookSource;
  if(!bound || !live || JSON.stringify(live)!==bound.context) return '';
  const artifact=JSON.parse(bound.text),files=artifact.source_snapshot?.files;
  if(artifact.schema!=='ddn.authored_project_artifact.v1' || artifact.source_profile!==live.profile
      || artifact.authored_identity?.logical_dependency_id!==bound.identity
      || artifact.source_snapshot?.root_path!==live.snapshot.root_path || artifact.source_snapshot?.entry_path!==live.snapshot.entry_path
      || !Array.isArray(files) || files.length!==live.snapshot.files.length
      || new Set(files.map(file=>file.path)).size!==files.length
      || files.some(file=>!live.snapshot.files.some(expected=>expected.path===file.path&&expected.text===file.text))) return '';
  return bound.text;
}
async function prepareWebNotebookSource() {
  const captured=captureWebNotebookSource();if(!captured)throw new Error('E_NOTEBOOK_SOURCE_CONTEXT: 현재 로컬 작품의 명시 뿌리와 편집 가능한 원문이 필요합니다.');
  const token=JSON.stringify(captured);if(await nativeSourceAvailable())throw new Error('E_NATIVE_SOURCE_HOST_REQUIRED: Native 작업대에서는 기존 원문 저장으로 연결하세요.');
  if(JSON.stringify(captureWebNotebookSource())!==token)throw new Error('원문이나 작품이 바뀌어 연결을 취소했습니다.');
  const text=await runtimeBridge.authoredProjectOperation({operation:'create',text:JSON.stringify({source_profile:captured.profile,module_name:'',source_snapshot:captured.snapshot})});
  if(JSON.stringify(captureWebNotebookSource())!==token)throw new Error('원문이나 작품이 바뀌어 연결을 취소했습니다.');
  const artifact=JSON.parse(text),identity=artifact.authored_identity?.logical_dependency_id;
  if(typeof identity!=='string'||!identity)throw new Error('작품의 고유 번호를 확인할 수 없습니다.');
  webNotebookSource={context:token,text,identity};
  if(readWebNotebookSource()!==text){webNotebookSource=null;throw new Error('공급된 작성 산출물과 현재 원문이 일치하지 않습니다.');}
  return text;
}
function readNotebookArtifactSource() {
  const raw = workbenchAuthoredPanelAccess.current?.getArtifactText() || '';
  if (!raw) return readWebNotebookSource();
  const artifact = JSON.parse(raw), project = currentProject();
  if (project.authoredArtifact?.authored_identity?.logical_dependency_id !== artifact.authored_identity?.logical_dependency_id) return readWebNotebookSource();
  const files = artifact.source_snapshot?.files;
  if (!Array.isArray(files) || files.length !== project.files.length
      || files.some(file => state.fileTexts.get(file.path) !== file.text)) {
    throw new Error('수정한 작품 원문을 먼저 저장하세요.');
  }
  return raw;
}
async function downloadWebNotebookSource() {
  const raw=readNotebookArtifactSource();if(!raw)throw new Error('현재 원문을 다시 연결하세요.');
  await hostBridge.downloadTextFile({text:raw,filename:'작품-작성자료.json',mimeType:'application/json;charset=utf-8'});
}
const notebookOpener = document.querySelector('[data-testid="math-notebook-open"]');
async function loadNotebook() {
  if (notebookOpener.disabled) return;
  notebookOpener.disabled = true;
  try {
    const styleURL = new URL('./notebook/notebook.css', import.meta.url);
    const stylesReady = new Promise((resolve, reject) => {
      const style = document.createElement('link');
      style.rel = 'stylesheet';
      style.href = styleURL;
      style.onload = resolve;
      style.onerror = () => { style.remove(); reject(new Error('탐구 노트 화면을 불러오지 못했습니다.')); };
      document.head.append(style);
    });
    const [{ installNotebookHost }, { createUniformMotionProvider }] = await Promise.all([
      import('./notebook_host.js'), import('./notebook/uniform_motion.js'), stylesReady
    ]);
    const browserNotebook = !await nativeSourceAvailable();
    notebookHost = installNotebookHost({
      root: document.querySelector('[data-testid="math-notebook-dialog"]'),
      opener: notebookOpener,
      runtimeBridge,
      readEquationContext: readNotebookEquationContext,
      sourceStatusElement: els.saveStatus,
      modelProviders: {
        uniform_motion: createUniformMotionProvider(runtimeBridge, 'uniform_motion'),
        water_tank: createUniformMotionProvider(runtimeBridge, 'water_tank'),
      },
      applyEquationSource: applyNotebookEquationSource,
      saveEquationSource: saveNotebookEquationSource,
      prepareWebSource:browserNotebook?prepareWebNotebookSource:null,
      downloadWebSource:browserNotebook?downloadWebNotebookSource:null,
      readSource: readNotebookArtifactSource,
      readLocator: () => localStorage.getItem('ddn.authored_project.last.v1') ?? '',
      rememberLocator: locator => localStorage.setItem('ddn.authored_project.last.v1', locator),
      applyReopenedLocator: locator => workbenchAuthoredPanelAccess.current.reopenNativeLocator(locator),
      readSavedSources: () => readMyWorkIndex().filter(row => row.origin_kind === 'native_source' && row.native_source_locator),
      rememberSavedSource: (slot, locator) => {
        const owner=JSON.parse(locator);
        rememberMyWorkProject({projectId:owner.native_source_project_id,title:`탐구 실험 ${slot}`,source:'native_source',nativeLocator:locator});
      },
    });
    notebookHost.connectProducer(createUniformMotionProvider(runtimeBridge));
    window.addEventListener('pagehide', () => notebookHost.dispose(), { once: true });
    notebookOpener.removeEventListener('click', loadNotebook);
    if (notebookOpener.nextElementSibling?.matches('[data-notebook-load-status]')) {
      notebookOpener.nextElementSibling.remove();
    }
    notebookOpener.disabled = false;
    notebookOpener.focus();
    notebookOpener.click();
  } catch {
    let status = notebookOpener.nextElementSibling;
    if (!status?.matches('[data-notebook-load-status]')) {
      status = document.createElement('span');
      status.dataset.notebookLoadStatus = '';
      status.setAttribute('role', 'status');
      notebookOpener.after(status);
    }
    status.textContent = '탐구 노트를 열지 못했습니다. 다시 눌러 주세요.';
  } finally {
    notebookOpener.disabled = false;
  }
}
notebookOpener.addEventListener('click', loadNotebook);
const projectMathRoot = document.createElement('details');
projectMathRoot.dataset.testid = 'project-math-inspector';
const projectMathSummary = document.createElement('summary');
projectMathSummary.textContent = '전체 작품 보임 관찰'; projectMathRoot.append(projectMathSummary);
const projectMathBody = document.createElement('div'); projectMathRoot.append(projectMathBody);
document.querySelector('[data-testid="math-notebook-dialog"]').append(projectMathRoot);
const projectMathOptions = {
  readSourceProject: () => {
    const raw = workbenchAuthoredPanelAccess.current?.getRunProjectArtifact();
    if (!raw) throw new Error('현재 전체 작품의 작성 자료를 먼저 여세요.');
    return raw;
  },
  inspectObservation: request => runtimeBridge.observeAlgebraProject(request),
  subscribeSource: invalidate => {
    projectMathSourceListeners.add(invalidate);
    const saved = new MutationObserver(invalidate);
    saved.observe(els.saveStatus, {childList:true, subtree:true, characterData:true});
    return () => { projectMathSourceListeners.delete(invalidate); saved.disconnect(); };
  },
};
let projectMathInspector = null;
let projectMathLoading = null;
let projectMathDisposed = false;
projectMathRoot.addEventListener('toggle', () => {
  if (!projectMathRoot.open || projectMathDisposed || projectMathInspector || projectMathLoading) return;
  projectMathBody.textContent = '전체 작품 관찰을 불러오는 중입니다.';
  projectMathLoading = Promise.all([
    import('./bogae/math_observation_view.mjs'),
    import('./notebook/view.js'),
  ]).then(([{ mountProjectMathInspector }, { equationObservationHtml }]) => {
    if (projectMathDisposed) return;
    projectMathBody.replaceChildren();
    projectMathInspector = mountProjectMathInspector(projectMathBody, {
      ...projectMathOptions, renderSteps: equationObservationHtml,
    });
  }).catch(() => {
    if (!projectMathDisposed) {
      projectMathBody.textContent = '전체 작품 관찰을 불러오지 못했습니다. 닫고 다시 열어 주세요.';
    }
  }).finally(() => { projectMathLoading = null; });
});
window.addEventListener('pagehide', () => {
  projectMathDisposed = true;
  projectMathInspector?.dispose();
}, { once: true });

// BOGAE_SELECTED_TABLE_HOST_BEGIN
function selectedTableRunKey(run) {
  return JSON.stringify([run.project_id, run.run_id]);
}
function selectedTableLogicalKey(presentation) {
  return JSON.stringify([presentation.projectId, presentation.generation]);
}
function invalidateSelectedTableHost(reason) {
  if (selectedTableHostState.disposed) return;
  if (reason === 'context') {
    selectedTableHostState.contextFence = {projectId: state.projectId, path: state.activeFilePath};
  } else {
    const run = activeRun();
    if (run) selectedTableHostState.blockedRuns.add(selectedTableRunKey(run));
    const logical = workbenchLogicalPresentationState.logicalPresentation;
    if (logical) selectedTableHostState.blockedLogical.add(selectedTableLogicalKey(logical));
  }
  selectedTableHostState.notified = null;
  for (const changed of [...selectedTableStateListeners]) changed();
}
function selectedTableCurrentContext() {
  if (selectedTableHostState.disposed || state.runtimeBusy || state.sourceAnalysisInFlight || state.projectLoadError) return null;
  const project = currentProject();
  if (!project || project.id !== state.projectId || !state.fileTexts.has(state.activeFilePath)) return null;
  if (coCreationDisplayText(state.fileTexts.get(state.activeFilePath)) !== els.sourceEditor.value) return null;
  const fence = selectedTableHostState.contextFence;
  if (fence && fence.projectId === state.projectId && fence.path === state.activeFilePath) return null;
  const logicalStatus = workbenchLogicalPresentationState.logicalPanel?.logicalExecution.status();
  if (logicalStatus?.busy) return null;
  const logical = currentLogicalPresentation();
  let context;
  if (logical) {
    if (!logical.value || selectedTableHostState.blockedLogical.has(selectedTableLogicalKey(logical))) return null;
    context = {kind: 'logical', owner: logical, value: logical.value};
  } else {
    // An active logical owner without an admitted current presentation must not
    // borrow an unrelated ordinary run's old frame.
    if (logicalStatus?.started) return null;
    const run = activeRun(), frame = activeFrame();
    if (!run || run.project_id !== state.projectId || activeRunSourceChanged() || !frame?.wasm_state
      || selectedTableHostState.blockedRuns.has(selectedTableRunKey(run))) return null;
    if (frame.state_hash && frame.wasm_state.state_hash && frame.state_hash !== frame.wasm_state.state_hash) return null;
    context = {kind: 'ordinary', owner: run, frame, value: frame.wasm_state};
  }
  // Local change detection, never a new source identity, seal or producer hash.
  context.projectId = state.projectId;
  context.path = state.activeFilePath;
  context.source = JSON.stringify(project.files.map(file => [file.path, state.fileTexts.get(file.path)]));
  context.projectGeneration = state.projectEditGeneration;
  selectedTableHostState.contextFence = null;
  return context;
}
function handleSelectedTablePointPick(request) {
  if (readSelectedTableState() !== request?.state) return false;
  return selectedTableInspector.selectCanvasPoint(request);
}
function readSelectedTableState() {
  try { return selectedTableCurrentContext()?.value ?? null; } catch { return null; }
}
function notifySelectedTableHost() {
  if (selectedTableHostState.disposed || !selectedTableStateListeners.size) return;
  let next;
  try { next = selectedTableCurrentContext(); } catch { next = null; }
  const previous = selectedTableHostState.notified;
  if (next === previous || (next && previous && next.kind === previous.kind && next.owner === previous.owner
    && next.frame === previous.frame && next.value === previous.value && next.projectId === previous.projectId
    && next.path === previous.path && next.source === previous.source && next.projectGeneration === previous.projectGeneration)) return;
  selectedTableHostState.notified = next;
  for (const changed of [...selectedTableStateListeners]) changed();
}
const selectedTableRoot = document.createElement('details');
selectedTableRoot.dataset.testid = 'selected-table-inspector';
const selectedTableSummary = document.createElement('summary');
selectedTableSummary.textContent = '현재 작품의 표 관측';
const selectedTableBody = document.createElement('div');
selectedTableRoot.append(selectedTableSummary, selectedTableBody);
document.querySelector('[data-testid="math-notebook-dialog"]').append(selectedTableRoot);
const selectedTableInspector = mountSelectedTableView(selectedTableBody, {
  readState: readSelectedTableState,
  onMark: () => drawPreview(),
  onReveal: () => {
    const dialog = document.querySelector('[data-testid="math-notebook-dialog"]');
    if (!dialog.open) document.querySelector('[data-testid="math-notebook-open"]').click();
    selectedTableRoot.open = true;
  },
  onReturnFocus: target => {
    const dialog = document.querySelector('[data-testid="math-notebook-dialog"]');
    if (dialog.open && !dialog.contains(target)) dialog.close();
  },
  subscribeState: changed => {
    selectedTableStateListeners.add(changed);
    return () => selectedTableStateListeners.delete(changed);
  },
});
window.addEventListener('pagehide', () => {
  selectedTableHostState.disposed = true;
  selectedTableInspector.dispose();
  selectedTableRoot.remove();
  selectedTableStateListeners.clear();
  selectedTableHostState.blockedRuns.clear();
  selectedTableHostState.blockedLogical.clear();
  selectedTableHostState.notified = null;
}, {once: true});
// BOGAE_SELECTED_TABLE_HOST_END

const readMultilangContext=()=>{
    const project=currentProject();
    return {projectId:project.id,path:activeFile().path,profile:workbenchSourceProfile(project),
      running:Boolean(state.runtimeBusy||state.livePump?.in_flight||state.runtimeStatus==='running'),
      artifactText:(project.directDdnWork && workbenchSourceProfile(project) === 'v1-core-v25-ja-base-r1'
        ? project.directDdnArtifactText : null) || workbenchAuthoredPanelAccess.current.getRunProjectArtifact()
        || workbenchAuthoredPanelAccess.current.getRunArtifact(),
      locator:localStorage.getItem('ddn.authored_project.last.v1')??'',
      sourceSnapshot:{entry_path:localProjectEntryPath(project),
        files:project.files.map(file=>({path:file.path,text:state.fileTexts.get(file.path)??''})),
        ...((project.authoredArtifact?.source_snapshot.root_path??localProjectTreePayloadFromSnapshot(project.portableSnapshot??{})?.root_path)
          ?{root_path:project.authoredArtifact?.source_snapshot.root_path??localProjectTreePayloadFromSnapshot(project.portableSnapshot??{}).root_path}:{})}};
};
const languageSupport=createCurrentProjectLanguageSupport({runtimeBridge,readContext:readMultilangContext,storage:createAuthoredSourceStorage(runtimeBridge)});
let languagePanel;
function loadLanguagePanel(){
  return languagePanel??=import('./multilang/host.js').then(({installMultilangHost})=>{
    if(ownedMenuDisposed)throw Error('닫힌 작업대입니다.');
    return installMultilangHost({
  root:multilangDialog.querySelector('[data-testid="multilang-root"]'),runtimeBridge,
  rememberNativeSave:({projectId,nativeLocator,title}) => {
    try {
      rememberMyWorkProject({projectId,title:title||currentProject().title,source:'native_source',nativeLocator});
      return true;
    } catch (error) {
      pushDiagnostic('W_NATIVE_WORK_LIST_NOT_UPDATED','Native 원문은 저장했지만 내 작업 목록을 갱신하지 못했습니다.','warning');
      return false;
    }
  },
  readContext:readMultilangContext,
});
  }).catch(error=>{languagePanel=null;throw error;});
}
// WO17/A.5: only current, complete owned-source evidence may hide the menu.
const multilangOpenButton=document.querySelector('[data-testid="multilang-open"]');
let ownedMenuKey=null,ownedMenuGeneration=0,ownedMenuDisposed=false;
const readOwnedMenuContext=()=>{
  try{return readMultilangContext();}
  catch(error){
    const message=String(error?.message??error);
    if(error?.name==='SecurityError'||message==='E_PROJECT_RUNTIME_SOURCE_CHANGED'||message.startsWith('E_PROJECT_RUNTIME_SOURCE_CHANGED:'))return null;
    throw error;
  }
};
const ownedMenuContextKey=(context=readOwnedMenuContext())=>{
  if(context===null)return null;
  const {projectId,profile,artifactText,locator,sourceSnapshot}=context;
  return JSON.stringify({projectId,profile,artifactText,locator,sourceSnapshot});
};
const renderOwnedSourceMenu=()=>{
  const checked=languageSupport.getState();
  const owned=checked.status==='verified'?checked.owned_source_languages:null;
  multilangOpenButton.hidden=!(owned?.complete===true&&Number.isInteger(owned.count)&&owned.count>=2);
};
refreshOwnedSourceMenu=()=>{
  if(ownedMenuDisposed)return;
  const context=readOwnedMenuContext();
  if(context===null){
    ownedMenuKey=null;ownedMenuGeneration++;
    // Synchronize the existing provider so the old complete set is discarded.
    languageSupport.getState();
    multilangOpenButton.hidden=true;
    return;
  }
  renderOwnedSourceMenu();
  const key=ownedMenuContextKey(context);
  if(key===ownedMenuKey||context.running)return;
  ownedMenuKey=key;
  const request=++ownedMenuGeneration;
  multilangOpenButton.hidden=true;
  Promise.resolve().then(()=>languageSupport.refresh()).then(()=>{
    if(!ownedMenuDisposed&&request===ownedMenuGeneration&&key===ownedMenuContextKey())renderOwnedSourceMenu();
  }).catch(()=>{
    if(!ownedMenuDisposed&&request===ownedMenuGeneration)multilangOpenButton.hidden=true;
  });
};
const invalidateOwnedSourceMenu=()=>{
  ownedMenuKey=null;ownedMenuGeneration++;
  multilangOpenButton.hidden=true;
  queueMicrotask(refreshOwnedSourceMenu);
};
projectMathSourceListeners.add(invalidateOwnedSourceMenu);
window.addEventListener('pagehide',()=>{
  ownedMenuDisposed=true;ownedMenuGeneration++;
  projectMathSourceListeners.delete(invalidateOwnedSourceMenu);
  refreshOwnedSourceMenu=()=>{};
},{once:true});
refreshOwnedSourceMenu();

multilangOpenButton.addEventListener('click',()=>{
  if(state.runtimeBusy||state.livePump?.in_flight||state.runtimeStatus==='running'){
    pushDiagnostic('E_MULTILANG_PAUSE_REQUIRED','현재 실행을 일시정지한 뒤 다국어 소비 패널을 여세요.','warning');return;
  }
  if(!multilangDialog.open)multilangDialog.show();
  const request=ownedMenuGeneration;
  loadLanguagePanel().then(host=>{
    if(multilangDialog.open&&request===ownedMenuGeneration)host.loadCurrent({quietWhenMissing:true});
  }).catch(error=>pushDiagnostic('E_MULTILANG_OPEN',String(error),'error'));
});
document.querySelector('[data-testid="multilang-close"]').addEventListener('click',()=>multilangDialog.close());
window.addEventListener('pagehide',()=>{languageSupport.dispose();languagePanel?.then(host=>host.dispose()).catch(()=>{});},{once:true});
let logicalPictureShown = false;
workbenchLogicalPresentationState.logicalPanel = createLogicalPresentationPanel({ installLogicalInputPanel, activeSourceText, workbenchAuthoredPanelAccess, nativeSourceAvailable, nativeSourceRequest, renderExecutionControls:()=>{
    renderExecutionControls();notifySelectedTableHost();
    const hasPicture = Boolean(currentLogicalPresentation());
    if (hasPicture !== logicalPictureShown || document.querySelector('[data-testid="course-play"]')?.hidden === false) {
      logicalPictureShown = hasPicture;
      cleanupShell?.refresh();
    }
  }, els, workbenchLogicalPresentationState, state, renderViewPolicy, currentProject, drawPreview, renderSemanticObservations, createNativeProject, prepareLogicalEditorSource, logicalEditorSourceKey, prepareCoursePlay: () => selectProjectInputContract(currentProject()) });
document.querySelector('[data-testid="logical-record-open"]').addEventListener('click', () => {
  const drawer = document.querySelector('[data-testid="logical-record-drawer"]');
  workbenchLogicalPresentationState.logicalPanel.open = true;
  if (!drawer.open) drawer.show();
});
document.querySelector('[data-testid="logical-record-close"]').addEventListener('click', () => {
  const dialog=document.querySelector('[data-testid="logical-record-drawer"]');
  if(workbenchLogicalPresentationState.logicalPanel?.logicalExecution.status().started)workbenchLogicalPresentationState.logicalPanel.logicalExecution.closeViewDialog(dialog);
  else dialog.close();
});
document.querySelector('[data-testid="project-files-open"]').addEventListener('click', () => {
  // 구조를 고칠 수 있는 것은 설치판에서 연 작품뿐이다(requestProjectEdit). 안 되는 단추를 켜 두지 않는다.
  const editable = workbenchProjectRegistryState.nativeProjects.some(item => item.id === state.projectId);
  const actions = document.querySelector('[data-testid="file-actions"]');
  for (const id of ['file-add', 'module-add', 'gaji-bundle-open']) actions.querySelector(`[data-testid="${id}"]`).disabled = !editable;
  let why = actions.querySelector('[data-testid="file-actions-why"]');
  if (!why) { why = document.createElement('p'); why.dataset.testid = 'file-actions-why'; why.dataset.displayKey = 'files.add.installedOnly'; actions.append(why); }
  why.textContent = uiMessage('files.add.installedOnly');
  why.hidden = editable;
  openProgressiveDialog(document.querySelector('[data-testid="project-files-dialog"]'));
});
document.querySelector('[data-testid="project-files-close"]').addEventListener('click', () => document.querySelector('[data-testid="project-files-dialog"]').close());

document.querySelector('[data-testid="first-steps-input-contract"]').addEventListener('click',async()=>{
  const projectId=state.projectId,row=currentProject().course;
  if (!row?.binding_file) return;
  const read=async file=>{
    const response=await fetch(new URL(`${row.asset_root}${file}`,location.href));
    if(!response.ok)throw new Error(`E_FIRST_STEPS_ASSET: 학습 입력 자료를 읽을 수 없습니다 (${response.status}).`);
    return response.text();
  };
  try {
    const [bindingJson,actionsJson]=await Promise.all([read(row.binding_file),read('입력/action_map.json')]);
    if(state.projectId!==projectId)throw new Error('E_FIRST_STEPS_CHANGED: 학습 원문이 바뀌었습니다. 다시 선택하세요.');
    await workbenchLogicalPresentationState.logicalPanel.logicalExecution.selectContract({bindingJson,actionsJson,capacity:128});
  } catch(error){pushDiagnostic('E_FIRST_STEPS_INPUT',String(error),'error');renderAll();}
});

// V6 first vertical: one fixed proposal, editor CAS only, explicit existing save/run.
const coCreationAdapter=createEditorCoCreationAdapter({
  readCompletedRuns:()=>completedSceneHost ? completedSceneHost.list() : completedRunSelection.list(),
  selectCompletedRunPair:(a,b)=>completedSceneHost.choose(a,b),
  readContext:()=>{
    const project=currentProject(),projectSource=currentVirtualProjectSource(project);
    const documentId=activeFile().path, source=state.fileTexts.get(documentId);
    if(typeof source!=='string'||coCreationDisplayText(source)!==els.sourceEditor.value)
      throw Error('화면과 프로젝트 원문이 다릅니다. 현재 문서를 다시 확인하세요.');
    return {projectId:project.id,documentId,source,
      profile:workbenchSourceProfile(project),projectSource,
      // Editor-local token, not authored identity or persistent source revision.
      revision:JSON.stringify([coCreationEditEpoch,project.id,activeFile().path,
        workbenchSourceProfile(project),project.authoredArtifact?.authored_identity?.logical_dependency_id??'',projectSource])};
  },
  assertCanEdit:()=>{if(els.sourceEditor.readOnly||sourceReadinessViewOnly())throw Error('현재 원문은 편집할 수 없습니다.');},
  replaceSource:source=>{
    const projectId=state.projectId, documentId=activeFile().path;
    if(source===state.fileTexts.get(documentId))return;
    if(coCreationExactEdit)throw Error('원문 교체가 이미 진행 중입니다.');
    coCreationApplying=true;
    try{
      coCreationEditEpoch++;
      coCreationExactEdit={projectId,documentId,source};
      els.sourceEditor.value=source;
      els.sourceEditor.dispatchEvent(new Event('input',{bubbles:true}));
      if(state.projectId!==projectId||activeFile().path!==documentId||state.fileTexts.get(documentId)!==source)
        throw Error('정확한 원문 교체를 확인할 수 없습니다. 현재 문서를 확인하세요.');
    }finally{coCreationExactEdit=null;coCreationApplying=false;}
  },
  validateProject:source=>runtimeBridge.prepareProjectLink(source,'',true,true),
});
coCreationFlow=createCoCreation({...coCreationAdapter,provider:fixedSpeedSuggestion});
const coCreationRoot=document.createElement('details');
coCreationRoot.dataset.testid='co-creation';
coCreationRoot.style.cssText='flex:0 0 auto;max-height:18vh;overflow:auto;box-sizing:border-box;padding:0.5rem;border:1px solid #8b8b8b';
const coCreationSummary=document.createElement('summary');coCreationSummary.textContent='고정 제안 체험 · AI 미연결';coCreationRoot.append(coCreationSummary);
for(const example of [
  {label:'배달 로봇 예제 열기',testid:'co-creation-open-robot',directory:'./co_creation/배달로봇/'},
  {label:'원 그림 예제 열기',testid:'co-creation-open-circle',directory:'../../first_steps_rc1/course36/23/'},
]) {
  const button=document.createElement('button');button.type='button';button.textContent=example.label;button.dataset.testid=example.testid;
  button.addEventListener('click',async()=>{
    button.disabled=true;
    const openingContext=JSON.stringify([coCreationEditEpoch,state.projectId,state.activeFilePath]);
    try{
      const files=await Promise.all(['root.ddn','main.ddn'].map(async path=>{
        const response=await fetch(new URL(example.directory+path,import.meta.url));
        if(!response.ok)throw Error(`DDN 예제 원문을 열 수 없습니다: ${path}`);
        return new File([await response.arrayBuffer()],path,{type:'text/plain'});
      }));
      if(openingContext!==JSON.stringify([coCreationEditEpoch,state.projectId,state.activeFilePath]))throw Error('예제를 여는 동안 원문이나 작품이 바뀌었습니다. 다시 여세요.');
      await ddnWorkOpen.openFiles(files,{rootPath:'root.ddn',entryPath:'main.ddn'});
      coCreationRoot.open=true;
    }catch(error){pushDiagnostic('E_CO_CREATION_OPEN',String(error?.message??error),'error');renderAll();}
    finally{button.disabled=false;}
  });
  coCreationRoot.append(button);
}
const coCreationGuide=document.createElement('a');coCreationGuide.href=new URL('./co_creation/첫걸음.md',import.meta.url).href;coCreationGuide.target='_blank';coCreationGuide.rel='noopener';coCreationGuide.textContent='첫걸음 읽기';coCreationRoot.append(coCreationGuide);
const coCreationBody=document.createElement('div');coCreationRoot.append(coCreationBody);
const unmountCoCreationPanel = mountCoCreationPanel(coCreationBody,coCreationFlow);
const completedSceneRoot = document.createElement('section');
completedSceneRoot.dataset.testid = 'completed-scene-host';
coCreationBody.append(completedSceneRoot);
completedSceneHost = installCompletedSceneHost(completedSceneRoot, {
  selectionRoot: coCreationBody.querySelector('[data-testid="completed-run-selection"]'),
  selection: completedRunSelection,
  canonicalForFrame: snapshot => buildCommittedFrameCanonicalViewPayloads(snapshot.run, snapshot.frame),
  semanticForFrame: snapshot => buildCommittedSemanticViewPayload({
    project: snapshot.project, run: snapshot.run, frame: snapshot.frame, viewConfig: snapshot.viewConfig,
    canonicalViewPayloads: buildCommittedFrameCanonicalViewPayloads(snapshot.run, snapshot.frame),
    canonicalViewHistory: buildCommittedCanonicalViewHistory(snapshot.run, snapshot.frame, snapshot.project.primaryView),
  }),
  selectOutput: selectCommittedOutputView,
  renderSpace2d: renderSpace2dCanvas2d,
});
window.addEventListener('pagehide', () => {
  completedSceneHost.dispose(); unmountCoCreationPanel();
}, { once: true });
for(const pre of coCreationBody.querySelectorAll('pre'))pre.style.cssText='max-height:8rem;overflow:auto;white-space:pre-wrap;overflow-wrap:anywhere';
els.sourceEditor.closest('section')?.append(coCreationRoot);
// Independent ordinary Worker: no Native locator, source-save, or world grant.
const temporaryRunRoot=document.createElement('details');
temporaryRunRoot.style.cssText='margin:12px 0;padding:12px;border:1px solid var(--line,#ccc);max-width:100%;overflow-wrap:anywhere';
worldNamesRow=document.createElement('p');
worldNamesRow.hidden=true;
worldNamesRow.style.overflowWrap='anywhere';
document.querySelector('[data-testid="workbench-layout"]').after(worldNamesRow,temporaryRunRoot);
// "편집판만 임시 실행"과 설정값 실행은 실행 단추를 거치지 않으므로 여기서 먼저 남긴다.
let copiedForClick = null;
document.addEventListener('click', async event => {
  const action = event.target.closest?.('[data-temp="start"],[data-testid="inquiry-run"]');
  if (!action || !workCopies || copiedForClick === action) return;
  event.preventDefault(); event.stopImmediatePropagation();
  if (action.disabled || !await workCopies.before('run')) return;
  copiedForClick = action;
  try { action.click(); } finally { copiedForClick = null; }
}, true);
document.querySelector('[data-testid="editor-run"]').onclick=()=>{
  temporaryRunRoot.open=true;
  temporaryRunRoot.querySelector('[data-temp="start"]').click();
  if (!matchMedia('(max-width:720px)').matches) {
    // The result is already beside the source. Reset only its own pane.
    const resultPanel = temporaryRunRoot.closest('[data-testid="bogae-panel"]');
    if (resultPanel) resultPanel.scrollTop = 0;
  }
  // Mobile result navigation is performed by the shell after completion.
};
let oneRunControls = null;
// The value shown on a setup slider is the value of the next run. A slider moved before
// the source was edited is not used: the source then decides the value again.
let movedSetupEpoch = null, setupMoves = {};
const shownSetupControls = project => {
  const model = state.projectControls;
  if (movedSetupEpoch !== coCreationEditEpoch || model?.project_id !== project.id || !model.controls?.length) return null;
  return buildSetupRecipe(model, model.control_values)?.controls ?? null;
};
const changedSetupValues = controls => controls.filter(({ name, value }) =>
  state.projectControls?.controls?.find(control => control.name === name)?.value !== value);
function showSetupPresentation() {
  const list = els.setupControlList;
  if (!list) return;
  const r = setupPresentationRecord;
  const current = r && !r.currentEditorDifferent && r.context?.projectId === state.projectId
    && r.context?.documentId === activeFile()?.path && r.context?.source === els.sourceEditor.value;
  const frame = current && r.status === 'completed' ? r.frames?.at(-1) : null;
  const lang = document.documentElement.dataset.displayLocale || 'ko';
  const labels = ({
    ko: ['이번 실행', '다음 실행', '마지막 날', '마지막 마디'],
    en: ['This run', 'Next run', 'Last day', 'Last step'],
    ja: ['今回の実行', '次の実行', '最終日', '最後のステップ'],
  })[lang] ?? ['이번 실행', '다음 실행', '마지막 날', '마지막 마디'];
  const controls = current ? r.context.controls ?? [] : [];
  const values = null;
  for (const slider of list.querySelectorAll('input[data-control-name]')) {
    const label = slider.closest('label');
    if (!label) continue;
    let note = label.querySelector('[data-run-values]');
    const name = slider.dataset.controlName;
    const value = controls.find(c => c.name === name)?.value ?? values?.[name];
    if (value == null) { note?.remove(); continue; }
    if (!note) {
      note = document.createElement('span');
      note.dataset.runValues = '';
      note.style.cssText = 'display:block;grid-column:1/-1;min-width:0;overflow-wrap:anywhere;white-space:normal;line-height:1.45';
      label.append(note);
    }
    note.lang = lang;
    const text = labels[0] + ' ' + value + ' · ' + labels[1] + ' ' + slider.value;
    if (note.textContent !== text) note.textContent = text;
  }
  const old = document.querySelector('[data-run-ending]');
  const table = frame?.public_observation_table_projection?.tables?.[0];
  const row = table?.rows?.at(-1);
  const day = table?.columns?.findIndex(c => c.identity?.name === '날');
  const cell = day >= 0 ? row?.cells?.[day] : null;
  const last = frame?.output_display?.rows?.at(-1);
  const end = last && last.madi === frame?.tick_id && typeof last.text === 'string' ? last.text.trim() : '';
  if (!frame || !row || (!cell && !end)) { old?.remove(); return; }
  const text = (cell ? labels[2] + ' ' + (cell.value_text ?? cell.value_canon) : labels[3] + ' ' + (frame.tick_id + 1))
    + (end ? ' · ' + end : '');
  const title = old ?? document.createElement('strong');
  title.lang = lang;
  title.dataset.runEnding = '';
  title.style.cssText = 'display:block;overflow-wrap:anywhere;white-space:normal;line-height:1.45';
  if (title.textContent !== text) title.textContent = text;
  if (!old) list.after(title);
}
document.addEventListener('ddn-display-locale-change', showSetupPresentation);
els.setupControlList?.addEventListener('input', ({ target }) => {
  movedSetupEpoch = coCreationEditEpoch;
  if (target.dataset.controlName) setupMoves[target.dataset.controlName] = target.valueAsNumber;
  showSetupPresentation();
  temporaryEditorRun?.contextChanged();
  if (activeRun()) {
    syncLivePastResult();
    renderRunMetadata(currentProject());
    renderExecutionControls();
    cleanupShell?.refresh();
  }
});
const readTemporaryEditorContext=()=>{
  const project=currentProject(),documentId=activeFile().path,source=state.fileTexts.get(documentId);
  if(typeof source!=='string'||coCreationDisplayText(source)!==els.sourceEditor.value)throw Error('화면과 실제 원문이 다릅니다.');
  if(state.nextInput&&!queuedInputBindingValid(state.nextInput,inputSnapshotRequestBinding(project,source)))throw Error('E_INPUT_SNAPSHOT_BINDING_REQUIRED');
  const projectSource=currentVirtualProjectSource(project);
  const recipe=state.pendingRecipe?.project_id===project.id&&state.pendingRecipe?.authoring_plan_hash===state.projectControls?.authoring_plan_hash?state.pendingRecipe:null;
  const controls = oneRunControls ?? shownSetupControls(project) ?? recipe?.controls ?? [];
  const panel = workbenchAuthoredPanelAccess.current;
  const nominalSourceArtifactText = panel.getNominalSourceArtifact();
  const registeredSourceArtifactText = workbenchSourceProfile(project)==='v1-core-v25-ja-base-r1'
    ? panel.getRegisteredSourceArtifact() : '';
  const savedProjectArtifactText = panel.hasNativeSourceContext() && !panel.hasSourceEdits()
    && (state.persistenceStatus?.mode === 'source_only' || panel.nativeSourceRunOptions().nativeSourceFirstRetry)
    ? panel.getRunProjectArtifact() : '';
  const bookKeys=project.files.length===1&&!project.logicalInput&&!projectSource?.root_path&&
    !registeredSourceArtifactText&&!savedProjectArtifactText&&readsPhysicalKeys(source);
  const captured={bookKeys,projectId:project.id,documentId,source,profile:workbenchSourceProfile(project),projectSource,
    savedModelSelection:panel.readAdmittedModelSelection?.()??null,
    portableJ1Tree:isPortableJ1Tree(project,projectSource),nominalSourceArtifactText,registeredSourceArtifactText,
    registeredProjectArtifactText:registeredSourceArtifactText?panel.getArtifactText():'',
    projectArtifactText:savedProjectArtifactText||(project.directDdnArtifactText??(project.sourceOnlyFreshExecution&&project.authoredArtifact?.source_snapshot?.root_path?JSON.stringify(project.authoredArtifact):null)),
    revision:JSON.stringify([coCreationEditEpoch,project.id,documentId,source,projectSource,nominalSourceArtifactText]),
    setupValues:JSON.stringify(changedSetupValues(controls)),
    initialInput:state.nextInput?{keys:state.nextInput.keys,lastKey:state.nextInput.lastKey,px:state.nextInput.px,py:state.nextInput.py,dt:state.nextInput.dt,dtText:state.nextInput.dtText}:null,
    controls,bogaeEntry:document.querySelector('[data-testid="bogae-entry"]').value.trim(),
    running:Boolean(state.runtimeBusy||state.livePump?.in_flight||state.runtimeStatus==='running')};
  captured.binaryInput=pngProductHost?.captureFor(captured)??null;return captured;
};
const currentModelComparison=createCurrentModelComparison({readContext:readTemporaryEditorContext});
let modelComparisonReturnFocus=null;
const modelCompareOpen=document.createElement('button');modelCompareOpen.type='button';
modelCompareOpen.dataset.testid='model-run-compare-open';modelCompareOpen.textContent='두 실행 비교';modelCompareOpen.hidden=true;
modelCompareOpen.onclick=()=>{
  const pair=currentModelComparison.pair();
  if(!pair){modelCompareOpen.hidden=true;completedSceneHost.clearCurrentModels();return;}
  try { completedSceneHost.chooseCurrentModels(...pair); }
  catch(error){modelCompareOpen.hidden=true;completedSceneHost.clear();pushDiagnostic('E_MODEL_COMPARISON',String(error?.message??error),'error');return;}
  modelComparisonReturnFocus=modelCompareOpen;coCreationRoot.open=true;
  showMobileCoCreation({force:true});
  completedSceneRoot.scrollIntoView({block:'start'});
};
let showCourseOutput = () => {};
let showInquiry = () => {};
let showEventCompare = () => {};
let showMotion = () => {};
let showTestimony = () => {};
// 막지는 않지만 알아 둘 일(W_…). 실행을 누를 때 살펴 원문 아래에 보이고, 작품을 나눌 때 한 번 더 말한다.
const sourceNotices = async (source, path, profile) => (await runtimeBridge.sourceAnalysis({
  source_text: source, path, analysis_generation: 0, source_profile_identity: profile,
})).diagnostics.filter(item => item.severity === 'warning' && item.code.startsWith('W_'));
function currentRunNoticeMatches() {
  const project=currentProject();
  return runNotices.project===project.id && runNotices.path===activeFile().path
    && runNotices.profile===workbenchSourceProfile(project)
    && state.fileTexts.get(runNotices.path)===runNotices.source
    && els.sourceEditor.value===coCreationDisplayText(runNotices.source);
}
const noticeRun = context => {
  if (context.projectSource || context.registeredSourceArtifactText || context.nominalSourceArtifactText) {
    runNotices={items:[]};showWorldNames(worldNamesRow,'');return;
  }
  if (runNotices.revision===context.revision && runNotices.profile===context.profile) return;
  const mine = runNotices = { project:context.projectId, path:context.documentId, source:context.source,
    revision:context.revision, profile:context.profile, items:[] };
  showWorldNames(worldNamesRow,'');
  return inspectWorldNames(runtimeBridge,context.source,context.documentId,context.profile,
    document.documentElement.dataset.displayLocale).then(({items,line}) => {
    if (mine !== runNotices || !currentRunNoticeMatches()) return;
    mine.items=items;mine.line=line;
    renderDiagnostics();
    showWorldNames(worldNamesRow,line);
    cleanupShell?.refresh();
  }, () => {}); // 살피지 못하면 알리지 않을 뿐, 실행은 그대로 한다
};
const currentRunNotices = () => currentRunNoticeMatches() ? runNotices.items : [];
// Inspect the same source snapshot as execution, without starting a run.
els.projectVerificationOpen?.addEventListener('click', () => {
  if (!els.sourceEditor.value.trim() || state.runtimeBusy) return;
  try { noticeRun(readTemporaryEditorContext()); }
  catch { /* A changing editor has no stable snapshot to inspect. */ }
});
let runningShellRecord = null;
temporaryEditorRun=mountTemporaryEditorRun(temporaryRunRoot,{readCourseLimit:currentLessonMadiLimit,onChanged:record=>{
  setupPresentationRecord = record;
  showSetupPresentation();
  if (record?.status === 'running') noticeRun(record.context);
  if (record && pastResultIsLive) placePastResult(false);
  copyResults.observe(record);
  showCourseOutput(record);
  showInquiry(record);
  showEventCompare(record);
  showMotion(record);
  showTestimony(record);
  const stopNotice = document.querySelector('[data-testid="temporary-stop-notice"]');
  const current = record && !record.currentEditorDifferent && record.context?.projectId === state.projectId;
  const frame = current && record.status === 'completed' ? record.frames?.at(-1) : null;
  const alerts = frame?.promise_alerts ?? (current && record.status === 'completed' ? record.sourceOnlyResult?.promise_alerts : null);
  const message = current ? record.watchdogNotice || (record.status === 'cancelled' ? record.notice : '') : '';
  stopNotice.textContent = [message, ...(Array.isArray(alerts) ? alerts.filter(text => typeof text === 'string' && text.trim()) : [])].filter(Boolean).join('\n');
  stopNotice.style.whiteSpace = 'pre-line';
  stopNotice.hidden = !stopNotice.textContent;
  completedRunSelection.captureModelRun(record);
  currentModelComparison.observe(record);
  modelCompareOpen.hidden=!currentModelComparison.pair();
  completedSceneHost.clearCurrentModels();
  const running=record?.status==='running';
  if(temporaryEditorRunning!==running){
    temporaryEditorRunning=running;
    renderExecutionControls();
  }
  notifyPngProduct();
  // Progress notifications do not change the shell while the same source is running.
  const sameRun = running && runningShellRecord && record.id === runningShellRecord.id &&
    record.currentEditorDifferent === runningShellRecord.currentEditorDifferent &&
    record.onlySetupMoved === runningShellRecord.onlySetupMoved &&
    record.context.revision === runningShellRecord.context.revision;
  runningShellRecord = running ? record : null;
  if (!sameRun) cleanupShell?.refresh();
},onDiagnosticSource:(location,context)=>{
  const path=location.source_path;
  const captured=context.projectSource?.files.find(file=>file.path===path)?.utf8_text
    ??(!context.projectSource&&path===context.documentId?context.source:undefined);
  if(currentProject().id!==context.projectId||state.fileTexts.get(path)!==captured)return;
  const selection=textareaSelectionForUtf8Span(captured,location.source_span);
  if(!selection||!currentProject().files.some(file=>file.path===path))return;
  // Use the existing view action so a narrow/full viewing layout cannot
  // leave a correctly selected diagnostic hidden outside the source pane.
  document.querySelector('[data-testid="mode-ddn-main"]')?.click();
  selectFile(path);
  if(activeFile().path!==path||els.sourceEditor.value!==coCreationDisplayText(captured))return;
  els.sourceEditor.focus();
  els.sourceEditor.setSelectionRange(selection.start,selection.end);
  els.sourceEditor.scrollIntoView({block:'nearest'});
},readContext:readTemporaryEditorContext});
showCourseOutput = mountCourseOutputView(temporaryRunRoot);
showInquiry = mountInquiryComparison(temporaryRunRoot);
showTestimony = withViewSwitch(temporaryRunRoot, 'testimony-view', mountTestimonyView(temporaryRunRoot));
showMotion = withViewSwitch(temporaryRunRoot, 'motion-view', mountMotionView(temporaryRunRoot));
showEventCompare = withViewSwitch(temporaryRunRoot, 'event-compare', mountEventCompare(temporaryRunRoot));
document.querySelector('[data-testid="workbench-layout"]').before(els.setupControls);
document.querySelector('[data-testid="inquiry-run"]').addEventListener('click', async event => {
  const action = event.currentTarget;
  const model = state.projectControls;
  if (action.disabled || temporaryEditorRunning || model.project_id !== state.projectId || !model.controls.length) return;
  if (activeRun()?.frames?.length || !usesEditorRun(workbenchAuthoredPanelAccess.current)) {
    if (state.runtimeBusy || state.runtimeStatus === 'running') return;
    movedSetupEpoch = coCreationEditEpoch;
    if (executionControlPolicy(state.executionLifecycle, executionLifecycleContext()).canResume) await stopRun();
    await startRun();
    return;
  }
  const values = Object.fromEntries([...els.setupControlList.querySelectorAll('input[data-control-name]')]
    .map(input => [input.dataset.controlName, input.valueAsNumber]));
  const recipe = buildSetupRecipe(model, values);
  if (!recipe) return;
  temporaryRunRoot.open = true;
  action.disabled = true;
  try {
    oneRunControls = recipe.controls;
    // start captures readContext synchronously; the pending regular recipe is untouched.
    const result = temporaryEditorRun.start(temporaryEditorRun.readRequestedMadi());
    oneRunControls = null;
    await result;
    temporaryRunRoot.querySelector('summary').focus();
  } catch (error) {
    temporaryRunRoot.querySelector('[data-temp="status"]').textContent = error.message;
  } finally {
    oneRunControls = null;
    action.disabled = false;
  }
});
mountSaveMenu({ readFile: () => ({ name: activeFile().path.split('/').at(-1), count: currentProject().files.length }) });
mountWorkShare(() => {
  const project = currentProject();
  if (project.files.length !== 1 || project.directDdnArtifactText || project.authoredArtifact) {
    throw new Error(uiMessage('share.oneFile'));
  }
  const context = coCreationAdapter.read();
  const notices = async () => {
    const [{ easyDiagnostic }, items] = await Promise.all([import('./diagnostic_display.js'), sourceNotices(context.source, context.documentId, workbenchSourceProfile(project))]);
    return items.map(item => easyDiagnostic(item.code, item.message, document.documentElement.dataset.displayLocale ?? 'ko'));
  };
  const profile = workbenchSourceProfile(project);
  if (!context.source.trim()) throw new Error(uiMessage('share.empty'));
  if (profile === 'v1-core-v25' && /^#!日本語(?:\r?\n|$)/u.test(context.source)) throw new Error(uiMessage('share.openJapanese'));
  if (!['v1-core-v25', 'v1-core-v25-ja-base-r1'].includes(profile)) throw new Error(uiMessage('share.profile'));
  return { key: JSON.stringify([context.revision, profile]), notices, payload: { source: context.source,
    path: project.id.startsWith('새작품_') ? sourceDownloadName(context.documentId, project) : context.documentId,
    profile } };
});
temporaryRunRoot.querySelector('[data-temp="status"]').after(modelCompareOpen);
temporaryRunRoot.querySelector('[data-temp="madi-bar"]').before(pastResult.panel);
temporaryRunRoot.addEventListener('ddn-shown-madi', event => pastResult.show(event.detail));
temporaryRunRoot.addEventListener('ddn-view-madi', event => pastResult.look(event.detail));
window.addEventListener('pagehide',()=>{currentModelComparison.dispose();completedSceneHost.clear();temporaryEditorRun.dispose();},{once:true});
const pngRoot=document.createElement('details');pngRoot.dataset.testid='png-product-host';
const pngSummary=document.createElement('summary');pngSummary.dataset.displayKey='work.view.png';pngSummary.textContent=uiMessage('work.view.png');pngRoot.append(pngSummary);pngRoot.style.cssText='flex:0 1 auto;min-height:0;max-height:60%;overflow:auto;padding:8px;box-sizing:border-box';document.querySelector('[data-testid="bogae-panel"]').append(pngRoot);
pictureValues=mountValuesPanel(pngRoot,{events:temporaryRunRoot,readRun:()=>{
  // 고친 원문을 바로 돌린 칸이 보이면 그 실행, 아니면 작품의 실행에서 지금 보고 있는 장면.
  const direct=temporaryEditorRun.snapshot();
  if(!pastResultIsLive&&direct?.frames?.length)return direct;
  const run=activeRun(),frame=activeFrame();
  return frame?{id:run.run_id,frames:[frame.wasm_state]}:null;
}});
pngProductHost=mountPngProductHost(pngRoot,{readRun:()=>temporaryEditorRun.snapshot(),
  readContext:()=>{const c=coCreationAdapter.read(),project=currentProject();return {...c,profile:workbenchSourceProfile(project),projectArtifactText:project.directDdnArtifactText??null,projectSource:currentVirtualProjectSource(project)};},
  subscribeState:listener=>{pngProductListeners.add(listener);return()=>pngProductListeners.delete(listener);},onInputChanged:syncPngSelector});
temporaryRunRoot.querySelector('[data-temp="cancel"]').addEventListener('click',()=>pngProductHost.retireRun());
window.addEventListener('pagehide',()=>{pngProductHost.dispose();pngProductListeners.clear();},{once:true});
let mathProductContextEpoch=0,mathProductContextKey='';
function readMathProductContext(){
  const c=coCreationAdapter.read(),profile=workbenchSourceProfile(currentProject());
  const key=JSON.stringify([c.projectId,c.documentId,c.revision,c.source,profile]);
  if(key!==mathProductContextKey){mathProductContextKey=key;mathProductContextEpoch++;}
  return {projectId:c.projectId,path:c.documentId,sourceText:c.source,generation:mathProductContextEpoch,profile,
    running:Boolean(state.runtimeBusy||state.livePump?.in_flight||state.runtimeStatus==='running')};
}
const mathToolbar=document.querySelector('[data-testid="cleanup-extension-tools"]');
const mathButton=document.createElement('button');
mathButton.type='button';mathButton.dataset.testid='math-workbench-r5-open';mathButton.textContent='수학 작업대';
mathToolbar.append(mathButton);
let mathClosed=false;
mathButton.onclick=async()=>{
  const opening=readMathProductContext();
  mathButton.disabled=true;
  try {
    const {installMathWorkbenchProductHost}=await import('./math_workbench_product_host.mjs');
    if(mathClosed||JSON.stringify(opening)!==JSON.stringify(readMathProductContext()))return;
    mathWorkbenchProductHost=installMathWorkbenchProductHost({toolbar:mathToolbar,opener:mathButton,readContext:readMathProductContext,
  readProjectSource:()=>currentVirtualProjectSource(currentProject()),
  applySource:(expected,text)=>{
    const c=readMathProductContext();if(!expected||['projectId','path','generation','sourceText','profile'].some(k=>c[k]!==expected[k]))throw Error('원문·의존 판본이 바뀌어 적용하지 않았습니다.');
    const result=coCreationAdapter.compareAndSet(coCreationAdapter.read(),text);if(!result.ok)throw Error('현재 원문 비교 후 적용이 거부됐습니다.');return readMathProductContext();
  },
  saveSource:async expected=>{
    const c=readMathProductContext();if(['projectId','path','generation','sourceText','profile'].some(k=>c[k]!==expected[k]))throw Error('저장 전 현재 원문이 바뀌었습니다.');
    await saveProjectSnapshot();const p=state.persistenceOperation,current=readMathProductContext();
    if(p?.phase!=='saved'||current.path!==expected.path||current.sourceText!==expected.sourceText)throw Error('현재 원문 저장 완료를 확인하지 못했습니다.');
    return {outcome:p.outcome,generation:p.generation};
  }});
    mathWorkbenchProductHost.open();
  }catch(error){pushDiagnostic('E_MATH_OPEN',String(error),'error');}
  finally{mathButton.disabled=false;}
};
window.addEventListener('pagehide',()=>{mathClosed=true;mathWorkbenchProductHost?.dispose();},{once:true});
// 개발자 보기의 글은 한국어로 만들어진다. 다른 말씨로 볼 때만 표를 받아 옮긴다.
{const output=temporaryRunRoot.querySelector('[data-temp="output"]');output.dataset.displayLabelKey='output';output.setAttribute('aria-label',uiMessage('output'));
let asked=false;
const translateDeveloperTexts=()=>{
  if(asked||(document.documentElement.dataset.displayLocale??'ko')==='ko')return;asked=true;
  import('./locales/developer_texts.mjs').then(texts=>texts.installDeveloperTexts(document,[coCreationRoot,pngRoot,
    ...document.querySelectorAll('[data-testid="temporary-developer-view"],[data-testid="cleanup-extension-tools"],.first-steps-documents')]),()=>{asked=false;});
};
document.addEventListener('ddn-display-locale-change',translateDeveloperTexts);setTimeout(translateDeveloperTexts,0);}


// BOGAE_MOBILE_DIALOG_BEGIN — private UI lifetime, no observation production.
const coCreationMobileHome=document.createComment('co-creation home');
coCreationRoot.before(coCreationMobileHome);
const coCreationMobileDialog=document.createElement('dialog');
coCreationMobileDialog.className='workbench-drawer';
coCreationMobileDialog.dataset.testid='co-creation-mobile-dialog';
coCreationMobileDialog.setAttribute('aria-labelledby','co-creation-mobile-title');
const coCreationMobileScopedStyle=document.createElement('style');
coCreationMobileScopedStyle.textContent=`
[data-testid="co-creation-mobile-dialog"] { grid-template-columns:minmax(0,1fr); }
[data-testid="co-creation-mobile-dialog"] > * { min-width:0; max-width:100%; box-sizing:border-box; }
[data-testid="co-creation-mobile-dialog"] > .drawer-header > button { flex-shrink:0; min-width:44px; }
[data-testid="co-creation-mobile-dialog"] > [data-testid="co-creation"] { width:100%; overflow-wrap:anywhere; }
[data-testid="co-creation-mobile-dialog"] select { min-width:0; max-width:100%; box-sizing:border-box; }
[data-testid="co-creation-mobile-dialog"] pre { max-width:100%; overflow-wrap:anywhere; white-space:pre-wrap; box-sizing:border-box; }
[data-testid="co-creation-mobile-dialog"] [data-completed-pair-view] { display:grid; grid-template-columns:minmax(0,1fr); }
[data-testid="co-creation-mobile-dialog"].model-comparison-dialog { width:min(1180px,calc(100vw - 24px)); max-width:calc(100vw - 24px); }
[data-testid="co-creation-mobile-dialog"].model-comparison-dialog [data-completed-model-pair] { display:grid; }
[data-completed-model-observation] table { width:max-content; min-width:100%; }
[data-completed-model-observation] th, [data-completed-model-observation] td { white-space:nowrap; overflow-wrap:normal; word-break:normal; }
[data-testid="co-creation-mobile-dialog"].model-comparison-dialog [data-completed-model-pair] > p,
[data-testid="co-creation-mobile-dialog"].model-comparison-dialog [data-completed-model-times] { grid-column:1/-1; }
@media(min-width:900px){
  [data-testid="co-creation-mobile-dialog"].model-comparison-dialog [data-completed-model-pair] { grid-template-columns:minmax(0,1fr) minmax(0,1fr); }
  [data-testid="co-creation-mobile-dialog"].model-comparison-dialog [data-completed-model-times] > div { display:grid; grid-template-columns:minmax(0,1fr) minmax(0,1fr); gap:12px; }
}

`;
document.head.append(coCreationMobileScopedStyle);
const coCreationMobileHeader=document.createElement('header');
coCreationMobileHeader.className='drawer-header';
const coCreationMobileTitle=document.createElement('h2');
coCreationMobileTitle.id='co-creation-mobile-title';
coCreationMobileTitle.textContent='실행 비교 · 수정 후보';
const coCreationMobileClose=document.createElement('button');
coCreationMobileClose.type='button';coCreationMobileClose.textContent='닫기';
coCreationMobileClose.setAttribute('aria-label','실행 비교와 수정 후보 닫기');
coCreationMobileClose.style.minHeight='44px';
coCreationMobileHeader.append(coCreationMobileTitle,coCreationMobileClose);
coCreationMobileDialog.append(coCreationMobileHeader);
document.body.append(coCreationMobileDialog);
const coCreationMobileMedia=matchMedia('(max-width:720px)');
const coCreationMobileStyle={maxHeight:coCreationRoot.style.maxHeight,overflow:coCreationRoot.style.overflow};
let coCreationMobileDisposed=false;
function showMobileCoCreation({force=false}={}){
  if(coCreationMobileDisposed || (!force&&!coCreationMobileMedia.matches) || !coCreationRoot.open
    || coCreationMobileDialog.open || document.querySelector('dialog[open]'))return;
  coCreationSummary.hidden=true;
  coCreationRoot.style.maxHeight='none';coCreationRoot.style.overflow='visible';
  coCreationMobileDialog.append(coCreationRoot);
  coCreationMobileDialog.classList.toggle('model-comparison-dialog',force);
  coCreationMobileTitle.textContent=force?'두 모형 실행 비교':'실행 비교 · 수정 후보';
  coCreationMobileDialog.showModal();coCreationMobileClose.focus();
}
function restoreMobileCoCreation(returnFocus=true){
  if(coCreationMobileHome.parentNode)coCreationMobileHome.after(coCreationRoot);
  coCreationRoot.style.maxHeight=coCreationMobileStyle.maxHeight;
  coCreationRoot.style.overflow=coCreationMobileStyle.overflow;
  coCreationRoot.open=false;coCreationSummary.hidden=false;
  coCreationMobileDialog.classList.remove('model-comparison-dialog');coCreationMobileTitle.textContent='실행 비교 · 수정 후보';
  if(returnFocus && modelComparisonReturnFocus?.isConnected)modelComparisonReturnFocus.focus({preventScroll:true});
  else if(returnFocus && coCreationSummary.isConnected)coCreationSummary.focus({preventScroll:true});
  modelComparisonReturnFocus=null;
}
const coCreationMobileClosed=()=>restoreMobileCoCreation();
coCreationMobileClose.addEventListener('click',()=>coCreationMobileDialog.close());
coCreationRoot.addEventListener('toggle',showMobileCoCreation);
coCreationMobileMedia.addEventListener('change',showMobileCoCreation);
coCreationMobileDialog.addEventListener('close',coCreationMobileClosed);
window.addEventListener('pagehide',()=>{
  if(coCreationMobileDisposed)return;coCreationMobileDisposed=true;
  coCreationRoot.removeEventListener('toggle',showMobileCoCreation);
  coCreationMobileMedia.removeEventListener('change',showMobileCoCreation);
  coCreationMobileDialog.removeEventListener('close',coCreationMobileClosed);
  if(coCreationMobileDialog.open)coCreationMobileDialog.close();
  restoreMobileCoCreation(false);coCreationMobileDialog.remove();coCreationMobileHome.remove();coCreationMobileScopedStyle.remove();
},{once:true});
showMobileCoCreation();
// BOGAE_MOBILE_DIALOG_END


function currentTemporaryExecutionDiagnostics() {
  const run=temporaryEditorRun?.snapshot();
  if(run?.status!=='failed'||run.currentEditorDifferent)return [];
  const project=currentProject(),path=activeFile().path,source=state.fileTexts.get(path),captured=run.context;
  if(typeof source!=='string'||captured.projectId!==project.id||captured.documentId!==path
    ||captured.source!==source||coCreationDisplayText(source)!==els.sourceEditor.value
    ||captured.profile!==workbenchSourceProfile(project))return [];
  const revision=JSON.stringify([coCreationEditEpoch,project.id,path,source,currentVirtualProjectSource(project),
    workbenchAuthoredPanelAccess.current.getNominalSourceArtifact()]);
  if(captured.revision!==revision)return [];
  // ExecutionDiagnostic JSON is the same failed attempt's machine response,
  // not a SourceAnalysis snapshot or a position parsed from human wording.
  let diagnostic;try{diagnostic=JSON.parse(run.error);}catch{return [];}
  const span=diagnostic?.source_span;
  if(typeof diagnostic?.code!=='string'||typeof diagnostic.message!=='string'||diagnostic.source_path!==path)return [];
  if(span==null)return [{...diagnostic,path,severity:'error'}];
  if(!Number.isSafeInteger(span.start)||!Number.isSafeInteger(span.end)
    ||span.start<0||span.end<span.start)return [];
  const bytes=new TextEncoder().encode(source);if(span.end>bytes.length)return [];
  try {const decoder=new TextDecoder('utf-8',{fatal:true});decoder.decode(bytes.slice(0,span.start));decoder.decode(bytes.slice(0,span.end));}
  catch{return [];}
  return [{...diagnostic,path,span:{...span,encoding:'utf-8-byte'},severity:'error'}];
}

function currentShelfState() {
  const kept = shelfState(state.projectId, currentProject().files.map(file => ({ path: file.path, source: state.fileTexts.get(file.path) ?? '' })));
  return kept && { same: kept.same, time: shelfTime(kept.at, document.documentElement.lang || 'ko') };
}

// WO17 common shell; dedicated producers/math components keep their ownership.
const requestedLesson = new URLSearchParams(location.search).get("lesson");
cleanupShell=installWorkbenchCleanup({
 openLessonOnStartup: customLearningStart || requestedLesson === state.projectId
   && FIRST_STEPS_PROJECTS.some(lesson => lesson.id === requestedLesson && !lesson.documentOnly),
 read:()=>({project:state.projectId,editGeneration:state.projectEditGeneration,sourceRevision:state.completionDocumentVersion,courseLimit:currentLessonMadiLimit(),lessonEdited:!sourceMatchesOpenedProject(),lessonGoal:FIRST_STEPS_PROJECTS.some(lesson=>lesson.id===state.projectId&&!lesson.documentOnly)&&!lessonSourceReplaced()?currentProject().summary:'',sourceDescription:currentProject().standaloneFileNotice && currentPortableMetadata().summary===currentProject().summary?uiMessage("work.openedFile"):(!FIRST_STEPS_PROJECTS.some(lesson=>lesson.id===state.projectId&&!lesson.documentOnly)||currentPortableMetadata().summary!==currentProject().summary)?currentPortableMetadata().summary:'',shelf:currentShelfState(),title:currentWorkTitle(),fileName:sourceDownloadName(activeFile().path),path:activeFile().path,mode:state.mode,diagnostics:[...((state.projectLoadError||activeRun()&&!activeRunSourceChanged())?state.diagnostics:
   currentFailedRunDiagnostics().length ? currentFailedRunDiagnostics() :
   space3RunNotice?.projectId===state.projectId&&space3RunNotice.sourceHash
     &&space3RunNotice.sourceHash===currentVirtualProjectSourceHash()&&state.diagnostics.includes(space3RunNotice.diagnostic)
     ?[space3RunNotice.diagnostic]:[]),...currentOpenFailure(),...currentTemporaryExecutionDiagnostics(),...currentRunNotices()],temporaryRunning:temporaryEditorRunning,committedSourceCurrent:Boolean(activeRun()?.frames?.length&&!activeRunSourceChanged()),
   readiness:state.sourceReadiness,runId:activeRun()?.run_id,hasFrames:Boolean(activeRun()?.frames?.length),hasLogicalPicture:Boolean(currentLogicalPresentation()),save:state.persistenceOperation,
   openedSaved:Boolean(workbenchAuthoredPanelAccess.current?.hasNativeSourceContext()&&!workbenchAuthoredPanelAccess.current.hasSourceEdits()),
   persistenceDiagnostic:readPersistenceDiagnostic()}),
 openDdnWork:()=>ddnWorkOpen.open(),
 projects:allProjects,lanes:()=>({learning:FIRST_STEPS_PROJECTS.map(p=>p.id),examples:PROJECTS.map(p=>p.id)}),
 openProject:projectId=>selectProject(projectId,{deferFirstCourseAnalysis:!state.capabilitySession?.project_id}),
 newProject:async()=>{if(workCopies&&!await workCopies.before('open'))return;const project={...buildOneFileProject(' '),id:`새작품_${Date.now()}`,title:nextScreenWorkName(),summary:'원문을 쓰고 실행해 보세요.',
   files:[{path:'새작품.또니',role:'main',fallback:''}],viewGrade:'source-only',sourceProfileIdentity:SOURCE_ANALYSIS_PROFILE_IDENTITY};
   workbenchProjectRegistryState.customOneFileProject=project;await selectProject(project.id,{copied:true});},
 readSavedLocator:()=>{const panel=workbenchAuthoredPanelAccess.current;
   if(panel.hasNativeSourceContext()){try{const locator=panel.getNativeSourceLocator(),id=JSON.parse(locator).native_source_project_id;
     const row=readMyWorkIndex().find(r=>r.project_id===id&&r.origin_kind==='native_source');if(row)return {kind:'native_source',id};}catch{}}
   const snapshot=state.persistenceStatus?.snapshot;
   return state.persistenceStatus?.mode==='local_fallback'&&snapshot?.project_id===currentProject().id?{kind:'local_fallback',id:currentProject().id}:null;},
 restoreSaved:async locator=>{
   if(state.capabilitySession?.project_id)return false;
   // 브라우저에만 저장된 뒤라도 Windows 저장소에 있는 작품이면 그 저장본을 연다. 브라우저의 글은 keepBrowserOnlySave가 남긴다.
   const nativeId=String(locator.id).replace(/^authored_/u,'');
   if(locator.kind==='local_fallback'&&!allProjects().some(p=>p.id===locator.id)
     &&readMyWorkIndex().some(r=>r.project_id===nativeId&&r.origin_kind==='native_source'))locator={kind:'native_source',id:nativeId};
   if(locator.kind==='native_source'){
     const row=readMyWorkIndex().find(r=>r.project_id===locator.id&&r.origin_kind==='native_source');if(!row)return false;
     const readback=await reopenNewestNativeSource(row.native_source_locator,{title:row.title,logicalInput:row.native_input_profile,expectedNativeProjectId:locator.id});
     await connectProjectInput(currentProject());
     if(currentProject().authoredArtifact?.authored_identity?.logical_dependency_id!==locator.id)return false;
     if(workbenchAuthoredPanelAccess.current.hasSourceEdits()){renderAll();return true;}
     state.persistenceStatus={schema:'seamgrim.workbench.persistence_status.v1',mode:'source_only',server_saved:false,local_saved:true,user_label:'Native 원문 저장본을 열었습니다. 실행 진행 저장과는 별개입니다.'};
     renderAll();renderPersistenceFeedback({phase:'source_reopened',original:readback.message});return true;
   }
   if(locator.kind==='local_fallback'&&allProjects().some(p=>p.id===locator.id)&&loadLocalFallbackSnapshot(locator.id)){
     await selectProject(locator.id);if(state.projectId!==locator.id)return false;const opened=Boolean(await reopenProjectSnapshot());
     // 저장한 글이 그사이 다른 창에서 바뀌었으면 덮어 보이지 않고 묻기만 한다.
     if(opened)await editRecoveryGuard.reopen({strict:true});return opened;
   }
   return false;
 }});
// Keep the focused mobile source in view when the keyboard changes only
// the visual viewport, without locking the document or its inner controls.
const sourceViewport = window.visualViewport;
const sourceMobile = matchMedia('(max-width:720px)');
const sourceViewportRoot = document.querySelector('[data-testid="approved-workbench-root"]');
let sourceViewportFrame = 0;
function syncSourceViewport() {
  cancelAnimationFrame(sourceViewportFrame);
  sourceViewportFrame = requestAnimationFrame(() => {
    const editor = els.sourceEditor;
    const keyboard = sourceMobile.matches && document.activeElement === editor && !editor.readOnly
      && sourceViewport && Math.abs(sourceViewport.scale - 1) < 0.01
      && innerHeight - sourceViewport.height > 48;
    if (!keyboard) {
      sourceViewportRoot.style.removeProperty('--sg-source-visible-height');
      sourceViewportRoot.style.removeProperty('--sg-source-keyboard-inset');
      return;
    }
    const top = sourceViewport.offsetTop;
    const bottom = top + sourceViewport.height;
    sourceViewportRoot.style.setProperty('--sg-source-visible-height', Math.floor(sourceViewport.height) + 'px');
    sourceViewportRoot.style.setProperty('--sg-source-keyboard-inset', Math.max(0, innerHeight - bottom) + 'px');
    const rect = editor.getBoundingClientRect();
    const margin = 12;
    const offset = rect.top < top + margin ? rect.top - top - margin
      : rect.bottom > bottom - margin ? rect.bottom - bottom + margin : 0;
    if (offset) window.scrollBy(0, offset);
  });
}
els.sourceEditor.addEventListener('focus', syncSourceViewport);
els.sourceEditor.addEventListener('blur', syncSourceViewport);
sourceMobile.addEventListener('change', syncSourceViewport);
sourceViewport?.addEventListener('resize', syncSourceViewport);

window.addEventListener('pagehide',()=>cleanupShell.dispose(),{once:true});
let openStandaloneSource = null;
mountMyWorks({ newWork: () => document.querySelector('[data-testid="cleanup-new"]').click() });
let newBookPageBinding=null;
continueEdit = mountContinueEdit({
  // 여러 파일 작품은 뿌리를 알 수 없어 이 줄로 열지 않는다.
  pending: () => { const ids = allProjects().map(project => project.id);
    return editRecoveryGuard.pendingWorks(ids).filter(work => ids.includes(work.project_id) || work.files.length === 1); },
  titleOf: id => allProjects().find(project => project.id === id)?.title ?? '',
  openKnown: async id => {
    // Windows 저장소에 있는 작품은 그 저장본과 다시 이어야 보관이 저장소로 간다. 고친 글은 바로 뒤의 restore가 얹는다.
    const nativeId = String(id).replace(/^authored_/u, '');
    const row = id === state.projectId ? null : readMyWorkIndex().find(item => item.project_id === nativeId && item.origin_kind === 'native_source' && item.native_source_locator);
    if (row) {
      if (workCopies && !await workCopies.before('open')) throw new Error('E_PROJECT_FILE_LOAD');
      const options = { title: row.title, logicalInput: row.native_input_profile, expectedNativeProjectId: nativeId };
      try { await reopenNewestNativeSource(row.native_source_locator, options); await connectProjectInput(currentProject()); }
      catch { /* 저장본을 못 읽어도 고친 글은 아래 길로 연다. */ }
      if (state.projectId === id) return;
    }
    await selectProject(id); if (state.projectId !== id) throw new Error(state.diagnostics[0]?.message ?? 'E_PROJECT_FILE_LOAD'); },
  openSource: (title, snapshot) => {
    const binding=newBookPageBinding;
    const pageDraft=binding?.id===state.projectId && !binding.saved && snapshot.files.length===1
      && snapshot.entry==='쪽.ddn' && snapshot.profile===binding.profile;
    return openStandaloneSource(title,snapshot,pageDraft?id=>{binding.recovering=id}:undefined);
  },
  restore: () => editRecoveryGuard.restore(),
  showWork: () => cleanupShell.showWork(),
  opened: id => {
    editRecoveryGuard.carryFrom(id);
    if(newBookPageBinding?.recovering===state.projectId && !state.projectLoadError){
      newBookPageBinding.id=state.projectId;
      newBookPageBinding.recovering=null;
    }
  },
});
if(lastEditRecoveryNotice)renderEditRecoveryNotice(lastEditRecoveryNotice);
let wordCards;
document.querySelector('[data-testid="word-cards-open"]')?.addEventListener('click', async () => {
  try {
    if (!wordCards) {
      const [{ createWordCards }, { easyDiagnostic, loadEasyDiagnostics }] = await Promise.all([import('./word_cards.mjs'), import('./diagnostic_display.js')]);
      await loadEasyDiagnostics();
      wordCards ??= createWordCards({
        say: uiMessage,
        explain: (code, message) => easyDiagnostic(code, message, document.documentElement.dataset.displayLocale ?? 'ko'),
        readSource: () => ({ source: els.sourceEditor.value, path: activeFile().path }),
        goTo: line => {
          const text = els.sourceEditor.value, lines = text.split('\n');
          const start = lines.slice(0, line - 1).reduce((sum, one) => sum + one.length + 1, 0);
          document.querySelector('[data-testid="mode-ddn-main"]')?.click();
          els.sourceEditor.focus();
          els.sourceEditor.setSelectionRange(start, start + (lines[line - 1]?.length ?? 0));
          els.sourceEditor.scrollIntoView({ block: 'nearest' });
        },
      });
    }
    await wordCards.open();
  } catch (error) { const text = String(error?.message ?? error); pushDiagnostic('E_WORD_CARDS', text, 'error'); renderAll(); tellNotOpened(text); }
});
let gajiPicker;
document.querySelector('[data-testid="gaji-picker-open"]')?.addEventListener('click', async () => {
  try {
    if (!gajiPicker) {
      const { createGajiPicker } = await import('./gaji_picker.mjs');
      gajiPicker ??= createGajiPicker({
        bridge: runtimeBridge,
        read: () => {
          const project = currentProject(), path = localProjectEntryPath(project), source = currentVirtualProjectSource(project);
          return { title: currentWorkTitle(project), korean: workbenchSourceProfile(project) === 'v1-core-v25',
            source: source?.root_path ? source : null, path, text: state.fileTexts.get(path) ?? '' };
        },
        open: async (title, source) => {
          if (state.runtimeBusy || temporaryEditorRunning || state.livePump?.in_flight || state.runtimeStatus === 'running') throw new Error(uiMessage('shelf.restore.running'));
          if (!await workCopies.before('open')) return false;
          await openStandaloneSource(title, { profile: 'v1-core-v25', root: source.root_path, entry: source.entry_path,
            files: source.files.map(file => ({ path: file.path, role: file.role, source: file.utf8_text })) });
          return true;
        },
      });
    }
    await gajiPicker.show();
  } catch (error) { const text = String(error?.message ?? error); pushDiagnostic('E_GAJI_PICKER', text, 'error'); renderAll(); tellNotOpened(text); }
});
let openStoredWork;
workCopies = createWorkCopies({ noteCopy: copyResults.noteCopy, describe: copyResults.describe, readWork: readWorkForCopy, openWork: (...work) => openStoredWork(...work) });
workCopies.mount(document.querySelector('[data-testid="save-menu-actions"]'));
await mountLearningFlow({ drafts: editRecoveryGuard,
  workCopies,
  firstCourseOpened: directFirstCourse && state.projectId === firstCourseProjectId,
  readEditable: () => !els.sourceEditor.readOnly && !els.sourceEditor.disabled,
  readCurrent: () => {
    const project = currentProject();
    return { id: project.id, title: currentWorkTitle(project), snapshot: {
      profile: workbenchSourceProfile(project), entry: localProjectEntryPath(project),
      root: currentVirtualProjectSource(project)?.root_path ?? '',
      files: project.files.map(file => ({ path: file.path, role: file.role, source: state.fileTexts.get(file.path) })),
    }};
  },
  reopenSaved: async () => {
    try { return Boolean(await reopenProjectSnapshot()); }
    catch (error) { renderAll(); throw error; }
  },
  replaceFiles: files => {
    if (state.runtimeBusy || temporaryEditorRunning || state.livePump?.in_flight || state.runtimeStatus === 'running')
      throw new Error(uiMessage('shelf.restore.running'));
    for (const file of files) state.fileTexts.set(file.path, file.source);
    state.completionDocumentVersion += 1; state.completionGeneration += 1; closeCompletionPopup();
    markCurrentProjectExecutionStale('shelf_restored'); state.lastPortableExport = null;
    syncNativeProjectFromState(); renderAll();
    editRecoveryGuard.saveEditor(activeFile().path, state.fileTexts.get(activeFile().path));
    temporaryEditorRun?.contextChanged?.();
  },
  openWork: openStandaloneSource = openStoredWork = async (title, snapshot, opening) => {
    const { entry, files, profile, root } = snapshot;
    const id = 'learning_shelf_' + crypto.randomUUID();
    await opening?.(id);
    const project = { ...buildOneFileProject(' '), id, title, summary: '', kind: '한 파일 또는 여러 원문',
      sourceOnlyFreshExecution: true, directDdnWork: true, sourceProfileIdentity: profile,
      nativeStandaloneSource: files.length === 1,
      files: files.map(file => ({ path: file.path, role: file.role, fallback: file.source })),
    };
    if (root) {
      if (profile === 'v1-core-v25-ja-base-r1') {
        const expected = JSON.stringify(coCreationAdapter.read());
        const assertCurrent = () => {
          if (JSON.stringify(coCreationAdapter.read()) !== expected)
            throw Error('작품·원문이 바뀌어 보관함 열기를 취소했습니다.');
        };
        const opened = await prepareDdnWork(files.map(file => ({path:file.path,text:file.source})),
          root, entry, runtimeBridge, assertCurrent, profile);
        assertCurrent();
        project.directDdnArtifactText = opened.artifactText;
      }
      project.portableSnapshot = { source_profile_identity: profile, local_package_payload: {
        kind: 'seamgrim.local_project_tree.v0', root_path: root, entry_path: entry,
        files: project.files.map(file => ({ path: file.path, role: file.role, utf8_text: file.fallback })),
      }};
    }
    workbenchProjectRegistryState.receivedPortableProjects.unshift(project);
    await selectProject(id, { selectedFilePath: entry });
    cleanupShell.showWork();
    const params = new URLSearchParams(location.search);
    if (params.get('book') && params.get('book') === params.get('shelf')) {
      const { mountBookPage } = await import('./book_page.mjs');
      mountBookPage({ id, editor: els.sourceEditor, read: readWorkForCopy,
        isCurrent: () => state.projectId === id });
    }
  },
});


// v1.4 water ledger: rooted input is opened in the ordinary workbench, with
// the exact supplied project-summary runtime used only for this fixed activity.
const doc=document,launchText=uiMessage,openProject=name=>openWaterLedger(name).catch(error=>pushDiagnostic('E_WATERLEDGER_OPEN',String(error.message??error),'error'));
  const card=doc.createElement('div'),cardTitle=doc.createElement('strong'),cardText=doc.createElement('span'),launch=doc.createElement('div');
  card.className='sg-card waterledger-card';card.dataset.testid='waterledger-card';
  for(const [node,key] of [[cardTitle,'water.title'],[cardText,'water.cardText']]){node.dataset.displayKey=key;node.textContent=launchText(key);}
  launch.className='waterledger-launch sg-card-links';launch.dataset.displayLabelKey='water.example';launch.setAttribute('aria-label',launchText('water.example'));card.append(cardTitle,cardText,launch);
  for(const [title,key] of [['water.open','무단위/원본'],['water.openKg','kg명시/원본']]){const button=doc.createElement('button');button.type='button';button.dataset.displayKey=title;button.textContent=launchText(title);button.onclick=()=>openProject(key);launch.append(button);}
  // 첫 분류의 끝에 두고, 찾는 말이 있으면 맞을 때만 보인다. 카드 목록이 다시 그려질 때마다 제자리에 온다.
  const place=({tab,word})=>{const squeeze=text=>text.toLocaleLowerCase().replace(/\s+/gu,'');
    if(word?word.split(/\s+/u).every(part=>squeeze(cardTitle.textContent+cardText.textContent).includes(squeeze(part))):tab===0)doc.querySelector('[data-testid="cleanup-cards"]').append(card);};
  doc.addEventListener('ddn-browse-cards',event=>place(event.detail));
  place({tab:[...doc.querySelectorAll('[data-testid="cleanup-browser-tabs"] button')].findIndex(button=>button.getAttribute('aria-pressed')==='true'),word:doc.querySelector('[data-testid="cleanup-search"]').value.trim()});

let waterLoading;
function loadWater(){
  return waterLoading??=import('./waterledger_view.mjs').then(({mountWaterLedger})=>{
    const waterStyle=document.createElement('link');waterStyle.rel='stylesheet';waterStyle.href=new URL('./waterledger.css',import.meta.url);document.head.append(waterStyle);
    waterLedger=mountWaterLedger({layout:document.querySelector('[data-testid="workbench-layout"]'),launch,readCurrent:()=>{
  const project=currentProject();if(!project.waterLedger||state.runtimeBusy||state.projectLoadError)return null;
  const request=currentVirtualProjectSource(project);return request?{id:project.id,request}:null;
},openProject:name=>openWaterLedger(name).catch(error=>pushDiagnostic('E_WATERLEDGER_OPEN',String(error.message??error),'error')),openFile:path=>selectFile(path),readPageContext:()=>JSON.stringify([state.projectId,state.projectEditGeneration,coCreationEditEpoch]),openRestored:request=>{if(editRecoveryGuard.hasPendingEdit()&&!window.confirm('저장하지 않은 편집이 있습니다. 저장본을 열까요?'))return false;return installWaterLedger('저장본',request);}});

    return waterLedger;
  }).catch(error=>{waterLoading=null;throw error;});
}
async function readFile(file,mode){
  const origin=JSON.stringify([state.projectId,state.projectEditGeneration,coCreationEditEpoch]);
  try{
    const view=await loadWater();
    if(origin===JSON.stringify([state.projectId,state.projectEditGeneration,coCreationEditEpoch]))return view.readFile(file,mode);
  }catch(error){pushDiagnostic('E_WATERLEDGER_OPEN',String(error),'error');}
}
  for(const [label,mode] of [['water.reopen','reopen'],['water.inspect','inspect']]){const b=doc.createElement('button'),picker=doc.createElement('input');b.type='button';b.dataset.displayKey=label;b.textContent=launchText(label);b.dataset.waterFileMode=mode;picker.type='file';picker.accept='.json,application/json';picker.hidden=true;picker.dataset.waterFileInput=mode;doc.body.append(picker);if(mode==='inspect')launch.append(b);/* 다시 열기는 "파일로 열기"가 맡는다. */b.onclick=()=>picker.click();picker.onchange=()=>{const f=picker.files[0];picker.value='';if(f)readFile(f,mode);};}

let waterLedgerRequests;
async function openWaterLedger(name) {
  if(editRecoveryGuard.hasPendingEdit()&&!window.confirm('저장하지 않은 편집이 있습니다. 물장부를 열까요?')) return;
  const opening = JSON.stringify([state.projectId,state.projectEditGeneration,coCreationEditEpoch]);
  await loadWater();
  if(!waterLedgerRequests) {
    const response=await fetch(new URL('./waterledger_requests.json',import.meta.url));
    if(!response.ok)throw Error('물장부 원문을 읽지 못했습니다.');
    waterLedgerRequests=await response.json();
  }
  if(opening!==JSON.stringify([state.projectId,state.projectEditGeneration,coCreationEditEpoch]))return;
  const request=waterLedgerRequests[name];if(!request)throw Error('없는 물장부입니다.');
  return installWaterLedger(name,request);
}
async function installWaterLedger(name,request) {
  const id='waterledger_'+crypto.randomUUID();
  const files=request.files.map(file=>({path:file.path,role:file.role,fallback:file.utf8_text}));
  const project={...buildOneFileProject(' '),id,title:'물장부 · '+name,kind:'자료 탐구',summary:'원자료를 확인하고 계산하세요.',waterLedger:true,sourceOnlyFreshExecution:true,directDdnWork:true,nativeStandaloneSource:false,sourceProfileIdentity:'v1-core-v25',files,portableSnapshot:{source_profile_identity:'v1-core-v25',local_package_payload:{kind:'seamgrim.local_project_tree.v0',root_path:request.root_path,entry_path:request.entry_path,files:request.files}}};
  workbenchProjectRegistryState.receivedPortableProjects.unshift(project);
  await selectProject(id,{selectedFilePath:request.entry_path});
  if(state.projectId===id&&!state.projectLoadError){cleanupShell.showWork();return true;}
  return false;
}
const showEventCompareStyle=document.createElement('link');showEventCompareStyle.rel='stylesheet';showEventCompareStyle.href=new URL('./bogae/event_compare/event_compare.css',import.meta.url);document.head.append(showEventCompareStyle);
const showMotionStyle=document.createElement('link');showMotionStyle.rel='stylesheet';showMotionStyle.href=new URL('./bogae/motion_view/motion_view.css',import.meta.url);document.head.append(showMotionStyle);
const showTestimonyStyle=document.createElement('link');showTestimonyStyle.rel='stylesheet';showTestimonyStyle.href=new URL('./bogae/testimony_view/testimony_view.css',import.meta.url);document.head.append(showTestimonyStyle);

const waterLedgerDirect=new URLSearchParams(location.search).get('waterledger');
if(new URLSearchParams(location.search).get('copy')==='1')await openSharedCopy();
else if(waterLedgerDirect)await openWaterLedger(waterLedgerDirect);
// 나눈 작품의 읽는 쪽에서 '내 작품으로 열어 고치기'로 온 주소. 새 작품으로 열기만 하고 실행하거나 보관하지 않는다.
async function openSharedCopy() {
  try {
    if(location.href.length>8192)throw Error('링크로 나누기에는 큼');
    const { profile, path, source } = await readWorkShareLink(location.hash);
    await openStandaloneSource(path, { profile, root: '', entry: path, files: [{ path, role: 'main', source }] });
    // 고친 뒤 새로 고쳤을 때 보낸 원문이 고친 글 대신 다시 열리지 않게 주소에서 뗀다.
    const url=new URL(location.href);url.searchParams.delete('copy');url.searchParams.set('browse','1');url.hash='';
    history.replaceState(history.state,'',url);
  } catch(error) {
    const text=uiMessage(error?.message==='링크로 나누기에는 큼'?'share.page.tooLarge':'share.page.unreadable');
    pushDiagnostic('E_SHARED_COPY_OPEN',text,'error');renderAll();tellNotOpened(text);
  }
}

refreshGuideLine = mountGuideLine({ layout: document.querySelector('[data-testid="workbench-layout"]'), panel: document.querySelector('[data-testid="bogae-panel"]'),
  readSource: () => activeRuntimeSourceText() });
// 원문 모형을 고치는 일은 앞의 input 처리들이 한다. 그것이 끝난 뒤에 읽는다.
els.sourceEditor.addEventListener('input', () => queueMicrotask(refreshGuideLine));
refreshGuideLine();
mountFullView({ panel: document.querySelector('[data-testid="bogae-panel"]'), canvas: els.canvas, readTitle: () => document.querySelector('[data-testid="cleanup-title-text"]')?.textContent.trim() ?? '' });
const bookParams=new URLSearchParams(location.search);
const draftKey=bookParams.get('bookDraft');
if(draftKey && /^[0-9a-f-]{36}$/u.test(draftKey)){
  const key='sg-book-draft:'+draftKey;
  try{
    const raw=sessionStorage.getItem(key);
    sessionStorage.removeItem(key);
    const url=new URL(location.href);
    url.searchParams.delete('bookDraft');
    history.replaceState(history.state,'',url);
    const draft=JSON.parse(raw);
    if(!draft || typeof draft.source!=='string' || !draft.source.trim()
      || new TextEncoder().encode(draft.source).length>2000000 || typeof draft.title!=='string')
      throw Error('책의 글을 읽지 못했습니다.');
    const {bookSettings}=await import('./book_play.mjs');
    const {profile}=bookSettings(draft.source);
    await openStandaloneSource(draft.title,{profile,root:'',entry:'쪽.ddn',
      files:[{path:'쪽.ddn',role:'main',source:draft.source}]},id=>selectedBookPages.add(id));
  }catch{tellNotOpened('책의 글을 열지 못했습니다. 책에서 다시 열어 주세요.');}
}
const bookId=bookParams.get('newPage')??bookParams.get('notebook');
if(bookId!==null){
  const {readBook}=await import('./book_store.mjs');
  const item=await readBook(bookId);
  if(!item){
    const {words}=await import('./book_words.mjs');
    const notice=document.createElement('p');
    notice.setAttribute('role','alert');
    notice.textContent=(words[bookParams.get('ui')]??words.ko).missing;
    document.body.prepend(notice);
  }else{
  const fresh=bookParams.has('newPage');
  const index=fresh?item.book.쪽들.length:Number(bookParams.get('page'));
  const page=fresh?{이름:item.book.이름,글:bookParams.get('ui')==='ja'?'#!日本語\n':''}:item.book.쪽들[index];
  if(page&&typeof page.글==='string'&&!page.글쪽){
    const {bookSettings}=await import('./book_play.mjs');
    const {profile}=bookSettings(page.글);
    await openStandaloneSource(page.이름, {profile,root:'',entry:'쪽.ddn',files:[{path:'쪽.ddn',role:'main',source:page.글}]},id=>selectedBookPages.add(id));
    const {mountBookPage}=await import('./book_page.mjs');
    const id=state.projectId;
    const binding={id,profile,recovering:null};
    if(fresh)newBookPageBinding=binding;
    mountBookPage({id,editor:els.sourceEditor,read:readWorkForCopy,bookId,index,revision:item.revision??0,saved:()=>{binding.saved=true},
      isCurrent:(projectId=binding.id)=>state.projectId===binding.id&&projectId===binding.id});
  }
  }
}
// Only a matching pending edit from this tab can be restored on a reload.
function rememberTabEdit(){
  try{
    const work=editRecoveryGuard.pendingWorks([state.projectId]).find(x=>x.project_id===state.projectId);
    if(!work){sessionStorage.removeItem('sg-tab-edit');return;}
    sessionStorage.setItem('sg-tab-edit',JSON.stringify({url:location.href,work}));
  }catch{}
}
async function tabReload(){
  const params=new URLSearchParams(location.search);
  if(params.has('copy')||params.has('bookDraft'))return;
  const reload=performance.getEntriesByType('navigation')[0]?.type==='reload';
  let record;
  try{
    if(reload)record=JSON.parse(sessionStorage.getItem('sg-tab-edit'));
    if(!record?.work||record.url!==location.href){
      // A new tab has no tab-local record. Only offer the currently opened project's draft.
      if(params.has('notebook')||params.has('newPage')||!state.projectId)return;
      const work=editRecoveryGuard.pendingWorks([state.projectId]).find(x=>x.project_id===state.projectId);
      if(!work||work.profile!==workbenchSourceProfile(currentProject())||work.files.length!==1||
        work.files[0].path!==activeFile().path||work.files[0].text===state.fileTexts.get(activeFile().path))return;
      record={url:location.href,work};
    }
  }catch{return;}
  const same=()=>editRecoveryGuard.pendingWorks([record.work.project_id]).find(x=>JSON.stringify(x)===JSON.stringify(record.work));
  const work=same();
  if(!work||state.projectLoadError||state.runtimeBusy||work.files.length!==1)return;
  const known=allProjects().some(p=>p.id===work.project_id);
  if(known&&state.projectId!==work.project_id)return;
  if(!known&&(params.has('notebook')||params.has('newPage'))){
    if(work.files[0].path!=='쪽.ddn'||activeFile().path!=='쪽.ddn'||work.profile!==workbenchSourceProfile(currentProject()))return;
  }
  const before=state.projectId;
  const restore=async()=>{
    if(state.projectId!==before||state.runtimeBusy||lastEditRecoveryNotice?.work!==work)return;
    if(!same()){
      renderEditRecoveryNotice({visible:true,canRestore:false,canOpen:false,messageKey:'work.recovery.otherTab',message:''});
      return;
    }
    if(known)await editRecoveryGuard.restore();
    else await continueEdit.openWork(work);
    cleanupShell.showWork();
    rememberTabEdit();
  };
  if('B'==='A')await restore();
  else{
    cleanupShell.showWork();
    const notice={visible:true,canOpen:true,canRestore:false,work,messageKey:'continue.here'};
    renderEditRecoveryNotice(notice);
    const label=document.querySelector('[data-testid="edit-recovery-message"]');
    label.textContent=({ko:'쓰던 글이 있어요 ·',ja:'編集中の原文があります ·',en:'You have an unfinished edit ·'})[(document.documentElement.lang||'ko').split('-')[0]]||'쓰던 글이 있어요 ·';
    const button=document.querySelector('[data-testid="edit-recovery-open"]');
    const root=label.parentElement;
    root.dataset.tabResume='1';
    const css=document.createElement('style');
    css.textContent='[data-tab-resume="1"]:not([hidden]){display:flex;align-items:center;gap:4px;flex-wrap:wrap;line-height:1.35} [data-tab-resume="1"] button:not([hidden]){min-height:44px;padding:4px 8px;white-space:nowrap}';
    document.head.append(css);
    button.addEventListener('click',e=>{
      if(root.dataset.tabResume!=='1')return;
      e.stopImmediatePropagation();
      void restore();
    },{capture:true});
  }
}
await tabReload();
performance.mark('seamgrim:workbench-ready');
