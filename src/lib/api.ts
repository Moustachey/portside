// Typed wrappers around the Rust commands. Keep in sync with src-tauri/src/commands.rs.
import { invoke } from "@tauri-apps/api/core";

export type Theme = "system" | "light" | "dark";
export type CloseBehaviour = "keep-running" | "quit";

export interface Settings {
  theme: Theme;
  /** Simple or Pro: what is shown first, never what is possible. */
  mode: "simple" | "pro";
  showTrayIcon: boolean;
  showInTaskbar: boolean;
  closeBehaviour: CloseBehaviour;
  ddevPath: string | null;
  checkUpdatesOnLaunch: boolean;
  prereleaseUpdates: boolean;
  sandboxDdev: boolean | null;
  onboarded: boolean;
  /** The short tour after setup has been seen or skipped. */
  tourDone: boolean;
  sitesFolder: string | null;
  enabledPacks: string[];
  /** Windows: Portside's built-in engine is in use. */
  builtinEngine: boolean;
  /** Folders kept in sync with the site list. */
  watchedFolders: string[];
  /** Browser for sites; null means the system's default browser. */
  browser: string | null;
  /** Code editor; null means the first one found. */
  editor: string | null;
  /** Browser per site (site name to browser id). */
  siteBrowsers: Record<string, string>;
  /** Domain for new sites, e.g. "local"; null means ddev.site. */
  siteDomain: string | null;
  /** blue, green, orange, pink, purple or slate. */
  accent: string;
  /** The person's own CSS, applied after Portside's. */
  customCss: string;
  /** Automatic "before" snapshots kept per site; 0 keeps them all. */
  keepAutoSnapshots: number;
  /** Take a database snapshot when stopping a site. */
  snapshotOnStop: boolean;
  /** Sites shown first in the list and the tray menu. */
  pinnedSites: string[];
  /** Folder for automatic backups of running sites; null is off. */
  autoBackupFolder: string | null;
  autoBackupDays: number;
  autoBackupKeep: number;
  /** Folder kept in step by the person's cloud storage; null = sync off. */
  syncFolder: string | null;
  /** Show the Docker page in the sidebar. */
  showDocker: boolean;
  /** Pause running sites with no web traffic for this many minutes (0 = never). */
  pauseIdleMinutes: number;
}

export interface DiskUse {
  kind: string;
  count: string;
  active: string;
  size: string;
  reclaimable: string;
}

export interface SiteUse {
  name: string;
  running: boolean;
  memoryBytes: number;
  cpuPercent: number;
  snapshotsBytes: number;
}

export interface Resources {
  docker: DiskUse[];
  sites: SiteUse[];
  appBytes: number;
}

export interface SiteDetails {
  name: string;
  folder: string;
  docroot: string;
  configFile: string;
  phpVersion: string;
  webserver: string;
  database: string;
  databaseVolume: string;
  snapshotsFolder: string;
  snapshots: string[];
  snapshotsBytes: number;
  urls: string[];
  mailUrl: string;
  dbPort: string;
  dbUser: string;
  dbPassword: string;
  dbName: string;
}

export interface SiteConfig {
  php: string;
  webserver: string;
  /** Empty: DDEV's default. */
  nodejs: string;
  /** Extra full addresses, e.g. shop.local. */
  fqdns: string[];
  /** KEY=value entries. */
  env: string[];
}

export interface Snapshot {
  name: string;
  /** Seconds since 1970. */
  created: number;
  bytes: number;
  note: string;
}

export interface InstalledApp {
  id: string;
  name: string;
}

export interface Project {
  name: string;
  status: string;
  status_desc: string;
  approot: string;
  shortroot: string;
  type: string;
  primary_url: string;
  httpsurl: string;
  httpurl: string;
  mailpit_https_url: string;
  mailpit_url: string;
}

export type Action = "start" | "stop" | "restart" | "start-all" | "stop-all" | "poweroff";

export interface MailSummary {
  id: string;
  from: string;
  to: string;
  subject: string;
  snippet: string;
  created: string;
  read: boolean;
}

export interface Inbox {
  total: number;
  messages: MailSummary[];
}

export interface MailMessage {
  id: string;
  from: string;
  to: string;
  subject: string;
  date: string;
  text: string;
  html: string;
  attachments: string[];
}

export interface JobStarted {
  jobId: number;
  command: string;
}

export interface AppInfo {
  version: string;
  os: string;
  arch: string;
  /** False when this desktop has no menu bar / tray support. */
  trayAvailable: boolean;
  /** Development sandbox on: DDEV settings kept separate from yours. */
  sandbox: boolean;
  logDir: string;
  build: "development" | "release";
}

export interface DdevInfo {
  path: string | null;
  version: Record<string, unknown> | null;
  problem: string | null;
}

export interface EngineStatus {
  dockerCli: string | null;
  running: boolean;
  serverVersion: string | null;
  context: string | null;
  providersInstalled: string[];
  problem: string | null;
}

export type Usage = "personal" | "work" | "unknown";
export type EngineChoice = "use-existing" | "built-in" | "orb-stack" | "docker-desktop" | "rancher-desktop" | "docker-engine";

export interface EngineOption {
  choice: EngineChoice;
  label: string;
  note: string;
  url: string | null;
}

export interface Recommendation {
  choice: EngineChoice;
  label: string;
  reason: string;
  note: string;
  url: string | null;
  alternatives: EngineOption[];
  warnings: string[];
}

export interface PackManifest {
  schemaVersion: number;
  id: string;
  name: string;
  version: string;
  description: string;
  author: string;
  homepage: string | null;
  stacks: string[];
  permissions: string[];
  ddevAddons: string[];
  starters: { id: string; label: string; description: string }[];
  adminLinks: Record<string, string>;
}

export interface PackEntry {
  folder: string;
  source: "built-in" | "user";
  manifest: PackManifest | null;
  problems: string[];
  enabled: boolean;
}

export type FixId =
  | "start-engine"
  | "use-other-ports"
  | "trust-https"
  | "install-ddev"
  | "enable-wsl"
  | "join-docker-group"
  | "enable-docker-service"
  | "install-docker-engine"
  | "install-built-in-engine"
  | "use-running-context"
  | "install-hosts-helper"
  | "retry"
  | "open-health";
export type Level = "ok" | "warning" | "problem" | "skipped";

export interface Check {
  id: string;
  title: string;
  level: Level;
  detail: string;
  fix: FixId | null;
  fixLabel: string | null;
  /** Plain steps for the person to follow. */
  steps: string[];
}

export interface Explanation {
  title: string;
  detail: string;
  fix: FixId | null;
}

/** "php", "static", or a Pack starter key like "pack-id/starter-id". */
export type SiteTemplate = string;

export type LogService = "web" | "db";

export interface FoundSite {
  name: string;
  approot: string;
  known: boolean;
}

export interface ScanResult {
  folder: string;
  found: FoundSite[];
  tooBroad: boolean;
}

export interface DockerContainer {
  id: string;
  name: string;
  image: string;
  state: string;
  status: string;
  ports: string;
  volumes: string[];
  site: string | null;
  ddev: boolean;
}

export interface DockerVolume {
  name: string;
  driver: string;
  usedBy: string[];
  site: string | null;
  ddev: boolean;
  holds: string;
}

export interface DockerOverview {
  available: boolean;
  containers: DockerContainer[];
  volumes: DockerVolume[];
}

export interface ParityRow {
  what: string;
  local: string;
  live: string;
  same: boolean;
  fix: "php" | "database" | "webserver" | null;
  value: string | null;
  note: string;
}

export interface Parity {
  rows: ParityRow[];
  missingHere: string[];
  missingLive: string[];
}

export interface CustomAction {
  id: string;
  label: string;
  command: string;
  /** Empty: every site; else a DDEV project type. */
  projectType: string;
}

export interface SyncStatus {
  folder: string | null;
  hasPassphrase: boolean;
  /** Seconds since 1970; 0 = never. */
  lastOk: number;
  lastFrom: string;
  problem: string;
  thisDevice: string;
}

export interface SyncReport {
  applied: boolean;
  written: boolean;
  fromDevice: string;
}

export interface StarterInfo {
  key: string;
  label: string;
  description: string;
  packId: string;
  packName: string;
  available: boolean;
  /** Makes an admin login; the person may choose their own. */
  login: boolean;
  options: StarterOption[];
}

export interface StarterOption {
  id: string;
  label: string;
  hint: string;
  choices: string[];
  default: string;
}

export interface AdminChoice {
  user: string;
  email: string;
  password: string;
}

export interface AddOn {
  name: string;
  repo: string;
  description: string;
  version: string;
  official: boolean;
  stars: number;
}

export interface GlobalSettings {
  routerHttpPort: string;
  routerHttpsPort: string;
  performanceMode: string;
  instrumentation: boolean;
}

export interface Kit {
  id: string;
  name: string;
  description: string;
  fromSite: string;
  kind: string;
  created: number;
  bytes: number;
  archive: string;
  database: string;
}

export interface ImportSource {
  id: string;
  label: string;
  hint: string;
  projectType: string;
  sites: { name: string; folder: string; database: string }[];
}

export interface FlightPlan {
  newFiles: number;
  changedFiles: number;
  newFolders: number;
  items: [string, string][];
  /** Uploads: files changed on the server since this site's copy. */
  newerOnServer: string[];
}

export interface Server {
  name: string;
  host: string;
  user: string;
  port: number;
  path: string;
  /** The live site's address (optional), for speed checks. */
  url: string;
}

export interface SpeedRow {
  path: string;
  localMs: number | null;
  liveMs: number | null;
  localStatus: number | null;
  liveStatus: number | null;
  verdict: string;
}

export interface SpeedReport {
  rows: SpeedRow[];
  summary: string;
}

export interface FromFiles {
  job: JobStarted;
  folder: string;
  files: number;
  /** The database being imported ("" when none). */
  database: string;
}

export interface PackSetting {
  id: string;
  label: string;
  hint: string;
  choices: string[];
  current: string;
}

export interface ToolColumn {
  field: string;
  label: string;
}
export interface ToolAction {
  id: string;
  label: string;
  args: string[];
  when?: { field: string; equals?: string; notEquals?: string } | null;
  confirm: string;
  login: boolean;
}
export interface SiteTool {
  id: string;
  label: string;
  hint: string;
  key: string;
  columns: ToolColumn[];
  actions: ToolAction[];
  add?: { label: string; placeholder: string; args: string[] } | null;
}
export interface SiteForm {
  id: string;
  label: string;
  hint: string;
  inputs: { id: string; label: string; placeholder: string }[];
  preview: string[];
  apply: string[];
  snapshotFirst: boolean;
}
export type ToolRow = Record<string, unknown>;
export interface SiteAction {
  id: string;
  label: string;
  hint: string;
  confirm: string;
  snapshotFirst: boolean;
}
export interface LibraryInstall {
  id: string;
  label: string;
  extensions: string[];
}
export interface LibraryItem {
  name: string;
  bytes: number;
  added: number;
}
export interface LicenceKey {
  id: string;
  label: string;
  hint: string;
  /** Only in licenceList: a key is saved on this computer. */
  saved?: boolean;
}
export interface SiteToolsView {
  tools: SiteTool[];
  forms: SiteForm[];
  actions: SiteAction[];
  installs: LibraryInstall[];
  licences: LicenceKey[];
}

export interface PhpLimits {
  memoryLimit: string;
  uploadMaxFilesize: string;
  postMaxSize: string;
  maxExecutionTime: string;
}

export interface GitChange {
  path: string;
  kind: "added" | "changed" | "removed" | "renamed" | "new" | "conflict";
}
export interface GitStatus {
  installed: boolean;
  repo: boolean;
  branch: string;
  upstream: string;
  ahead: number;
  behind: number;
  changes: GitChange[];
  identity: boolean;
}

export interface SiteLogin {
  user: string;
  password: string;
}

export interface SiteCreated {
  job: JobStarted;
  folder: string;
  login: SiteLogin | null;
}

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  getSettings: () => invoke<Settings>("get_settings"),
  updateSettings: (settings: Settings) => invoke<Settings>("update_settings", { settings }),
  exportSettings: (path: string) => invoke<void>("export_settings", { path }),
  gitIgnoreSuggestions: (name: string) => invoke<{ line: string; why: string }[]>("git_ignore_suggestions", { name }),
  gitIgnoreAdd: (name: string, lines: string[]) => invoke<number>("git_ignore_add", { name, lines }),
  dockerOverview: () => invoke<DockerOverview>("docker_overview"),
  dockerContainerAction: (id: string, action: "start" | "stop" | "remove") => invoke<void>("docker_container_action", { id, action }),
  dockerRemoveVolume: (name: string) => invoke<void>("docker_remove_volume", { name }),
  syncStatus: () => invoke<SyncStatus>("sync_status"),
  syncTurnOn: (folder: string, passphrase: string) => invoke<SyncReport>("sync_turn_on", { folder, passphrase }),
  syncTurnOff: () => invoke<void>("sync_turn_off"),
  syncNow: () => invoke<SyncReport>("sync_now"),
  importSettings: (path: string) => invoke<Settings>("import_settings", { path }),
  ddevInfo: () => invoke<DdevInfo>("ddev_info"),
  engineStatus: () => invoke<EngineStatus>("engine_status"),
  engineRecommendation: (usage: Usage) => invoke<Recommendation>("engine_recommendation", { usage }),
  sitesFolder: () => invoke<string>("sites_folder"),
  createSite: (
    name: string,
    template: SiteTemplate,
    parent: string | null,
    domain: string | null,
    options: Record<string, string> = {},
    admin: AdminChoice | null = null,
  ) =>
    invoke<SiteCreated>("create_site", {
      name,
      template,
      parent,
      domain,
      options,
      admin,
    }),
  resumeSite: (
    name: string,
    template: SiteTemplate,
    folder: string,
    domain: string | null = null,
    options: Record<string, string> = {},
    email: string | null = null,
  ) =>
    invoke<JobStarted>("resume_site", {
      name,
      template,
      folder,
      domain,
      options,
      email,
    }),
  xdebugStatus: (name: string) => invoke<boolean>("xdebug_status", { name }),
  setXdebug: (name: string, on: boolean) => invoke<JobStarted>("set_xdebug", { name, on }),
  addonsInstalled: (name: string) => invoke<AddOn[]>("addons_installed", { name }),
  addonsAvailable: (all: boolean) => invoke<AddOn[]>("addons_available", { all }),
  addonInstall: (name: string, repo: string) => invoke<JobStarted>("addon_install", { name, repo }),
  addonRemove: (name: string, addon: string) => invoke<JobStarted>("addon_remove", { name, addon }),
  globalSettings: () => invoke<GlobalSettings & { portsLocked: boolean }>("global_settings"),
  setGlobalSettings: (settings: GlobalSettings) => invoke<string>("set_global_settings", { settings }),
  importBackup: (
    name: string,
    archive: string,
    database: string | null,
    domain: string | null,
    parent: string | null,
    kit: string | null = null,
  ) =>
    invoke<FromFiles>("import_backup", {
      name,
      archive,
      database,
      domain,
      parent,
      kit,
    }),
  termOpen: (name: string, cols: number, rows: number) => invoke<number>("term_open", { name, cols, rows }),
  termWrite: (id: number, data: string) => invoke<void>("term_write", { id, data }),
  termResize: (id: number, cols: number, rows: number) => invoke<void>("term_resize", { id, cols, rows }),
  termClose: (id: number) => invoke<void>("term_close", { id }),
  listKits: () => invoke<Kit[]>("list_kits"),
  deleteKit: (id: string) => invoke<void>("delete_kit", { id }),
  saveKit: (name: string, kitName: string, description: string) => invoke<JobStarted>("save_kit", { name, kitName, description }),
  dbApps: () => invoke<InstalledApp[]>("db_apps"),
  openDbApp: (name: string, appId: string) => invoke<void>("open_db_app", { name, appId }),
  duplicateSite: (name: string, newName: string, domain: string | null) => invoke<FromFiles>("duplicate_site", { name, newName, domain }),
  setupEditorDebugging: (name: string, editor: "vscode" | "phpstorm" = "vscode") =>
    invoke<{
      result: "created" | "present" | "manual";
      path: string;
      snippet: string;
    }>("setup_editor_debugging", { name, editor }),
  importSources: () => invoke<ImportSource[]>("import_sources"),
  importFromSource: (source: string, site: string, name: string, domain: string | null, parent: string | null) =>
    invoke<FromFiles>("import_from_source", { source, site, name, domain, parent }),
  databaseVersion: (name: string) => invoke<{ current: string; choices: string[] }>("database_version", { name }),
  setDatabaseVersion: (name: string, target: string) => invoke<JobStarted>("set_database_version", { name, target }),
  gitLinkRemote: (name: string, url: string) => invoke<string>("git_link_remote", { name, url }),
  allSnapshots: () => invoke<(Snapshot & { site: string })[]>("all_snapshots"),
  packSiteSettings: (name: string) => invoke<PackSetting[]>("pack_site_settings", { name }),
  applyPackSetting: (name: string, id: string, value: string) => invoke<JobStarted>("apply_pack_setting", { name, id, value }),
  listStarters: () => invoke<StarterInfo[]>("list_starters"),
  adminLinks: () => invoke<Record<string, string>>("admin_links"),
  addExistingSite: (folder: string) => invoke<JobStarted>("add_existing_site", { folder }),
  /** The user name only; the password comes from sitePassword when needed. */
  siteLogin: (name: string) => invoke<SiteLogin | null>("site_login", { name }),
  sitePassword: (name: string) => invoke<string>("site_password", { name }),
  listSubfolders: (parent: string) => invoke<string[]>("list_subfolders", { parent }),
  startLogs: (name: string, service: LogService) => invoke<number>("start_logs", { name, service }),
  stopLogs: (streamId: number) => invoke<void>("stop_logs", { streamId }),
  removeSite: (name: string, keepBackup: boolean, deleteFiles = false) =>
    invoke<JobStarted>("remove_site", { name, keepBackup, deleteFiles }),
  /** After a removal with deleteFiles, move the site's folder to the Trash. */
  trashRemovedSite: (name: string) => invoke<string>("trash_removed_site", { name }),
  renameSite: (name: string, newName: string, folder: string, snapshot?: string) =>
    invoke<JobStarted & { snapshot: string }>("rename_site", {
      name,
      newName,
      folder,
      snapshot: snapshot ?? null,
    }),
  installedApps: () => invoke<{ browsers: InstalledApp[]; editors: InstalledApp[] }>("installed_apps"),
  openSiteUrl: (url: string, site?: string) => invoke<void>("open_site_url", { url, site: site ?? null }),
  resources: () => invoke<Resources>("resources"),
  listSnapshots: (name: string) => invoke<Snapshot[]>("list_snapshots", { name }),
  takeSnapshot: (name: string, label: string, note: string) => invoke<JobStarted>("take_snapshot", { name, label, note }),
  restoreSnapshot: (name: string, snapshot: string, saveFirst: boolean) =>
    invoke<JobStarted>("restore_snapshot", { name, snapshot, saveFirst }),
  deleteSnapshot: (name: string, snapshot: string) => invoke<number>("delete_snapshot", { name, snapshot }),
  setSnapshotNote: (name: string, snapshot: string, note: string) => invoke<void>("set_snapshot_note", { name, snapshot, note }),
  exportDatabase: (name: string, file: string) => invoke<JobStarted>("export_database", { name, file }),
  importDatabase: (name: string, file: string, saveFirst: boolean) => invoke<JobStarted>("import_database", { name, file, saveFirst }),
  siteConfigChoices: () =>
    invoke<{
      phpVersions: string[];
      webservers: string[];
      nodeVersions: string[];
    }>("site_config_choices"),
  siteConfig: (name: string) => invoke<SiteConfig>("site_config", { name }),
  setSiteConfig: (name: string, config: SiteConfig) => invoke<JobStarted>("set_site_config", { name, config }),
  siteDetails: (name: string) => invoke<SiteDetails>("site_details", { name }),
  setSiteBrowser: (name: string, browser: string | null) => invoke<Settings>("set_site_browser", { name, browser }),
  openInEditor: (name: string) => invoke<void>("open_in_editor", { name }),
  adminLoginTypes: () => invoke<string[]>("admin_login_types"),
  /** Log in as the saved admin, or as `user` ("Log in as"). */
  adminLogin: (name: string, user?: string) => invoke<string>("admin_login", { name, user: user ?? null }),
  siteTools: (kind: string) => invoke<SiteToolsView>("site_tools", { kind }),
  siteExtras: (folders: Record<string, string>) =>
    invoke<{ notes: Record<string, string>; branches: Record<string, string> }>("site_extras", { folders }),
  setSiteNote: (name: string, note: string) => invoke<void>("set_site_note", { name, note }),
  backupSite: (name: string, folder: string, stamp: string) =>
    invoke<{ job: JobStarted; files: string; database: string }>("backup_site", { name, folder, stamp }),
  autoBackupNow: () => invoke<number>("auto_backup_now"),
  licenceList: (kind: string) => invoke<LicenceKey[]>("licence_list", { kind }),
  licenceSave: (id: string, key: string) => invoke<void>("licence_save", { id, key }),
  licenceForget: (id: string) => invoke<void>("licence_forget", { id }),
  licenceApply: (name: string, id: string) => invoke<JobStarted>("licence_apply", { name, id }),
  siteStatuses: (urls: string[]) => invoke<Record<string, number>>("site_statuses", { urls }),
  siteEnvironments: (name: string) => invoke<{ name: string; can: string[] }[]>("site_environments", { name }),
  environmentSync: (name: string, environment: string, what: "db" | "files" | "both", push: boolean, confirm: string | null) =>
    invoke<JobStarted>("environment_sync", { name, environment, what, push, confirm }),
  openDbWeb: (name: string, tool: "adminer" | "phpmyadmin") => invoke<JobStarted>("open_db_web", { name, tool }),
  scratchSites: () => invoke<Record<string, number>>("scratch_sites"),
  unfinishedSetups: () => invoke<string[]>("unfinished_setups"),
  finishSetup: (name: string) => invoke<JobStarted>("finish_setup", { name }),
  markScratch: (name: string, days: number) => invoke<void>("mark_scratch", { name, days }),
  keepSite: (name: string) => invoke<void>("keep_site", { name }),
  serversList: (name: string) => invoke<Server[]>("servers_list", { name }),
  serverSave: (name: string, server: Server) => invoke<Server[]>("server_save", { name, server }),
  serverRemove: (name: string, server: string) => invoke<Server[]>("server_remove", { name, server }),
  serverUpload: (name: string, server: string, preview: boolean) => invoke<JobStarted>("server_upload", { name, server, preview }),
  speedCompare: (name: string, server: string, paths: string[]) => invoke<SpeedReport>("speed_compare", { name, server, paths }),
  openPreview: (name: string, size: "phone" | "tablet" | "laptop") => invoke<void>("open_preview", { name, size }),
  serverParity: (name: string, server: string) => invoke<Parity>("server_parity", { name, server }),
  sitePassport: (name: string) => invoke<string>("site_passport", { name }),
  saveSitePassport: (name: string, path: string) => invoke<void>("save_site_passport", { name, path }),
  customActions: () => invoke<CustomAction[]>("custom_actions"),
  setCustomActions: (actions: CustomAction[]) => invoke<void>("set_custom_actions", { actions }),
  runCustomAction: (name: string, id: string) => invoke<JobStarted>("run_custom_action", { name, id }),
  serverPlan: (name: string, server: string, down: boolean) => invoke<FlightPlan>("server_plan", { name, server, down }),
  serverBackups: (name: string, server: string) => invoke<string[]>("server_backups", { name, server }),
  serverRollback: (name: string, server: string, stamp: string, confirm: string) =>
    invoke<JobStarted>("server_rollback", { name, server, stamp, confirm }),
  serverPull: (name: string, server: string, files: boolean, database: boolean) =>
    invoke<JobStarted>("server_pull", { name, server, files, database }),
  gitBranches: (name: string) => invoke<{ current: string; local: string[] }>("git_branches", { name }),
  gitSwitch: (name: string, branch: string, create: boolean) => invoke<void>("git_switch", { name, branch, create }),
  gitScan: (name: string, paths: string[]) => invoke<{ path: string; what: string }[]>("git_scan", { name, paths }),
  networkShare: (name: string) => invoke<{ on: boolean; url: string; qrSvg: string }>("network_share", { name }),
  setNetworkShare: (name: string, on: boolean) => invoke<JobStarted>("set_network_share", { name, on }),
  sshAuth: () => invoke<JobStarted>("ssh_auth"),
  setTraySites: (sites: { name: string; running: boolean }[]) => invoke<void>("set_tray_sites", { sites }),
  siteActionRun: (name: string, action: string) => invoke<JobStarted>("site_action_run", { name, action }),
  libraryList: () => invoke<LibraryItem[]>("library_list"),
  libraryAdd: (paths: string[]) => invoke<LibraryItem[]>("library_add", { paths }),
  libraryRemove: (file: string) => invoke<LibraryItem[]>("library_remove", { file }),
  libraryInstall: (name: string, file: string, install: string) => invoke<JobStarted>("library_install", { name, file, install }),
  siteToolRows: (name: string, tool: string) => invoke<ToolRow[]>("site_tool_rows", { name, tool }),
  siteToolRun: (name: string, tool: string, action: string, row: ToolRow | null, input: string | null) =>
    invoke<JobStarted>("site_tool_run", { name, tool, action, row, input }),
  siteFormPreview: (name: string, form: string, values: Record<string, string>) =>
    invoke<string>("site_form_preview", { name, form, values }),
  siteFormApply: (name: string, form: string, values: Record<string, string>) =>
    invoke<JobStarted>("site_form_apply", { name, form, values }),
  phpLimits: (name: string) => invoke<PhpLimits>("php_limits", { name }),
  setPhpLimits: (name: string, limits: PhpLimits) => invoke<JobStarted | null>("set_php_limits", { name, limits }),
  gitStatus: (name: string) => invoke<GitStatus>("git_status", { name }),
  gitDiff: (name: string, path: string) => invoke<string>("git_diff", { name, path }),
  gitCommit: (name: string, message: string, paths: string[], authorName?: string, authorEmail?: string) =>
    invoke<void>("git_commit", {
      name,
      message,
      paths,
      authorName: authorName || null,
      authorEmail: authorEmail || null,
    }),
  gitSync: (name: string, push: boolean) => invoke<string>("git_sync", { name, push }),
  gitInit: (name: string) => invoke<void>("git_init", { name }),
  mailList: (name: string) => invoke<Inbox>("mail_list", { name }),
  mailMessage: (name: string, id: string) => invoke<MailMessage>("mail_message", { name, id }),
  mailClear: (name: string) => invoke<void>("mail_clear", { name }),
  openLogsFolder: () => invoke<void>("open_logs_folder"),
  diagnostics: () => invoke<{ path: string; text: string }>("diagnostics"),
  frontendLog: (message: string) => invoke<void>("frontend_log", { message }),
  createdSites: () => invoke<string[]>("created_sites"),
  unlistSite: (name: string) => invoke<boolean>("unlist_site", { name }),
  cancelJob: (jobId: number) => invoke<boolean>("cancel_job", { jobId }),
  scanFolder: (folder: string) => invoke<ScanResult>("scan_folder", { folder }),
  registerSites: (sites: FoundSite[]) =>
    invoke<{ added: string[]; skipped: [string, string][] }>("register_sites", {
      sites,
    }),
  builtinEngineOff: (remove: boolean) => invoke<string>("builtin_engine_off", { remove }),
  syncWatchedFolders: () => invoke<{ added: string[]; removed: string[] }>("sync_watched_folders"),
  runDoctor: () => invoke<Check[]>("run_doctor"),
  applyFix: (fix: FixId) => invoke<string>("apply_fix", { fix }),
  listPacks: () => invoke<PackEntry[]>("list_packs"),
  setPackEnabled: (id: string, enabled: boolean) => invoke<PackEntry[]>("set_pack_enabled", { id, enabled }),
  openPacksFolder: () => invoke<void>("open_packs_folder"),
  listProjects: () => invoke<Project[]>("list_projects"),
  runAction: (action: Action, project?: string) => invoke<JobStarted>("run_action", { action, project: project ?? null }),
  commandPreview: (action: Action, project?: string) => invoke<string>("command_preview", { action, project: project ?? null }),
  openProjectFolder: (name: string) => invoke<void>("open_project_folder", { name }),
};

/** Errors from Rust arrive as plain strings written for humans. */
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Something went wrong.";
}
