# 原项目公开 API / 类型定义附录

> 自动提取自 `internal/**/*.go`（非测试文件，329 个）。用于逐模块实现时逐条核对，不替代正文规格。

## A. 导出声明清单（func / type / const / var）

```text
### build/ios/main_ios.go (1)
  func WailsIOSMain() {
### build/ios/scripts/deps/install_deps.go (1)
  type Dependency struct {
### internal/app/app.go (1)
  func Run(assets embed.FS) {
### internal/app/panel_service.go (2)
  type PanelService struct {
  func (p *PanelService) PanelAction(action string) {
### internal/cli/cli.go (2)
  var Version = "dev"
  func Main(args []string) int {
### internal/core/aiagent/aiagent.go (7)
  type Target struct {
  type Agent struct {
  type Item struct {
  type AgentScan struct {
  func Registry() []Agent {
  func Scan(home string, a Agent) AgentScan { return scanWithMeasure(home, a, measure) }
  func ScanAll(home string, agents []Agent) []AgentScan {
### internal/core/aicost/aicost.go (8)
  type Price struct {
  type Tokens struct {
  func (t Tokens) Total() int64 { return t.Input + t.Output + t.CacheRead + t.CacheWrite }
  func (t *Tokens) Add(o Tokens) {
  func (p Price) Cost(t Tokens) float64 {
  func Normalize(model string) string {
  func Lookup(model string, prices map[string]Price) (Price, bool) {
  func Table(prices map[string]Price) map[string]Price {
### internal/core/aimodels/aimodels.go (2)
  type Model struct {
  func Discover(home string) []Model {
### internal/core/appcatalog/catalog.go (10)
  type PackMeta struct {
  type PackStatus struct {
  func BuiltinCatalog() (*Catalog, error) {
  func Status() PackStatus {
  func SetRemotePack(raw []byte, expectedSHA256 string) (PackMeta, error) {
  func LoadRemotePackFile(path, expectedSHA256 string) (PackMeta, error) {
  func RemotePackPath() string { return remotePackPathFunc() }
  func SaveRemotePack(raw []byte, meta PackMeta) error {
  func ClearRemotePack() error {
  func SetStoragePathForTest(dir string) (restore func()) {
### internal/core/appcatalog/clean.go (2)
  func CleanZapPath(raw string) string {
  func CleanForBuild(c Catalog) Catalog {
### internal/core/appcatalog/describe.go (3)
  func CuratedDescription(bundleID, name string) string {
  type DescribeOptions struct {
  func Describe(bundleID, name string, opt DescribeOptions) (string, *Match) {
### internal/core/appcatalog/match.go (8)
  type MatchConfidence string
  func (c MatchConfidence) Rank() int {
  type Match struct {
  type Query struct {
  func SetCatalog(c *Catalog) {
  func SetCatalogSource(c *Catalog, source string) {
  func Lookup(platform string, q Query) *Match {
  func (m *Match) ZapPaths() []string {
### internal/core/appcatalog/model.go (7)
  const SchemaVersion = 1
  type Kind string
  type Cask struct {
  type Winget struct {
  type Catalog struct {
  type Source struct {
  var Sources = []Source{
### internal/core/archive/archive.go (12)
  type Retention struct {
  func DefaultRetention() Retention {
  type PerAgent map[string]Retention
  func DefaultPerAgent() PerAgent {
  type Session struct {
  func (pa PerAgent) EffectivePolicy(agent string, fallback Retention) Retention {
  type Decision struct {
  func Select(sessions []Session, global Retention, perAgent PerAgent, now time.Time) []Decision {
  func Discover(patterns []string, agent, home string) []Session {
  func ArchivePath(root, agent string, modTime time.Time, srcPath string) string {
  func Archive(src, dst string) (int64, error) {
  func Verify(archivePath string) error {
### internal/core/archive/generic.go (5)
  type GenericFile struct {
  type GenericPolicy struct {
  func DefaultGenericPolicy() GenericPolicy {
  func SelectGeneric(roots []string, denyRoots []string, p GenericPolicy, now time.Time, limit int) []GenericFile {
  func GenericArchivePath(root, srcPath string, modTime time.Time) string {
### internal/core/attribution/attribution.go (3)
  type Segment struct {
  type Report struct {
  func Build(vol space.Usage, volOK bool, cands []scan.Candidate) *Report {
### internal/core/clean/clean.go (11)
  type Action string
  type Result struct {
  type Skip struct {
  type Executor interface {
  type Method string
  func NewLocal(policy *safety.Policy, bin trash.Trash) Executor {
  type Vetoer interface {
  func NewLocalWithVetoer(policy *safety.Policy, bin trash.Trash, vetoer Vetoer) Executor {
  func (e *localExecutor) Execute(ctx context.Context, candidates []scan.Candidate, dry bool, method Method) []Result {
  type UndoReport struct {
  func (e *localExecutor) Undo(results []Result) *UndoReport {
### internal/core/clean/command.go (2)
  type CommandRunner interface {
  func (execCommandRunner) Run(ctx context.Context, argv []string) ([]byte, error) {
### internal/core/clean/hook.go (4)
  type Hook struct {
  func RegisterHook(name string, h Hook) {
  func LookupHook(name string) *Hook {
  func RegisteredHooks() []string {
### internal/core/clean/journal.go (14)
  type JournalStatus string
  type JournalEntry struct {
  type Journal struct {
  func NewJournal(taskID string, startedAt time.Time, cands []scan.Candidate, method Method) *Journal {
  func (j *Journal) RecordResultAt(index int, ruleID, name string, moved []trash.Entry) {
  func (j *Journal) RecordResult(ruleID, name string, moved []trash.Entry) {
  func (j *Journal) RecordError(ruleID, name string) {
  func (j *Journal) MarkCompleted() {
  func (j *Journal) MovedEntries() []trash.Entry {
  func (j *Journal) UncertainEntries() int {
  func SaveJournal(path string, j *Journal) error {
  func AppendJournalResult(path string, index int, ruleID, name string, moved []trash.Entry) error {
  func LoadJournal(path string) (*Journal, error) {
  func DiscardJournal(path string) error {
### internal/core/customcleanup/rules.go (8)
  type ModifiedTime struct {
  type Rule struct {
  type Preferences struct {
  type ScanResult struct {
  type Entry struct {
  func Validate(p Preferences) error {
  func Normalize(p Preferences) Preferences {
  func Matches(r *Rule, name string, size int64, modified time.Time, now time.Time) bool {
### internal/core/customcleanup/scan.go (3)
  type Progress struct {
  type ProtectedCheck func(path string) error
  func Scan(ctx context.Context, rules []Rule, protected ProtectedCheck, onProgress func(Progress)) (ScanResult, error) {
### internal/core/dirindex/index.go (16)
  const SchemaVersion = 1
  const MaxCacheAge = 24 * time.Hour
  type Record struct {
  type Store interface {
  type Index struct {
  func Open(store Store) *Index {
  func (i *Index) Disable() {
  func (i *Index) Lookup(dir string) (bytes int64, count int, ok bool) {
  func (i *Index) Put(dir string, bytes int64, count int, scanStarted time.Time) {
  func (i *Index) MarkChanged(path string) {
  func (i *Index) InvalidateAll() {
  func (i *Index) Dirs() []string {
  func (i *Index) Flush() error {
  type FileStore struct{ Path string }
  func (f FileStore) Load() (map[string]Record, error) {
  func (f FileStore) Save(rows map[string]Record) error {
### internal/core/dirindex/watcher.go (7)
  var ErrUnavailable = errors.New("dirindex: 文件系统监听不可用")
  type Sink interface {
  type Watcher interface {
  func (noopWatcher) Start(_ context.Context, _ []string, sink Sink) error {
  func (noopWatcher) Name() string { return "none" }
  func (noopWatcher) ReplaysHistory() bool { return false }
  func Run(ctx context.Context, idx *Index, roots []string, logf func(string, ...any)) string {
### internal/core/dirindex/watcher_darwin.go (3)
  func (fseventsWatcher) Name() string { return "fsevents" }
  func (fseventsWatcher) ReplaysHistory() bool { return false }
  func (fseventsWatcher) Start(ctx context.Context, roots []string, sink Sink) error {
### internal/core/dirindex/watcher_linux.go (3)
  func (inotifyWatcher) Name() string { return "inotify" }
  func (inotifyWatcher) ReplaysHistory() bool { return false }
  func (inotifyWatcher) Start(ctx context.Context, roots []string, sink Sink) error {
### internal/core/dirindex/watcher_windows.go (3)
  func (rdcWatcher) Name() string { return "readdirchanges" }
  func (rdcWatcher) ReplaysHistory() bool { return false }
  func (rdcWatcher) Start(ctx context.Context, roots []string, sink Sink) error {
### internal/core/diskanalysis/incremental.go (10)
  type IncrementalState struct {
  type DirTimestamp struct {
  type IncrementalScanner struct {
  func NewIncrementalScanner(root, statePath string) (*IncrementalScanner, error) {
  func (s *IncrementalScanner) ShouldRescan(dirPath string) (bool, error) {
  func (s *IncrementalScanner) UpdateDirState(dirPath string, fileCount, totalBytes int64) error {
  func (s *IncrementalScanner) MarkDirStale(dirPath string) error {
  func (s *IncrementalScanner) CleanupStaleEntries() error {
  func (s *IncrementalScanner) GetDirStats(dirPath string) (fileCount, totalBytes int64, ok bool) {
  func (s *Scanner) ScanWithIncremental(ctx context.Context, statePath string) (*Result, error) {
### internal/core/diskanalysis/optimized_scanner_simple.go (13)
  type SimpleOptimizedScanner struct {
  func NewSimpleOptimizedScanner(root string) *SimpleOptimizedScanner {
  func (sos *SimpleOptimizedScanner) ScanOptimized(ctx context.Context) (*Result, error) {
  func (sos *SimpleOptimizedScanner) ParallelScan(ctx context.Context, dirs []string) (map[string]*Result, error) {
  func (sos *SimpleOptimizedScanner) QuickEstimate(ctx context.Context) (int64, error) {
  func (sos *SimpleOptimizedScanner) GetTopDirectories(ctx context.Context, limit int) ([]DirRecord, error) {
  func (sos *SimpleOptimizedScanner) ScanWithProgress(ctx context.Context, progressFn func(current string, files int64, bytes int64)) (*Result, error) {
  type PerformanceStats struct {
  func (sos *SimpleOptimizedScanner) GetPerformanceStats() *PerformanceStats {
  func (sos *SimpleOptimizedScanner) OptimizeConfiguration() {
  type MemoryStats struct {
  func (c *safeCounter) Add(delta int64) {
  func (c *safeCounter) Value() int64 {
### internal/core/diskanalysis/quick.go (6)
  var ErrQuickPathUnavailable = errors.New("快速路径不可用")
  type QuickChild struct {
  type QuickSizes struct {
  type QuickEntry struct {
  type QuickSource func(dir string, children []QuickChild) ([]QuickSizes, error)
  type QuickOptions struct {
### internal/core/diskanalysis/reveal.go (1)
  func Reveal(path string) string { return reveal(path) }
### internal/core/diskanalysis/scan.go (11)
  const SchemaVersion = 1
  type Progress struct {
  type Coverage struct {
  func (c Coverage) Total() int64 {
  type EntryInfo struct {
  type DirNode struct {
  type DirRecord struct {
  type Result struct {
  type DirIndex interface {
  type Scanner struct {
  func (s *Scanner) Scan(ctx context.Context) (*Result, error) {
### internal/core/diskanalysis/scan_optimizer.go (14)
  type ScanMode string
  type ScanOptimizer struct {
  type OptimizerConfig struct {
  func DefaultOptimizerConfig() *OptimizerConfig {
  type OptimizerStats struct {
  func NewScanOptimizer(root string, mode ScanMode) (*ScanOptimizer, error) {
  func (o *ScanOptimizer) OptimizeScan(ctx context.Context) (*Result, error) {
  func (o *ScanOptimizer) GetStats() *OptimizerStats {
  func (o *ScanOptimizer) ResetStats() error {
  func (o *ScanOptimizer) EstimateScanTime(mode ScanMode) time.Duration {
  func (o *ScanOptimizer) PauseScan() error {
  func (o *ScanOptimizer) ResumeScan(ctx context.Context) (*Result, error) {
  func (o *ScanOptimizer) CancelScan() {
  func (o *ScanOptimizer) Cleanup() error {
### internal/core/diskanalysis/session.go (6)
  const SessionLimit = 8
  type Session struct {
  func NewSession() *Session {
  func (s *Session) Put(res *Result) {
  func (s *Session) Get(scanID string) (*Result, bool) {
  func (s *Session) Remainder(scanID string, offset, limit int) ([]EntryInfo, int, bool) {
### internal/core/diskanalysis/shallow.go (4)
  type ShallowMode string
  type ShallowResult struct {
  func (s *Scanner) ScanShallow(ctx context.Context, dir string, mode ShallowMode) (*ShallowResult, error) {
  func IsQuickUnavailable(err error) bool {
### internal/core/diskanalysis/smart_cache_scanner.go (8)
  type CachePattern struct {
  func NewCachePattern() *CachePattern {
  func (cp *CachePattern) IsLikelyCacheDir(path string) bool {
  func (cp *CachePattern) ShouldSkipDir(path string) bool {
  type SmartCacheScanner struct {
  type CacheScanStats struct {
  func NewSmartCacheScanner(root string) *SmartCacheScanner {
  func (scs *SmartCacheScanner) ScanCacheOnly(ctx context.Context) (*Result, error) {
### internal/core/diskanalysis/snapshot.go (6)
  const DiffMaxDeltas = 500
  type Snapshot struct {
  func SnapshotFromResult(res *Result, id string) *Snapshot {
  type DirDelta struct {
  type DiffResult struct {
  func DiffSnapshots(a, b *Snapshot) (*DiffResult, bool) {
### internal/core/diskanalysis/store.go (7)
  const SnapshotsPerRoot = 10
  type SnapshotMeta struct {
  type SnapStore struct {
  func (s *SnapStore) Save(snap *Snapshot) error {
  func (s *SnapStore) List(root string) []SnapshotMeta {
  func (s *SnapStore) Load(root, id string) (*Snapshot, bool) {
  func (s *SnapStore) Roots() []string {
### internal/core/diskanalysis/systools_darwin.go (9)
  type SystemTools struct {
  func NewSystemTools() *SystemTools {
  func (st *SystemTools) DuSize(ctx context.Context, path string) (int64, error) {
  func (st *SystemTools) FindLargeFiles(ctx context.Context, root string, threshold int64) ([]LargeFileInfo, error) {
  type LargeFileInfo struct {
  func (st *SystemTools) QuickScanWithDu(ctx context.Context, dirs []string) (map[string]int64, error) {
  type HybridScanner struct {
  func NewHybridScanner(root string) *HybridScanner {
  func (hs *HybridScanner) ScanHybrid(ctx context.Context) (*Result, error) {
### internal/core/diskanalysis/systools_windows.go (5)
  type SystemToolsWindows struct {
  func NewSystemToolsWindows() *SystemToolsWindows {
  func (st *SystemToolsWindows) DuSize(ctx context.Context, path string) (int64, error) {
  func (st *SystemToolsWindows) FindLargeFiles(ctx context.Context, root string, threshold int64) ([]LargeFileInfo, error) {
  func (st *SystemToolsWindows) QuickScanWithPowerShell(ctx context.Context, dirs []string) (map[string]int64, error) {
### internal/core/diskanalysis/volumes.go (2)
  type Volume struct {
  func Volumes() []Volume { return listVolumes() }
### internal/core/diskusage/diskusage.go (6)
  const SchemaVersion = 1
  type FileUsage struct {
  type VolumeInfo struct {
  func Probe(path string) (FileUsage, error) { return probe(path) }
  func Volume(path string) (VolumeInfo, error) { return volume(path) }
  func (u FileUsage) String() string {
### internal/core/diskusage/dupes.go (8)
  type SharedHint string
  type Member struct {
  type Group struct {
  type Report struct {
  func FindDuplicates(paths []string, minBytes int64) (map[string][]string, error) {
  func Annotate(groups map[string][]string) Report {
  func (r Report) WriteJSON(w io.Writer) error {
  func (r Report) WriteTable(w io.Writer) error {
### internal/core/duplicates/duplicates.go (16)
  const SampleSegmentBytes = 16 << 10
  const MaxHashWorkers = 4
  type Member struct {
  type Group struct {
  type Report struct {
  type Exclusions struct {
  type ProtectedCheck func(path string) error
  type Progress struct {
  type DuplicateConfig struct {
  type Scanner struct {
  func New() *Scanner { return NewWithCache(DefaultHashCache()) }
  func NewWithCache(cache *fileHashCache) *Scanner { return &Scanner{cache: cache} }
  func (s *Scanner) Cancel() { s.canceled.Store(true) }
  func (s *Scanner) Scan(ctx context.Context, roots []string, minBytes int64, excl Exclusions, protected ProtectedCheck, onProgress func(Progress)) (Report, error) {
  func (s *Scanner) ScanWithConfig(ctx context.Context, roots []string, minBytes int64, excl Exclusions, protected ProtectedCheck, onProgress func(Progress), config *DuplicateConfig) (Report, error) {
  func (r Report) ValidateDeletion(selected []string) ([]string, error) {
### internal/core/duplicates/hashcache.go (7)
  const HashCacheVersion = 1
  const MaxHashCacheEntries = 100000
  func DefaultHashCachePath() string {
  func DefaultHashCache() *fileHashCache {
  func (c *fileHashCache) Lookup(path string, size int64, modTime time.Time) (string, bool) {
  func (c *fileHashCache) Put(path string, size int64, modTime time.Time, hash string) {
  func (c *fileHashCache) Flush() error {
### internal/core/elevate/elevate.go (5)
  var AllowedExecutables = []string{
  type Result struct {
  func Normalize(argv []string) ([]string, error) {
  func Validate(argv []string) error {
  func ShellQuote(argv []string) string {
### internal/core/elevate/run_darwin.go (1)
  func Run(ctx context.Context, argv []string) Result {
### internal/core/elevate/run_linux.go (1)
  func Run(ctx context.Context, argv []string) Result {
### internal/core/elevate/run_other.go (1)
  func Run(_ context.Context, _ []string) Result {
### internal/core/elevate/run_windows.go (1)
  func Run(ctx context.Context, argv []string) Result {
### internal/core/engine/engine.go (2)
  type Engine struct {
  func New(home string) (*Engine, error) {
### internal/core/executil/executil.go (5)
  const DefaultTimeout = 20 * time.Second
  func ProbeDirs() []string {
  func Lookup(name string) (string, error) {
  func Command(ctx context.Context, timeout time.Duration, name string, args ...string) (cmd *exec.Cmd, cancel context.CancelFunc, err error) {
  func Run(ctx context.Context, timeout time.Duration, name string, args ...string) ([]byte, error) {
### internal/core/explain/endpoint.go (1)
  func ValidateEndpoint(raw string) error {
### internal/core/explain/explain.go (9)
  type Explanation struct {
  type Status string
  type Result struct {
  type AiExplainContext struct {
  type Meta = AiExplainContext
  func FromRule(m AiExplainContext) Explanation {
  type Header struct {
  type Client struct {
  func (c *Client) Explain(ctx context.Context, m Meta) (Explanation, bool) {
### internal/core/explain/startup.go (7)
  type StartupItemMeta struct {
  type StartupExplanation struct {
  type StartupOverviewContext struct {
  func ValidateStartupExplanation(e StartupExplanation) bool {
  func ValidateStartupOverview(s string) bool {
  func (c *Client) StartupItem(ctx context.Context, m StartupItemMeta) (StartupExplanation, bool) {
  func (c *Client) StartupOverview(ctx context.Context, m StartupOverviewContext) (string, bool) {
### internal/core/explain/stream.go (3)
  type Delta struct {
  type Usage struct {
  func (c *Client) ExplainStream(ctx context.Context, m Meta, onDelta func(Delta)) (Explanation, Usage, Result) {
### internal/core/explain/summary.go (5)
  type SummaryContext struct {
  type SummarySource struct {
  func SummaryPrompt(m SummaryContext) string {
  func ValidateSummary(s string) bool {
  func (c *Client) Summary(ctx context.Context, m SummaryContext) (string, bool) {
### internal/core/explain/system_analysis.go (8)
  type SystemAnalysisType string
  type SystemAnalysisContext struct {
  type SystemAnalysisResult struct {
  type Suggestion struct {
  type SystemAnalyzer interface {
  type MockSystemAnalyzer struct{}
  func NewMockSystemAnalyzer() *MockSystemAnalyzer {
  func (m *MockSystemAnalyzer) AnalyzeSystem(ctx context.Context, req SystemAnalysisContext) (SystemAnalysisResult, error) {
### internal/core/explain/system_analysis_service.go (3)
  type RealSystemAnalyzer struct {
  func NewRealSystemAnalyzer(client *Client) *RealSystemAnalyzer {
  func (r *RealSystemAnalyzer) AnalyzeSystem(ctx context.Context, req SystemAnalysisContext) (SystemAnalysisResult, error) {
### internal/core/explain/template.go (6)
  type Field struct {
  type Template struct{}
  var FourPart = Template{}
  func (Template) Fields() []Field {
  func (Template) Prompt(m AiExplainContext) string {
  func (Template) Validate(e Explanation) bool {
### internal/core/extras/extras.go (4)
  type LargeFile struct {
  func LargeFiles(ctx context.Context, roots []string, minMB, depth, limit int) []LargeFile {
  type PhotoGroup struct {
  func SimilarPhotos(ctx context.Context, roots []string, maxDist, limit int) []PhotoGroup {
### internal/core/extras/residue.go (5)
  type ResidueRisk string
  type Residue struct {
  func AppResidues(ctx context.Context, home string) []Residue {
  func InstalledApps() map[string]bool {
  func ReinstallGuard(paths []string, residues []Residue) bool {
### internal/core/fda/detect_darwin.go (1)
  func Detect() Detection {
### internal/core/fda/detect_other.go (1)
  func Detect() Detection {
### internal/core/fda/fda.go (3)
  type Status int
  type Detection struct {
  type Category struct {
### internal/core/gate/gate.go (11)
  type Decision string
  type Stage string
  type Config struct {
  type Result struct {
  func Check(stage Stage, cfg Config) Result {
  func ShouldDegrade(r Result) bool { return r.Decision == Degrade }
  func Blocked(r Result) bool { return r.Decision == Block }
  func Interval(ms int) time.Duration {
  type Snapshot struct {
  func Sample() Snapshot {
  func (s Snapshot) CPUUtilization() (float64, bool) {
### internal/core/gitstate/gitstate.go (9)
  type State struct {
  type Inspector struct {
  func NewInspector() *Inspector {
  func (i *Inspector) Inspect(dir string) State {
  func Inspect(dir string) State {
  func (s State) IsActive() bool {
  func (s State) NeedsReview() bool {
  func (s State) Reason() string {
  func RepoRoot(dir string) string {
### internal/core/guard/agent.go (5)
  type Agent struct {
  type Env struct {
  func DefaultEnv() Env {
  func (a Agent) Installed(env Env) bool {
  func Builtins() []Agent {
### internal/core/guard/guard.go (10)
  type AgentState struct {
  type Status struct {
  type Config struct {
  type Guard struct {
  func New(cfg Config) *Guard {
  func (g *Guard) Check(ctx context.Context) (Status, error) {
  func (g *Guard) LastStatus() Status {
  func (g *Guard) Veto(ctx context.Context, ruleID string) error {
  func (g *Guard) Start(ctx context.Context) {
  func (g *Guard) Stop() {
### internal/core/guard/process.go (5)
  type Lister interface {
  type CommandLineLister interface {
  type SystemLister struct{}
  func (SystemLister) Running(ctx context.Context) ([]string, error) {
  func (SystemLister) RunningCommandLines(ctx context.Context) (map[string]string, error) {
### internal/core/identity/identity.go (4)
  type FileIdentity struct {
  func (f FileIdentity) IsZero() bool {
  func Capture(path string) FileIdentity {
  func Verify(path string, snap FileIdentity) error {
### internal/core/identity/identity_unix.go (1)
  func FromInfo(fi os.FileInfo) FileIdentity {
### internal/core/identity/identity_windows.go (1)
  func FromInfo(fi os.FileInfo) FileIdentity {
### internal/core/installer/installer.go (4)
  type Item struct {
  type Result struct {
  func Scan(ctx context.Context, roots []string, protected func(string) error) (Result, error) {
  func DefaultRoots(home string) []string {
### internal/core/largefiles/largefiles.go (13)
  const CandidateFloorBytes int64 = 50 << 20
  var ResultLimit = 2000
  type Entry struct {
  type Result struct {
  type Exclusions struct {
  type Progress struct {
  type ProtectedCheck func(path string) error
  type Scanner struct {
  func New() *Scanner { return &Scanner{} }
  func (s *Scanner) Cancel() {
  func (s *Scanner) Canceled() bool { return s.canceled.Load() }
  func (s *Scanner) Scan(ctx context.Context, roots []string, minBytes int64, excl Exclusions, protected ProtectedCheck, onProgress func(Progress)) (Result, error) {
  func (s *Scanner) Filter(minBytes int64) Result {
### internal/core/largefiles/spotlight_darwin.go (1)
  func (s *Scanner) ScanSpotlight(ctx context.Context, roots []string, minBytes int64, excl Exclusions, protected ProtectedCheck, onProgress func(Progress)) (Result, error) {
### internal/core/largefiles/spotlight_other.go (1)
  func (s *Scanner) ScanSpotlight(_ context.Context, _ []string, _ int64, _ Exclusions, _ ProtectedCheck, _ func(Progress)) (Result, error) {
### internal/core/openpath/openpath.go (2)
  type Kind int
  func Validate(path string, kind Kind) (string, error) {
### internal/core/openpath/openpath_darwin.go (1)
  func Open(path string, kind Kind) error {
### internal/core/openpath/openpath_linux.go (1)
  func Open(path string, kind Kind) error {
### internal/core/openpath/openpath_windows.go (1)
  func Open(path string, kind Kind) error {
### internal/core/procmon/procmon.go (13)
  var DefaultPorts = []int{3000, 5173, 8000}
  type Process struct {
  type Zombie struct {
  type PortOwner struct {
  type Snapshot struct {
  type Runner func(ctx context.Context, name string, args ...string) ([]byte, error)
  type Collector struct {
  func New() *Collector {
  func (c *Collector) Snapshot(ctx context.Context) Snapshot {
  func ParseProcesses(out []byte) []Process {
  func ZombiesFrom(procs []Process) []Zombie {
  func ParsePorts(out []byte, allowed []int) []PortOwner {
  func (c *Collector) Terminate(ctx context.Context, pid int) error {
### internal/core/projects/projects.go (5)
  type Cache struct {
  type Project struct {
  type Report struct {
  func Discover(ctx context.Context, reg *rule.Registry, roots []string, minMB int) *Report {
  func Verdict(g gitstate.State) (verdict, reason string) {
### internal/core/projects/purge.go (4)
  type PurgeItem struct {
  type ProjectSkip struct {
  type PurgeOutcome struct {
  func Purge(ctx context.Context, reg *rule.Registry, exec clean.Executor, rep *Report, only map[string]bool, includeReview, dry bool) *PurgeOutcome {
### internal/core/quarantine/manifest.go (6)
  const BoundaryNotice = "会话数据只在本机内移动和保存，不会上传或离开本机，除非你显式导出。"
  const ManifestVersion = 1
  type State string
  type FileRecord struct {
  type ArtifactRecord struct {
  type Manifest struct {
### internal/core/quarantine/plan.go (9)
  type Artifact struct {
  type Session struct {
  type PlanItem struct {
  type Plan struct {
  type Confirmation struct {
  var ErrNotConfirmed = errors.New("quarantine: 清单未确认或确认与清单不一致")
  type Checker interface {
  func BuildPlan(sessions []Session, guard Checker, retentionDays int, now time.Time) *Plan {
  func (p *Plan) Confirm(sessionIDs []string, at time.Time) (Confirmation, error) {
### internal/core/quarantine/store.go (11)
  const DefaultRetentionDays = 30
  type Store struct {
  func Open(root string) (*Store, error) {
  func (s *Store) Root() string { return s.root }
  type Result struct {
  func (s *Store) Execute(ctx context.Context, p *Plan, c Confirmation, guard Checker) ([]Result, error) {
  func (s *Store) List() ([]Manifest, error) {
  func (s *Store) Restore(entryID string) error {
  type PurgeMode string
  func (s *Store) Purge(ctx context.Context, entryID string, mode PurgeMode, bin trash.Trash, force bool) error {
  func (s *Store) Expired() ([]Manifest, error) {
### internal/core/refcheck/configrefs.go (1)
  func ConfigRefs(name, bundleID string) []Evidence {
### internal/core/refcheck/refcheck.go (7)
  type Verdict string
  type Evidence struct {
  type Result struct {
  type Checker struct {
  func New(roots []string, perItemMs, globalMs int) *Checker {
  func Applicable(k rule.Kind) bool {
  func (c *Checker) Check(ctx context.Context, k rule.Kind, paths []string) Result {
### internal/core/rule/loader.go (7)
  type ValidationError struct {
  func Normalize(data []byte) (*Registry, error) {
  func (e ValidationError) Error() string {
  func Load(data []byte) (*Registry, error) {
  func LoadFile(path string) (*Registry, error) {
  func LoadBuiltin() (*Registry, error) {
  func (r Registry) Validate() []ValidationError {
### internal/core/rule/merge.go (4)
  type MergeWarning struct {
  func (w MergeWarning) Error() string { return w.Msg }
  type MergeOptions struct {
  func MergeInto(dst *Registry, src *Registry, opts MergeOptions) []MergeWarning {
### internal/core/rule/registry.go (4)
  type Registry struct {
  type GenericCacheRoot struct {
  type LargeScan struct {
  func (r *Registry) FindRule(id string) *Rule {
### internal/core/rule/rule.go (15)
  type Risk string
  func (r Risk) Selectable() bool {
  func (r Risk) NeedsSecondConfirm() bool {
  func (r Risk) AllowsCommand() bool {
  func (r Risk) DefaultSelected() bool { return r == RiskSafe }
  func (r Risk) Rank() int {
  type Kind string
  type PathMode string
  type Rule struct {
  func (r Rule) AppliesToPlatform(goos string) bool {
  func (r Rule) EffectiveCategory() string {
  func (r Rule) IsDiscovered() bool {
  func (r Rule) IsCommandBased() bool {
  func (r Rule) EffectiveKind() Kind {
  type LegacyDataType string
### internal/core/rulelint/lint.go (3)
  type Issue struct {
  type Result struct {
  func Run(reg *rule.Registry, home, goos string) *Result {
### internal/core/rulestats/rulestats.go (8)
  type Hit struct {
  type RuleStat struct {
  type Report struct {
  func Path() string {
  func Load() *Report {
  func EligibleIDs(reg *rule.Registry) []string {
  func Record(at time.Time, eligibleIDs []string, hits map[string]Hit) error {
  func Save(rep *Report) error {
### internal/core/safety/safety.go (21)
  var ProtectedNames = map[string]bool{
  var ProtectedExtensions = map[string]bool{
  const Recency = 24 * time.Hour
  type Verdict int
  type Policy struct {
  type RedlineCategory string
  type RedlinePath struct {
  func DefaultRedlines(home string) []RedlinePath {
  func NewPolicy(home string, protected, protectedPaths, denyGlobs []string, allowSymlinks bool) *Policy {
  func NewPolicyAllowUserDirs(home string, protected, protectedPaths, denyGlobs []string, allowSymlinks bool) *Policy {
  func NewPolicyWithAllowedPaths(home string, protected, protectedPaths, denyGlobs, allowPaths []string, allowSymlinks bool) *Policy {
  func NewPolicyAllowUserDirsWithAllowedPaths(home string, protected, protectedPaths, denyGlobs, allowPaths []string, allowSymlinks bool) *Policy {
  func NewDefaultPolicy(home string) *Policy {
  func (p *Policy) Check(target string) error { return p.checkInfo(target, nil) }
  func (p *Policy) CheckInfo(target string, info os.FileInfo) error { return p.checkInfo(target, info) }
  func (p *Policy) CheckAll(targets []string) error {
  func (p *Policy) CheckExecution(target string) error {
  func (p *Policy) Judge(absPath string, modTime time.Time) (Verdict, string) {
  func (p *Policy) SymlinkJailBroken(root, candidate string) (bool, error) {
  func (p *Policy) SafeRoot(root, path string) error {
  func (p *Policy) RedlineFor(target string) (RedlineCategory, string) {
### internal/core/scan/adaptive_config.go (11)
  type AdaptiveConfig struct {
  type LargeFileConfig struct {
  type DuplicateConfig struct {
  type DiskAnalysisConfig struct {
  type ProjectConfig struct {
  type ConfigGenerator struct {
  type SystemLoad struct {
  type ScanHistory struct {
  type UserPreferences struct {
  func NewConfigGenerator() *ConfigGenerator {
  func (g *ConfigGenerator) GenerateConfig(scanType ScanType, roots []string, hints map[string]interface{}) AdaptiveConfig {
### internal/core/scan/children.go (3)
  type Child struct {
  func ListChildren(ctx context.Context, policy *safety.Policy, root string) ([]Child, error) {
  func ListChildrenForMeasure(ctx context.Context, policy *safety.Policy, root string) ([]Child, error) {
### internal/core/scan/discover.go (1)
  func DiscoverProjectDirs(ctx context.Context, roots []string, marker, subdir string, maxDepth int) []string {
### internal/core/scan/narrow.go (1)
  func NarrowDiscoverRoots(scope, roots []string, home string) []string {
### internal/core/scan/optimizer.go (6)
  type ScanOptimizer struct {
  func NewScanOptimizer() *ScanOptimizer {
  type ScanStrategy struct {
  func (o *ScanOptimizer) RecommendStrategy(ctx context.Context, roots []string, minBytes int64) ScanStrategy {
  func (o *ScanOptimizer) RecordPerformance(path string, duration time.Duration, fileCount int64) {
  func (o *ScanOptimizer) EstimateScanTime(path string) (time.Duration, bool) {
### internal/core/scan/scan.go (9)
  type Candidate struct {
  const PathSizeMinBytes int64 = 1 << 20
  type PathSize struct {
  func (c Candidate) ExecutionPaths() []string {
  func (c Candidate) Selectable() bool { return c.Risk.Selectable() }
  type Skipped struct {
  type Measured struct {
  type Plan struct {
  func NewPlan(candidates []Candidate) *Plan {
### internal/core/scan/scanner.go (12)
  type Scanner struct {
  type DirIndex interface {
  func (s *Scanner) WithDirIndex(idx DirIndex) *Scanner {
  func (s *Scanner) WithWorkerLimit(n int) *Scanner {
  func (s *Scanner) WorkerLimitForTest() int { return s.workerLimit }
  type Progress struct {
  func New(reg *rule.Registry, policy *safety.Policy, home string) *Scanner {
  func (s *Scanner) WithProgress(fn func(Progress)) *Scanner {
  func (s *Scanner) WithMinAge(days int) *Scanner {
  func (s *Scanner) WithSizeRange(minMB, maxMB int) *Scanner {
  func (s *Scanner) Scan(ctx context.Context) (*Plan, error) {
  func MeasurePath(path string) (size int64, count int) {
### internal/core/scan/scheduler.go (13)
  type ScanType string
  type ScanPriority int
  type ScanJob struct {
  type SystemMetrics struct {
  type Scheduler struct {
  type SchedulerConfig struct {
  func DefaultConfig() SchedulerConfig {
  func NewScheduler(config SchedulerConfig) *Scheduler {
  func (s *Scheduler) Submit(ctx context.Context, jobType ScanType, priority ScanPriority, roots []string, params map[string]interface{}) (string, error) {
  func (s *Scheduler) Cancel(jobID string) bool {
  func (s *Scheduler) GetStatus(jobID string) (map[string]interface{}, bool) {
  func (s *Scheduler) GetSystemMetrics() SystemMetrics {
  func (s *Scheduler) RecommendConfig(jobType ScanType, roots []string) map[string]interface{} {
### internal/core/scan/scope.go (1)
  func (s *Scanner) WithScope(roots []string) *Scanner {
### internal/core/sessions/aggregate.go (9)
  const ViewSchemaVersion = 1
  const ViewDisclaimer = "聚合视图按项目目录与会话 ID 前缀分组，是认知辅助，不等于内容去重或合并。删除仍针对单个会话。"
  type AgeBuckets struct {
  type Group struct {
  type View struct {
  func Aggregate(infos []Info, prefixLen int, now time.Time) View {
  func SelectForQuarantine(v View, groupKeys []string, infos []Info) ([]Info, error) {
  func (v View) WriteJSON(w io.Writer) error {
  func (v View) WriteTable(w io.Writer) error {
### internal/core/sessions/discover.go (3)
  type Info struct {
  func Discover(home string) []Info {
  func DiscoverCtx(ctx context.Context, home string) []Info {
### internal/core/sessionsync/crypto.go (3)
  var ErrWrongPassphrase = errors.New("wrong passphrase or corrupted data")
  func Encrypt(w io.Writer, r io.Reader, passphrase string) error {
  func Decrypt(w io.Writer, r io.Reader, passphrase string) error {
### internal/core/sessionsync/sync.go (17)
  const ActiveWindow = time.Minute
  const StoreName = "CachePalSessions"
  var AllowedPrefixes = []string{
  type Config struct {
  var ErrNotConfigured = errors.New("session sync is not configured")
  func LoadConfig() (Config, error) {
  func SaveConfig(c Config) error {
  type RemoteSession struct {
  type Manifest struct {
  type PushResult struct {
  type PullResult struct {
  func Push(target, passphrase, home string, now time.Time) (*PushResult, error) {
  func Pull(target, passphrase, home string) (*PullResult, error) {
  type RemoteSummary struct {
  func ReadRemoteSummary(target string) RemoteSummary {
  type LocalSummary struct {
  func ReadLocalSummary(home string) LocalSummary {
### internal/core/skills/skills.go (4)
  type Info struct {
  type Summary struct {
  type Scanner struct {
  func (s Scanner) Scan() (*Summary, error) {
### internal/core/space/space.go (1)
  type Usage struct {
### internal/core/space/space_unix.go (1)
  func Read(path string) (Usage, bool) {
### internal/core/space/space_windows.go (1)
  func Read(path string) (Usage, bool) {
### internal/core/state/private.go (3)
  const PrivateDirPerm os.FileMode = 0o700
  const PrivateFilePerm os.FileMode = 0o600
  func WritePrivate(path string, data []byte) error {
### internal/core/state/state.go (9)
  func Dir() string {
  func SettingsPath() string {
  func ScanHistoryPath() string {
  func JournalDir() string {
  type Settings struct {
  func LoadSettings() Settings {
  type ScanRecord struct {
  func LoadScanHistory() []ScanRecord {
  func PendingJournals() []*clean.Journal {
### internal/core/sysmaint/contextmenu/contextmenu.go (7)
  type ExeStatus string
  type Entry struct {
  type ScanResult struct {
  type DeleteRequest struct {
  type DeleteDetail struct {
  type DeleteResult struct {
  var ErrUnsupported = fmt.Errorf("contextmenu: only supported on Windows")
### internal/core/sysmaint/contextmenu/contextmenu_other.go (3)
  func Scan(ctx context.Context) (ScanResult, error) {
  func Delete(reqs []DeleteRequest) DeleteResult {
  func BackupDir() (string, error) { return "", ErrUnsupported }
### internal/core/sysmaint/contextmenu/contextmenu_windows.go (3)
  func Scan(ctx context.Context) (ScanResult, error) {
  func Delete(reqs []DeleteRequest) DeleteResult {
  func BackupDir() (string, error) {
### internal/core/sysmaint/contextmenu/verdict.go (12)
  type ScanTarget struct {
  var ScanTargets = []ScanTarget{
  func IsDeletableSubpath(subpath string) bool {
  func IsCOMHandlerPath(subpath string) bool {
  func ExpandEnvVars(s string) string {
  func ClassifyExeStatus(exePath string) ExeStatus {
  func StatusRank(s ExeStatus) uint8 {
  func LooksLikeCLSID(value string) bool {
  func IsAbsolutePath(token string) bool {
  func ResolveBareModule(name string) string {
  func ExtractExePath(command string) string {
  func HandlerClsid(keyName, defaultValue string) string {
### internal/core/sysmaint/optimization/definitions_win.go (1)
  var WindowsDefinitions = []Item{
### internal/core/sysmaint/optimization/optimization.go (9)
  type Category string
  type Risk string
  type Target string
  type Item struct {
  var Definitions = []Item{
  func Platform() string { return runtime.GOOS }
  type Preset string
  func IsPreset(mode string) bool {
  func PresetDraft(items []Item, mode Preset) []string {
### internal/core/sysmaint/optimization/optimization_darwin.go (2)
  func Scan(ctx context.Context) ([]Item, error) {
  func Apply(ctx context.Context, id string, target Target) error {
### internal/core/sysmaint/optimization/optimization_other.go (4)
  func Scan(context.Context) ([]Item, error) {
  func Apply(context.Context, string, Target) error { return ErrUnsupported{} }
  type ErrUnsupported struct{}
  func (ErrUnsupported) Error() string { return "system optimization is unavailable on this platform" }
### internal/core/sysmaint/optimization/optimization_windows.go (2)
  func Scan(ctx context.Context) ([]Item, error) {
  func Apply(ctx context.Context, id string, target Target) error {
### internal/core/sysmaint/privacy/privacy.go (25)
  type Category string
  type Item struct {
  type ScanResult struct {
  type PermissionIssue struct {
  const BoundaryNotice = "仅清理本机能定位的浏览器缓存、历史、Cookies、站点数据与最近记录。" +
  var ExclusionNotice = []string{"密码", "钥匙串 / 系统凭据", "token / API Key", "AI 会话与隔离区", "未知站点数据"}
  type PlanItem struct {
  type Plan struct {
  type Confirmation struct {
  type ResultItem struct {
  type Result struct {
  type UndoReport struct {
  type Checker interface {
  type Engine struct {
  func NewEngine(exec clean.Executor, guard Checker) *Engine {
  type CatalogItem struct {
  func (e *Engine) Scan(ctx context.Context, home string) (*ScanResult, error) {
  func (e *Engine) Prepare(scanID string, only []string) (*Plan, error) {
  func (e *Engine) Confirm(planID string, itemIDs []string, secondConfirm bool) (Confirmation, error) {
  func (e *Engine) Execute(ctx context.Context, c Confirmation) (*Result, error) {
  func (e *Engine) Undo(taskID string) (*UndoReport, error) {
  func IsPermissionError(err error) bool {
  func NewPermissionIssue(paths []string, detail string) *PermissionIssue {
  func Platform() string { return runtime.GOOS }
  func ExclusionList() []string { return append([]string(nil), ExclusionNotice...) }
### internal/core/sysmaint/process/process.go (9)
  type Info struct {
  func (i Info) Name() string {
  type Lister interface {
  func DefaultLister() Lister { return defaultLister() }
  type KillOutcome string
  type KillRequest struct {
  type KillResult struct {
  func AgentMatch(procName string, agentNames []string) bool {
  var ErrUnsupported = fmt.Errorf("process: not supported on this platform")
### internal/core/sysmaint/process/process_unix.go (4)
  type PSLister struct{}
  func (PSLister) List() ([]Info, error) {
  func (PSLister) CurrentUser() string {
  func KillUser(req KillRequest, currentUser string) KillResult {
### internal/core/sysmaint/process/process_windows.go (4)
  type TasklistLister struct{}
  func (TasklistLister) List() ([]Info, error) {
  func (TasklistLister) CurrentUser() string {
  func KillUser(req KillRequest, currentUser string) KillResult {
### internal/core/sysmaint/refresh/diskhealth.go (1)
  func ReadDiskHealth(ctx context.Context) DiskHealth {
### internal/core/sysmaint/refresh/diskhealth_other.go (1)
  func ReadDiskHealth(context.Context) DiskHealth {
### internal/core/sysmaint/refresh/refresh.go (6)
  type Action struct {
  type Result struct {
  type DiskHealth struct {
  func Actions() []Action {
  func CommandFor(id string) ([]string, error) {
  func Run(ctx context.Context, id string) Result {
### internal/core/sysmaint/regresidue/regresidue.go (4)
  type Entry struct {
  type DeleteOutcome string
  type DeleteResult struct {
  var ErrUnsupported = fmt.Errorf("regresidue: only supported on Windows")
### internal/core/sysmaint/regresidue/regresidue_other.go (3)
  func Scan() ([]Entry, error) { return []Entry{}, nil }
  func ExportBackup(entries []Entry, backupDir string) (string, error) {
  func DeleteAll(entries []Entry) DeleteResult {
### internal/core/sysmaint/regresidue/regresidue_windows.go (3)
  func Scan() ([]Entry, error) {
  func ExportBackup(entries []Entry, backupDir string) (string, error) {
  func DeleteAll(entries []Entry) DeleteResult {
### internal/core/sysmaint/regresidue/verdict.go (4)
  var KnownEnvVars = []string{
  func ExpandEnvVars(s string) string {
  func ExtractExePath(command string) string {
  func DefinitelySafeToDelete(extractedPath string) bool {
### internal/core/sysmaint/slim/slim.go (6)
  type ItemID string
  type Item struct {
  type VHDDisk struct {
  type WinSxSResult struct {
  var ErrUnsupported = errors.New("slim: only supported on Windows")
  func CancelWinSxSAnalyze() bool {
### internal/core/sysmaint/slim/slim_other.go (2)
  func Items() []Item { return nil }
  func StartWinSxSAnalyze(onDone func(WinSxSResult)) bool { return false }
### internal/core/sysmaint/slim/slim_windows.go (3)
  func HibernationEnabled() bool {
  func Items() []Item {
  func StartWinSxSAnalyze(onDone func(WinSxSResult)) bool {
### internal/core/sysmaint/startup/ai_analysis.go (5)
  type StartupAnalysisData struct {
  type StartupItemDetail struct {
  type HighImpactItem struct {
  type StartupRecommendation struct {
  func GetAnalysisData() (StartupAnalysisData, error) {
### internal/core/sysmaint/startup/startup.go (5)
  type Source string
  type Item struct {
  type ToggleOutcome string
  type ToggleResult struct {
  var ErrUnsupported = fmt.Errorf("startup: not supported on this platform")
### internal/core/sysmaint/startup/startup_darwin.go (3)
  func Scan() ([]Item, error) {
  func Disable(item Item) ToggleResult {
  func Enable(item Item) ToggleResult {
### internal/core/sysmaint/startup/startup_other.go (3)
  func Scan() ([]Item, error) { return []Item{}, nil }
  func Disable(item Item) ToggleResult {
  func Enable(item Item) ToggleResult {
### internal/core/sysmaint/startup/startup_windows.go (3)
  func Scan() ([]Item, error) {
  func Disable(item Item) ToggleResult {
  func Enable(item Item) ToggleResult {
### internal/core/sysmaint/uninstall/ai_analysis.go (5)
  type AppAnalysisData struct {
  type AppDetail struct {
  type DuplicateApp struct {
  type AppRecommendation struct {
  func GetAppAnalysisData() (AppAnalysisData, error) {
### internal/core/sysmaint/uninstall/descriptions.go (4)
  func LookupDescription(bundleID, name, plistDescription string) string {
  func ResolveDescription(app App) string {
  func PlatformMatch(app App) *appcatalog.Match {
  func DescribeApp(app App) (desc, source, match string) {
### internal/core/sysmaint/uninstall/uninstall.go (9)
  type App struct {
  type ScanReport struct {
  type Leftover struct {
  const CatalogLeftoverKind = "catalog"
  func AutoSelect(l Leftover) bool {
  var ErrUnsupported = fmt.Errorf("uninstall: not supported on this platform")
  func PlatformSupported() bool {
  func SiblingIndex(apps []App) map[string][]string {
  func HasSibling(index map[string][]string, bundleID, excluding string) bool {
### internal/core/sysmaint/uninstall/uninstall_darwin.go (15)
  func RunningBundleIDs() map[string]bool {
  func RunningBundleIDsKnown() bool {
  func PlatformName() string { return "darwin" }
  func OfficialUninstallArgv(app App) ([]string, bool, string) {
  func InstalledApps() ([]App, error) {
  func InstalledAppsWithReport() ([]App, ScanReport, error) {
  func Protected(bundleID string) bool {
  func IsIgnoredOrphan(bundleID string) bool {
  func MarkIgnoredOrphan(bundleID string) bool {
  func NameVariants(name string) []string {
  func FindLeftovers(app App) []Leftover {
  func FindLeftoversWithIndex(app App, index map[string][]string) []Leftover {
  func AppMatch(app App) *appcatalog.Match {
  func SiblingInstallExists(bundleID, excluding string) bool {
  func StatSize(path string) int64 {
### internal/core/sysmaint/uninstall/uninstall_linux.go (13)
  func PlatformName() string { return "linux" }
  func OfficialUninstallArgv(app App) ([]string, bool, string) {
  func InstalledAppsWithReport() ([]App, ScanReport, error) {
  func InstalledApps() ([]App, error) {
  func FindLeftovers(app App) []Leftover { return nil }
  func FindLeftoversWithIndex(app App, index map[string][]string) []Leftover {
  func Protected(bundleID string) bool { return true }
  func RunningBundleIDs() map[string]bool { return map[string]bool{} }
  func RunningBundleIDsKnown() bool { return false }
  func StatSize(path string) int64 { return 0 }
  func SiblingInstallExists(bundleID, excluding string) bool { return false }
  func MarkIgnoredOrphan(bundleID string) bool { return false }
  func IsIgnoredOrphan(bundleID string) bool { return false }
### internal/core/sysmaint/uninstall/uninstall_other.go (12)
  func FindLeftovers(app App) []Leftover { return nil }
  func FindLeftoversWithIndex(app App, index map[string][]string) []Leftover { return nil }
  func Protected(bundleID string) bool { return strings.TrimSpace(bundleID) == "" }
  func RunningBundleIDs() map[string]bool { return map[string]bool{} }
  func RunningBundleIDsKnown() bool { return false }
  func SiblingInstallExists(bundleID, excluding string) bool { return false }
  func MarkIgnoredOrphan(bundleID string) bool { return false }
  func IsIgnoredOrphan(bundleID string) bool { return false }
  func PlatformName() string { return runtime.GOOS }
  func InstalledApps() ([]App, error) { return nil, ErrUnsupported }
  func InstalledAppsWithReport() ([]App, ScanReport, error) { return nil, ScanReport{}, ErrUnsupported }
  func StatSize(path string) int64 { return 0 }
### internal/core/sysmaint/uninstall/uninstall_windows.go (13)
  func PlatformName() string { return "windows" }
  func OfficialUninstallArgv(app App) ([]string, bool, string) {
  func InstalledAppsWithReport() ([]App, ScanReport, error) {
  func InstalledApps() ([]App, error) {
  func FindLeftovers(app App) []Leftover { return findWindowsLeftovers(app) }
  func FindLeftoversWithIndex(app App, index map[string][]string) []Leftover {
  func Protected(bundleID string) bool { return true }
  func RunningBundleIDs() map[string]bool { return map[string]bool{} }
  func RunningBundleIDsKnown() bool { return false }
  func StatSize(path string) int64 { return 0 }
  func SiblingInstallExists(bundleID, excluding string) bool { return false }
  func MarkIgnoredOrphan(bundleID string) bool { return false }
  func IsIgnoredOrphan(bundleID string) bool { return false }
### internal/core/sysstatus/machine_darwin.go (2)
  func (r *machineReader) Read(now time.Time) *MachineSample {
  func (r *machineReader) Close() {
### internal/core/sysstatus/machine_windows.go (2)
  func (s *windowsSampler) Read(now time.Time) *MachineSample {
  func (s *windowsSampler) Close() {}
### internal/core/sysstatus/sampler.go (5)
  type Sampler struct {
  func NewSampler() *Sampler {
  func (s *Sampler) MachineInfo() MachineInfo {
  func (s *Sampler) Snapshot() Sample {
  func (s *Sampler) Close() {
### internal/core/sysstatus/types.go (9)
  type MemoryStatus struct {
  type CPUStatus struct {
  type BatteryStatus struct {
  type DiskStat struct {
  type SSDInfo struct {
  type DisplayInfo struct {
  type MachineInfo struct {
  type MachineSample struct {
  type Sample struct {
### internal/core/trash/trash.go (6)
  type Trash interface {
  type Restorer interface {
  type Entry struct {
  type MoveError struct {
  func (e *MoveError) Error() string { return strings.Join(e.Reasons, "; ") }
  func (e *MoveError) Unwrap() error {
### internal/core/trash/trash_darwin.go (5)
  type DarwinTrash struct{}
  func New() Trash { return DarwinTrash{} }
  func (DarwinTrash) Name() string { return "macOS Trash" }
  func (DarwinTrash) Available() bool {
  func (DarwinTrash) Move(ctx context.Context, paths []string) ([]Entry, error) {
### internal/core/trash/trash_linux.go (5)
  type LinuxTrash struct{}
  func New() Trash { return LinuxTrash{} }
  func (t LinuxTrash) Name() string {
  func (t LinuxTrash) Available() bool { return t.command() != "" }
  func (t LinuxTrash) Move(ctx context.Context, paths []string) ([]Entry, error) {
### internal/core/trash/trash_other.go (5)
  type OtherTrash struct{}
  func New() Trash { return OtherTrash{} }
  func (OtherTrash) Name() string { return "unavailable (no trash backend)" }
  func (OtherTrash) Available() bool { return false }
  func (OtherTrash) Move(ctx context.Context, paths []string) ([]Entry, error) {
### internal/core/trash/trash_windows.go (6)
  type WindowsTrash struct{}
  func New() Trash { return WindowsTrash{} }
  func (WindowsTrash) Name() string { return "Windows Recycle Bin" }
  func (WindowsTrash) Available() bool {
  func (WindowsTrash) Move(ctx context.Context, paths []string) ([]Entry, error) {
  func (WindowsTrash) Restore(ctx context.Context, entry Entry) error {
### internal/fakeroot/fakeroot.go (2)
  type File struct {
  func New(t *testing.T) string {
### internal/mcp/auth.go (2)
  func WriteGrant(a grantAllowance, dir string) (string, error) {
  func RevokeGrant(dir string) error {
### internal/mcp/grant_ui.go (6)
  type GrantStatusDTO struct {
  func GrantStatus() GrantStatusDTO {
  type GrantOptions struct {
  func EnableGrant(opts GrantOptions) (string, error) {
  func DisableGrant() error { return RevokeGrant("") }
  func ClientConfig(client, exe, nonce string) string {
### internal/mcp/server.go (5)
  type Server struct {
  func New(in io.Reader, out io.Writer, eng *coreengine.Engine) *Server {
  func (s *Server) Serve() error {
  func ToolCount() int { return len(toolHandlers) }
  var ServerVersion = "dev"
### internal/policy/policy.go (9)
  type Capability string
  type Skip struct {
  type Budget struct {
  type Authorizer struct {
  func New(sp *safety.Policy, granted map[Capability]bool) *Authorizer {
  func NewWithBudget(sp *safety.Policy, granted map[Capability]bool, budget Budget) *Authorizer {
  func (a *Authorizer) WithRefChecker(c *refcheck.Checker) *Authorizer {
  func (a *Authorizer) Granted(c Capability) bool {
  func (a *Authorizer) AuthorizeAll(cands []scan.Candidate, allowSensitive bool) (deletable []scan.Candidate, skipped []Skip) {
### internal/services/ai_usage.go (9)
  type AIUsageService struct {
  type AIUsageModelDTO struct {
  type AIUsageAgentDTO struct {
  type AIUsageDTO struct {
  type AIAssetToolDTO struct {
  type AIAssetModelDTO struct {
  type AIAssetsDTO struct {
  func (s *AIUsageService) Usage(periodDays int) AIUsageDTO {
  func (s *AIUsageService) Assets() AIAssetsDTO {
### internal/services/aiagents.go (10)
  type AIAgentsService struct {
  func (s *AIAgentsService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  func (s *AIAgentsService) List() AIAgentsListDTO {
  type AgentItemDTO struct {
  type AgentScanDTO struct {
  type AIAgentsListDTO struct {
  type AgentTrashResultDTO struct {
  type AgentTrashItemDTO struct {
  func (s *AIAgentsService) Trash(paths []string) AgentTrashResultDTO {
  func (s *AIAgentsService) Undo(taskID string) bool {
### internal/services/aiexplain_service.go (14)
  type AiExplainDeltaDTO struct {
  type AiExplainDoneDTO struct {
  type AiItemRequestDTO struct {
  type AiExplainService struct {
  func NewAiExplainService(settings *SettingsService) *AiExplainService {
  func (s *AiExplainService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  func (s *AiExplainService) ExplainItem(item AiItemRequestDTO) string {
  func (s *AiExplainService) CancelExplain(requestID string) {
  func (s *AiExplainService) TestAIConnection() string {
  type SystemAnalysisRequestDTO struct {
  type SystemAnalysisResultDTO struct {
  type SystemSuggestionDTO struct {
  func (s *AiExplainService) AnalyzeSystem(req SystemAnalysisRequestDTO) SystemAnalysisResultDTO {
  func (s *AiExplainService) ExplainSummary() string {
### internal/services/appcatalog_service.go (6)
  type AppCatalogInfoDTO struct {
  type AppCatalogService struct {
  func (s *AppCatalogService) Info() AppCatalogInfoDTO {
  func (s *AppCatalogService) Update() (AppCatalogInfoDTO, error) {
  func IsAlreadyLatest(err error) bool { return errors.Is(err, errAlreadyLatest) }
  func (s *AppCatalogService) Reset() (AppCatalogInfoDTO, error) {
### internal/services/appupdates.go (12)
  type AppUpdateDTO struct {
  type AppUpgradeResultDTO struct {
  type AppUpdateProgressDTO struct {
  type AppUpdateItemDTO struct {
  type AppUpdateDoneDTO struct {
  type AppUpdatesService struct {
  func (s *AppUpdatesService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  func (s *AppUpdatesService) Supported() bool {
  func (s *AppUpdatesService) CachedUpdates() []AppUpdateDTO {
  func (s *AppUpdatesService) StartScan() string {
  func (s *AppUpdatesService) CancelScan() bool {
  func (s *AppUpdatesService) Upgrade(id string) AppUpgradeResultDTO {
### internal/services/autostart.go (2)
  const AutostartArg = "tray"
  func SyncAutostart(enabled bool) error {
### internal/services/backup_ledger.go (1)
  type BackupEntry struct {
### internal/services/catalog_signing.go (6)
  func (e ed25519Signer) Enforced() bool { return e.enforced }
  func (e ed25519Signer) Verify(assertion []byte, sig *RuleCatalogSignature) error {
  func (i invalidSigner) Enforced() bool { return true }
  func (i invalidSigner) Verify([]byte, *RuleCatalogSignature) error {
  func SetRuleStorePublicKeyForTest(pub string) { overrideRuleStorePublicKey = pub }
  func VerifyCatalogSignatureForTest(b []byte) error { return verifyCatalogSignature(b, nil) }
### internal/services/clean_journal.go (4)
  type PendingCleanDTO struct {
  type RecoverResultDTO struct {
  func (t *TaskService) PendingCleans() []PendingCleanDTO {
  func (t *TaskService) RecoverPending() RecoverResultDTO {
### internal/services/clean_snapshot.go (1)
  type CleanSnapshotEntryDTO struct {
### internal/services/cleanworkbench.go (9)
  type CleanWorkbenchEntryDTO struct {
  type CleanWorkbenchGroupDTO struct {
  type CleanWorkbenchDTO struct {
  type CleanWorkbenchCleanDTO struct {
  type CleanWorkbenchItemDTO struct {
  type CleanWorkbenchService struct {
  func (s *CleanWorkbenchService) Aggregate() CleanWorkbenchDTO {
  func (s *CleanWorkbenchService) Clean(keys []string, confirmMeasureOnly bool) CleanWorkbenchCleanDTO {
  func (s *CleanWorkbenchService) Undo(taskIDs []string) bool {
### internal/services/customcleanup.go (10)
  type CustomCleanupRuleDTO struct {
  type CustomCleanupPreferencesDTO struct {
  type CustomScanPrepareDTO struct {
  type CustomCleanupService struct {
  func (s *CustomCleanupService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  func (s *CustomCleanupService) LoadPreferences() CustomCleanupPreferencesDTO {
  func (s *CustomCleanupService) SavePreferences(prefs CustomCleanupPreferencesDTO) error {
  func (s *CustomCleanupService) PrepareScan(prefs CustomCleanupPreferencesDTO) (CustomScanPrepareDTO, error) {
  func (s *CustomCleanupService) SelectFolders() []string {
  func (s *CustomCleanupService) Reveal(path string) string {
### internal/services/customscan.go (5)
  func (s *LargeFilesService) ScanCustom(scanID string, prefs CustomCleanupPreferencesDTO, minMB int) string {
  func (s *DuplicatesService) ScanCustom(scanID string, prefs CustomCleanupPreferencesDTO, minKB int) string {
  func (s *WorkbenchService) ProjectsReportCustom(scanID string, prefs CustomCleanupPreferencesDTO, minMB int) (*projects.Report, error) {
  func (s *DiskAnalysisService) StartScanCustom(scanID string, prefs CustomCleanupPreferencesDTO) string {
  func (t *TaskService) ScanCustom(scanID string, prefs CustomCleanupPreferencesDTO) (SummaryDTO, error) {
### internal/services/disk.go (1)
  func (t *TaskService) Disk() DiskDTO {
### internal/services/diskanalysis.go (33)
  type DiskVolumeDTO struct {
  type DiskVolumeListDTO struct {
  type DiskFoldersDTO struct {
  type DiskCoverageDTO struct {
  type DiskScanDoneDTO struct {
  type DiskEntryDTO struct {
  type DiskDirNodeDTO struct {
  type DiskAnalysisResultDTO struct {
  type DiskShallowDTO struct {
  type DiskRemainderPageDTO struct {
  type DiskSnapshotMetaDTO struct {
  type DiskSnapshotListDTO struct {
  type DiskDirDeltaDTO struct {
  type DiskDiffDTO struct {
  type DiskAnalysisService struct {
  func (s *DiskAnalysisService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  func (s *DiskAnalysisService) ServiceShutdown() error {
  func (s *DiskAnalysisService) SelectFolder() string {
  func (s *DiskAnalysisService) Volumes() DiskVolumeListDTO {
  func (s *DiskAnalysisService) StandardFolders() DiskFoldersDTO {
  func (s *DiskAnalysisService) ScanShallow(dir string, mode string) (DiskShallowDTO, error) {
  func IsQuickScanUnavailable(err error) bool {
  func (s *DiskAnalysisService) StartScan(root string) string {
  func (s *DiskAnalysisService) CancelScan() bool {
  func (s *DiskAnalysisService) Result(scanID string) DiskAnalysisResultDTO {
  func (s *DiskAnalysisService) Remainder(scanID string, offset, limit int) DiskRemainderPageDTO {
  func (s *DiskAnalysisService) Snapshots(root string) DiskSnapshotListDTO {
  func (s *DiskAnalysisService) Diff(root, idA, idB string) DiskDiffDTO {
  func (s *DiskAnalysisService) Reveal(path string) string {
  func (s *DiskAnalysisService) Delete(scanID string, paths []string) FileCleanResultDTO {
  func (s *DiskAnalysisService) Undo(taskID string) bool {
  func (s *DiskAnalysisService) History() []HistoryDTO {
  func (s *DiskAnalysisService) ClearHistory() {
### internal/services/elevated_guide.go (2)
  type ElevatedGuideResultDTO struct {
  func (t *TaskService) RunElevatedGuide(ruleID string, confirm bool) ElevatedGuideResultDTO {
### internal/services/fda.go (3)
  type FDADTO struct {
  func (s *SettingsService) FDAStatus() FDADTO {
  func (s *SettingsService) OpenPrivacySettings() string {
### internal/services/file_archive.go (5)
  type FileArchiveDTO struct {
  type FileArchivePreviewDTO struct {
  type FileArchiveResultDTO struct {
  func (t *TaskService) FileArchivePreview() FileArchivePreviewDTO {
  func (t *TaskService) FileArchive(paths []string) FileArchiveResultDTO {
### internal/services/fileclean.go (9)
  type FileCleanProgressDTO struct {
  type FileCleanItemDTO struct {
  type FileCleanResultDTO struct {
  type LargeFileEntryDTO struct {
  type LargeFilesResultDTO struct {
  type DupEntryDTO struct {
  type DupGroupDTO struct {
  type DuplicatesResultDTO struct {
  type DupGroupsPageDTO struct {
### internal/services/fileclean_dupes.go (10)
  type DuplicatesService struct {
  func (s *DuplicatesService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  func (s *DuplicatesService) SelectFolder() string {
  func (s *DuplicatesService) Scan(locations []string, minKB int) string {
  func (s *DuplicatesService) GetGroups(scanID string, offset, limit int) DupGroupsPageDTO {
  func (s *DuplicatesService) Cancel() bool {
  func (s *DuplicatesService) Delete(scanID string, paths []string) FileCleanResultDTO {
  func (s *DuplicatesService) Undo(taskID string) bool {
  func (s *DuplicatesService) History() []HistoryDTO {
  func (s *DuplicatesService) ClearHistory() {
### internal/services/fileclean_large.go (10)
  type LargeFilesService struct {
  func (s *LargeFilesService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  func (s *LargeFilesService) SelectFolder() string {
  func (s *LargeFilesService) Scan(roots []string, minMB int, mode string) string {
  func (s *LargeFilesService) Filter(scanID string, minMB int) LargeFilesResultDTO {
  func (s *LargeFilesService) Cancel() bool {
  func (s *LargeFilesService) Delete(scanID string, paths []string) FileCleanResultDTO {
  func (s *LargeFilesService) Undo(taskID string) bool {
  func (s *LargeFilesService) History() []HistoryDTO {
  func (s *LargeFilesService) ClearHistory() {
### internal/services/greet.go (2)
  type GreetService struct{}
  func (g *GreetService) Greet(name string) string {
### internal/services/i18n_go.go (4)
  func UILabel(ss *SettingsService, key string) string {
  func LangFor(ss *SettingsService) string {
  func SettingBool(ss *SettingsService, key string) bool {
  func TrText(lang, key string, args ...any) string {
### internal/services/installer.go (12)
  type InstallerItemDTO struct {
  type InstallerResultDTO struct {
  type InstallerService struct {
  func (s *InstallerService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  func (s *InstallerService) DefaultRoots() []string {
  func (s *InstallerService) SelectFolder() string {
  func (s *InstallerService) Scan(roots []string) InstallerResultDTO {
  func (s *InstallerService) Delete(scanID string, paths []string) FileCleanResultDTO {
  func (s *InstallerService) Undo(taskID string) bool {
  func (s *InstallerService) History() []HistoryDTO {
  func (s *InstallerService) Reveal(path string) string {
  func (s *InstallerService) ClearHistory() {
### internal/services/open_path.go (2)
  func (s *SettingsService) OpenPath(p string) string {
  func (s *SettingsService) OpenFile(p string) string {
### internal/services/overview.go (5)
  type OverviewDTO struct {
  type DeviceStatusDTO struct {
  type HardwareInfoDTO struct {
  type CleanupStatusDTO struct {
  func (t *TaskService) Overview() OverviewDTO {
### internal/services/overview_disks.go (1)
  type OverviewDiskDTO struct {
### internal/services/process_diag.go (4)
  type ProcessDiagnosticsDTO struct {
  type TerminateResultDTO struct {
  func (t *TaskService) ProcessDiagnostics() ProcessDiagnosticsDTO {
  func (t *TaskService) TerminatePortProcess(pid int, port int, confirm bool) TerminateResultDTO {
### internal/services/protocol.go (3)
  const ProtocolScheme = "cachepal"
  type ProtocolAction string
  func ParseProtocolAction(args []string) ProtocolAction {
### internal/services/quarantine.go (20)
  type QuarantineService struct {
  func (s *QuarantineService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  type QuarantineSessionDTO struct {
  type QuarantineGroupDTO struct {
  type QuarantinePreviewDTO struct {
  type QuarantineItemDTO struct {
  type QuarantinePlanDTO struct {
  type QuarantineConfirmDTO struct {
  type QuarantineResultDTO struct {
  type QuarantineExecuteDTO struct {
  type QuarantineEntryDTO struct {
  type QuarantineListDTO struct {
  type QuarantineOpDTO struct {
  func (s *QuarantineService) Preview(prefixLen int) QuarantinePreviewDTO {
  func (s *QuarantineService) Prepare(retentionDays int) QuarantinePlanDTO {
  func (s *QuarantineService) Confirm(planID string, sessionIDs []string) (QuarantineConfirmDTO, error) {
  func (s *QuarantineService) Execute(c QuarantineConfirmDTO) QuarantineExecuteDTO {
  func (s *QuarantineService) List() QuarantineListDTO {
  func (s *QuarantineService) Restore(entryID string) QuarantineOpDTO {
  func (s *QuarantineService) Purge(entryID, mode string, permanentConfirm, force bool) QuarantineOpDTO {
### internal/services/residue.go (3)
  type ResidueDTO struct {
  func (t *TaskService) ListResidues() []ResidueDTO {
  func (t *TaskService) ResidueReinstallGuard(paths []string) bool {
### internal/services/restore_center.go (6)
  type RestoreCenterService struct {
  type RestoreCenterEntryDTO struct {
  type RestoreCenterDTO struct {
  func (s *RestoreCenterService) List() RestoreCenterDTO {
  func (s *RestoreCenterService) Undo(taskID string) string {
  func (s *RestoreCenterService) OpenBackupLocation(location string) string {
### internal/services/rule_overrides.go (5)
  type RuleEditDTO struct {
  type CustomRuleCreateDTO struct {
  func (t *TaskService) SaveBuiltinRuleEdit(edit RuleEditDTO) string {
  func (t *TaskService) ResetBuiltinRuleEdit(id string) string {
  func (t *TaskService) CreateCustomRule(input CustomRuleCreateDTO) string {
### internal/services/rule_stats.go (1)
  func (t *TaskService) RuleStats() *rulestats.Report {
### internal/services/rule_store.go (22)
  type RuleCatalogEntry struct {
  type RuleCatalog struct {
  type RuleCatalogSignature struct {
  type RulePackManifest struct {
  type InstalledRulePack struct {
  type RulePackLedger struct {
  type RemotePackDTO struct {
  type RuleStoreStatusDTO struct {
  type InstalledPackDTO struct {
  type RulePackRuleDTO struct {
  type RulePackPreviewDTO struct {
  type RuleStoreService struct {
  func (s *RuleStoreService) ListRemotePacks() ([]RemotePackDTO, error) {
  func (s *RuleStoreService) RefreshRemotePacks() ([]RemotePackDTO, error) {
  func (s *RuleStoreService) StoreStatus() RuleStoreStatusDTO {
  func (s *RuleStoreService) ChooseRulePackFile() string {
  func (s *RuleStoreService) InstallLocalRulePack(path string) string {
  func (s *RuleStoreService) DownloadAndInstallRulePack(id string) string {
  func (s *RuleStoreService) PreviewRulePack(id string) (RulePackPreviewDTO, error) {
  func (s *RuleStoreService) UninstallRulePack(id string) string {
  func (s *RuleStoreService) SetRulePackEnabled(id string, enabled bool) string {
  func (s *RuleStoreService) ListInstalledRulePacks() []InstalledPackDTO {
### internal/services/rules_list.go (2)
  type RuleDTO struct {
  func (t *TaskService) ListRules() []RuleDTO {
### internal/services/scan_cache.go (1)
  func (t *TaskService) LastScan() SummaryDTO {
### internal/services/scan_history.go (2)
  type ScanHistoryDTO struct {
  func (t *TaskService) GetScanHistory() []ScanHistoryDTO {
### internal/services/scan_monitor.go (7)
  type ScanPerformanceRecord struct {
  type ScanMonitor struct {
  func NewScanMonitor(dataPath string) *ScanMonitor {
  func (m *ScanMonitor) Record(record ScanPerformanceRecord) {
  func (m *ScanMonitor) GetStats(scanType string, days int) []ScanPerformanceRecord {
  func (m *ScanMonitor) GetAveragePerformance(scanType string, days int) map[string]float64 {
  func (m *ScanMonitor) RecommendOptimization(scanType string, roots []string, minBytes int64) map[string]interface{} {
### internal/services/scan_trend.go (8)
  type ScanTrendDTO struct {
  type TrendDirDTO struct {
  type TrendSourceDTO struct {
  type GrowthDTO struct {
  type DirGrowthDTO struct {
  type TrendResultDTO struct {
  type APFSDTO struct {
  func (t *TaskService) ScanTrend() TrendResultDTO {
### internal/services/session_archive.go (5)
  type ArchiveDecisionDTO struct {
  type ArchivePreviewDTO struct {
  type ArchiveResultDTO struct {
  func (t *TaskService) ArchivePreview() ArchivePreviewDTO {
  func (t *TaskService) ArchiveSessions(paths []string) ArchiveResultDTO {
### internal/services/session_sync.go (9)
  type SessionSyncDTO struct {
  type SessionSyncStatusDTO struct {
  type SessionSyncPushDTO struct {
  type SessionSyncPullDTO struct {
  func (t *TaskService) GetSessionSyncConfig() SessionSyncDTO {
  func (t *TaskService) SaveSessionSyncConfig(target, passphrase string) error {
  func (t *TaskService) SessionSyncStatus() SessionSyncStatusDTO {
  func (t *TaskService) SessionSyncPush() SessionSyncPushDTO {
  func (t *TaskService) SessionSyncPull() SessionSyncPullDTO {
### internal/services/settings.go (8)
  type SettingsService struct {
  type AiHeader struct {
  type ModelPrice struct {
  type Settings struct {
  func (s *SettingsService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  func (s *SettingsService) DefaultSettings() Settings {
  func (s *SettingsService) LoadSettings() Settings {
  func (s *SettingsService) SaveSettings(st Settings) string {
### internal/services/settings_transfer.go (4)
  type SettingsTransferPreviewDTO struct {
  func (s *SettingsService) ExportCleanupSettings() string {
  func (s *SettingsService) ImportCleanupSettingsPreview() SettingsTransferPreviewDTO {
  func (s *SettingsService) ApplyCleanupSettingsImport(preview SettingsTransferPreviewDTO) string {
### internal/services/skills.go (10)
  type SkillsService struct {
  func (s *SkillsService) CancelSkillUpdateCheck() bool {
  func (s *SkillsService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  func (s *SkillsService) List() SkillsListDTO {
  type SkillInfoDTO struct {
  type SkillsListDTO struct {
  type SkillTrashResultDTO struct {
  type SkillTrashItemDTO struct {
  func (s *SkillsService) Trash(paths []string) SkillTrashResultDTO {
  func (s *SkillsService) Undo(taskID string) bool {
### internal/services/skills_history.go (3)
  type SkillVersion struct {
  func (s *SkillsService) ListSkillHistory(folder string) ([]SkillVersion, error) {
  func (s *SkillsService) RestoreSkillVersion(id string, replace bool) error {
### internal/services/skills_manage.go (17)
  type SkillUpdateDTO struct {
  type SkillOrigin struct {
  type SkillUpdate struct {
  type SkillUpgradeRequest struct {
  type SkillUpgradeResult struct {
  func (s *SkillsService) ListSkillOrigins() []SkillUpdate {
  func (s *SkillsService) CheckSkillUpdates() []SkillUpdate {
  func (s *SkillsService) UpgradeSkills(reqs []SkillUpgradeRequest) []SkillUpgradeResult {
  type SkillInstallTargetDTO struct {
  func (s *SkillsService) ListSkillInstallTargets() []SkillInstallTargetDTO {
  type SkillCatalogEntryDTO struct {
  type SkillDiscoveryEntryDTO struct {
  func (s *SkillsService) BrowseSkillRepository(repo, ref, subdir string) ([]SkillCatalogEntryDTO, error) {
  func (s *SkillsService) SearchSkillCatalog(query string) ([]SkillDiscoveryEntryDTO, error) {
  type SkillCatalogInstallResultDTO struct {
  func (s *SkillsService) InstallCatalogSkill(chosen SkillOrigin, dirs []string) ([]SkillCatalogInstallResultDTO, error) {
  func (s *SkillsService) BindCatalogSkillSource(folder string, chosen SkillOrigin) (SkillUpdate, error) {
### internal/services/space_history.go (1)
  func (t *TaskService) ClearSpaceHistory() {
### internal/services/startup_ai.go (4)
  type StartupAIItemDTO struct {
  type StartupAIOverviewDTO struct {
  func (s *StartupService) ExplainItem(label string) StartupAIItemDTO {
  func (s *StartupService) ExplainOverview() StartupAIOverviewDTO {
### internal/services/sysmaint_contextmenu.go (8)
  type ContextMenuEntryDTO = contextmenu.Entry
  type ContextMenuScanDTO struct {
  type ContextMenuDeleteDTO = contextmenu.DeleteResult
  type ContextMenuService struct {
  func (s *ContextMenuService) CancelScan() bool {
  func (s *ContextMenuService) Scan() ContextMenuScanDTO {
  func (s *ContextMenuService) Delete(reqs []contextmenu.DeleteRequest) ContextMenuDeleteDTO {
  func (s *ContextMenuService) OpenBackupDir() string {
### internal/services/sysmaint_optimization.go (13)
  type SystemOptimizationItemDTO struct {
  type SystemOptimizationCatalogDTO struct {
  type SystemOptimizationChangeDTO struct {
  type SystemOptimizationPlanDTO struct {
  type SystemOptimizationResultItemDTO struct {
  type SystemOptimizationResultDTO struct {
  type SystemOptimizationPresetDTO struct {
  type SystemOptimizationService struct {
  func (s *SystemOptimizationService) CancelScan() bool {
  func (s *SystemOptimizationService) Scan() SystemOptimizationCatalogDTO {
  func (s *SystemOptimizationService) Preset(scanID string, mode string) SystemOptimizationPresetDTO {
  func (s *SystemOptimizationService) Prepare(scanID string, changes []SystemOptimizationChangeDTO) SystemOptimizationPlanDTO {
  func (s *SystemOptimizationService) Execute(planID string) SystemOptimizationResultDTO {
### internal/services/sysmaint_privacy.go (17)
  type PrivacyService struct {
  func (s *PrivacyService) CancelScan() bool {
  func (s *PrivacyService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  type PrivacyItemDTO struct {
  type PrivacyScanDTO struct {
  type PrivacyPermissionDTO struct {
  type PrivacyPlanItemDTO struct {
  type PrivacyPlanDTO struct {
  type PrivacyConfirmDTO struct {
  type PrivacyResultItemDTO struct {
  type PrivacyExecuteDTO struct {
  type PrivacyUndoDTO struct {
  func (s *PrivacyService) Scan() PrivacyScanDTO {
  func (s *PrivacyService) Prepare(scanID string, ids []string) PrivacyPlanDTO {
  func (s *PrivacyService) Confirm(planID string, itemIDs []string, secondConfirm bool) PrivacyConfirmDTO {
  func (s *PrivacyService) Execute(c PrivacyConfirmDTO) PrivacyExecuteDTO {
  func (s *PrivacyService) Undo(taskID string) PrivacyUndoDTO {
### internal/services/sysmaint_process.go (6)
  type ProcessDTO struct {
  type ProcessListDTO struct {
  type KillOutcomeDTO struct {
  type ProcessService struct {
  func (s *ProcessService) List(page int, pageSize int, query string) ProcessListDTO {
  func (s *ProcessService) Kill(pid int32, force bool) KillOutcomeDTO {
### internal/services/sysmaint_refresh.go (5)
  type RefreshService struct {
  func (s *RefreshService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  func (s *RefreshService) Actions() []refresh.Action {
  func (s *RefreshService) DiskHealth() refresh.DiskHealth {
  func (s *RefreshService) Run(id string) refresh.Result {
### internal/services/sysmaint_registry.go (7)
  type RegistryEntryDTO struct {
  type RegistryScanDTO struct {
  type RegistryDeleteDTO struct {
  type RegistryService struct {
  func (s *RegistryService) CancelScan() bool {
  func (s *RegistryService) Scan() RegistryScanDTO {
  func (s *RegistryService) Delete(names []string) RegistryDeleteDTO {
### internal/services/sysmaint_slim.go (9)
  type SlimItemDTO struct {
  type SlimVHDDiskDTO struct {
  type SlimListDTO struct {
  type SlimWinSxSDTO struct {
  type SlimService struct {
  func (s *SlimService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  func (s *SlimService) List() SlimListDTO {
  func (s *SlimService) AnalyzeWinSxS() SlimWinSxSDTO {
  func (s *SlimService) CancelWinSxSAnalyze() bool {
### internal/services/sysmaint_startup.go (6)
  type StartupItemDTO struct {
  type StartupListDTO struct {
  type StartupToggleDTO struct {
  type StartupService struct {
  func (s *StartupService) List() StartupListDTO {
  func (s *StartupService) Toggle(label string, enable bool) StartupToggleDTO {
### internal/services/sysmaint_uninstall.go (26)
  type AppDTO struct {
  type ConfigRefDTO struct {
  type StartupRefDTO struct {
  type LeftoverDTO struct {
  type AppListDTO struct {
  type UninstallScanProgressDTO struct {
  type UninstallScanItemDTO struct {
  type UninstallSizeItemDTO struct {
  type UninstallScanDoneDTO struct {
  type UninstallItemDTO struct {
  type UninstallResultDTO struct {
  type OfficialUninstallResultDTO struct {
  type UninstallService struct {
  func (s *UninstallService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  func (s *UninstallService) IgnoreOrphan(bundleID string) bool {
  func (s *UninstallService) List() AppListDTO {
  func (s *UninstallService) CachedList() AppListDTO {
  func (s *UninstallService) StartScan() string {
  func (s *UninstallService) CancelScan() bool {
  func (s *UninstallService) Size(path string) int64 {
  func (s *UninstallService) Uninstall(appPath string, leftoverPaths []string) UninstallResultDTO {
  func (s *UninstallService) CleanResidues(paths []string) UninstallResultDTO {
  func (s *UninstallService) ExecuteOfficialUninstall(appPath string, confirm bool) OfficialUninstallResultDTO {
  func (s *UninstallService) History() []HistoryDTO {
  func (s *UninstallService) ClearHistory() {
  func (s *UninstallService) Undo(taskID string) bool {
### internal/services/systemstatus.go (4)
  type SystemStatusService struct {
  func NewSystemStatusService() *SystemStatusService {
  func (s *SystemStatusService) Snapshot() sysstatus.Sample {
  func (s *SystemStatusService) MachineInfo() sysstatus.MachineInfo {
### internal/services/task.go (14)
  type TaskService struct {
  func (t *TaskService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  type ScanProgressDTO struct {
  type CleanProgressDTO struct {
  type ScanProgressSnapshot struct {
  func (t *TaskService) ScanProgress() ScanProgressSnapshot {
  func (t *TaskService) CancelScan() bool {
  func (t *TaskService) Scan() (SummaryDTO, error) {
  func (t *TaskService) ScanFromProtocol() (SummaryDTO, error) {
  func (t *TaskService) Clean(ids []string, confirmMeasureOnly bool) CleanResultDTO {
  func (t *TaskService) CleanWith(ids []string, opts CleanOptions) CleanResultDTO {
  func (t *TaskService) Undo(taskID string) bool {
  func (t *TaskService) GetHistory() []HistoryDTO {
  func (t *TaskService) Agents() []AgentStatsDTO {
### internal/services/task_children.go (3)
  func ChildKey(ruleID, path string) string {
  type ChildDTO struct {
  func (t *TaskService) ListChildren(ruleID, dirPath string) []ChildDTO {
### internal/services/task_dto.go (14)
  type SourceDTO struct {
  type ItemDTO struct {
  type PathSizeDTO struct {
  type Regenerability string
  type DiskDTO struct {
  type ScanSkippedDTO struct {
  type ScanCoverageDTO struct {
  type SummaryDTO struct {
  type CleanOptions struct {
  type CleanResultDTO struct {
  type SpaceReconcileDTO struct {
  type CleanItemDTO struct {
  type AgentStatsDTO struct {
  type HistoryDTO struct {
### internal/services/update.go (7)
  type UpdateStatusDTO struct {
  type UpdateService struct {
  func (s *UpdateService) ServiceStartup(ctx context.Context, _ application.ServiceOptions) error {
  func (s *UpdateService) Status() UpdateStatusDTO {
  func (s *UpdateService) Check() UpdateStatusDTO {
  func (s *UpdateService) Download() UpdateStatusDTO {
  func (s *UpdateService) Apply() string {
### internal/services/workbench.go (9)
  type WorkbenchService struct {
  func NewWorkbenchService() *WorkbenchService {
  type MCPSetupDTO struct {
  func (s *WorkbenchService) MCPSetup() MCPSetupDTO {
  func (s *WorkbenchService) EnableMCPDelete(ruleAllowlist []string, maxBytesMB int64, ttlHours int) MCPSetupDTO {
  func (s *WorkbenchService) DisableMCPDelete() MCPSetupDTO {
  func (s *WorkbenchService) ProjectsReport(roots []string, minMB int) *projects.Report {
  func (s *WorkbenchService) PurgeProjects(roots, only []string, includeReview, confirm bool) *projects.PurgeOutcome {
  func (s *WorkbenchService) AttributionReport() *attribution.Report {
### internal/update/update.go (19)
  var Version = "dev"
  func Feed() string {
  var ErrNotWritable = errors.New("没有权限替换程序所在的文件夹，请到下载页手动下载新版本")
  var ErrNotBundle = errors.New("当前不是从 .app 启动，无法自动更新，请到下载页手动下载")
  var ErrNotSupported = errors.New("当前平台暂不支持自动更新")
  type Release struct {
  type Asset struct {
  func Latest(ctx context.Context) (*Release, error) {
  func Newer(a, b string) bool {
  func Released(v string) bool {
  func AssetName() string { return assetNameFor(runtime.GOOS, runtime.GOARCH) }
  func CanReplace() bool {
  func Download(ctx context.Context, a Asset, path string, progress func(done, total int64)) error {
  func (c *counter) Read(p []byte) (int, error) {
  func Stage(ctx context.Context, rel *Release, progress func(done, total int64)) (string, error) {
  func Install(staged string) error {
  func Self() (string, error) { return selfPath() }
  func Relaunch(self string) error {
  func RemoveOld() {
### scripts/appcatalog/translate.go (3)
  func (e *rateLimitError) Error() string { return e.msg }
  func (t *translator) Names() []string {
  func (t *translator) TranslateBatch(texts []string) ([]string, error) {
```

## B. struct / interface 完整定义（含 TOML / JSON tag）

```text
### internal/app/panel_service.go
type PanelService struct {
hidePanel func()
showMain  func()
emit      func(string)
quit      func()
}

### internal/cli/cli.go
type engine struct {
reg      *rule.Registry
policy   *safety.Policy
executor clean.Executor
guard    *guard.Guard
}

### internal/cli/cli.go
type scanOutput struct {
// Scope 是本次实际使用的扫描范围（空 = 全盘）。
Scope      []string         `json:"scope"`
ScannedAt  string           `json:"scannedAt"`
Candidates []scan.Candidate `json:"candidates"`
TotalBytes int64            `json:"totalBytes"`
}

### internal/cli/cli.go
type cleanOutput struct {
DryRun  bool           `json:"dryRun"`
Results []clean.Result `json:"results"`
// Reclaimed 是实际移入回收站的字节数（dry-run 时为 0）。
Reclaimed int64 `json:"reclaimed"`
}

### internal/cli/cli.go
type skillsTrashOutput struct {
DryRun    bool                 `json:"dryRun"`
Results   []clean.Result       `json:"results"`
Reclaimed int64                `json:"reclaimed"`
Skipped   []skillsTrashSkipped `json:"skipped"`
}

### internal/cli/cli.go
type skillsTrashSkipped struct {
Path   string `json:"path"`
Reason string `json:"reason"`
}

### internal/cli/cli.go
type planOutput struct {
Scope     []string         `json:"scope"`
ScannedAt string           `json:"scannedAt"`
Plan      []planItemOutput `json:"plan"`
// TotalBytes 是默认勾选候选的体积合计（与 scan 的口径一致）。
TotalBytes int64 `json:"totalBytes"`
// TotalAllBytes 是全部候选（含未默认勾选）的体积合计，供脚本评估上限。
TotalAllBytes int64 `json:"totalAllBytes"`
// TotalSelected 是默认勾选的候选数。
TotalSelected int `json:"totalSelected"`
}

### internal/cli/cli.go
type planItemOutput struct {
RuleID     string   `json:"ruleId"`
Name       string   `json:"name"`
Risk       string   `json:"risk"`
Kind       string   `json:"kind"`
Selected   bool     `json:"selected"`
Selectable bool     `json:"selectable"`
SizeBytes  int64    `json:"sizeBytes"`
ItemCount  int      `json:"itemCount"`
Paths      []string `json:"paths"`
}

### internal/cli/cli.go
type historyOutput struct {
Scans   []historyScanOutput  `json:"scans"`
Pending []historyPendingItem `json:"pending"`
}

### internal/cli/cli.go
type historyScanOutput struct {
StartedAt        string `json:"startedAt"`
DurationMs       int64  `json:"durationMs"`
SourceCount      int    `json:"sourceCount"`
ItemCount        int    `json:"itemCount"`
ReclaimableBytes int64  `json:"reclaimableBytes"`
}

### internal/cli/cli.go
type historyPendingItem struct {
TaskID         string `json:"taskId"`
StartedAt      string `json:"startedAt"`
Method         string `json:"method"`
MovedCount     int    `json:"movedCount"`
UncertainCount int    `json:"uncertainCount"`
TotalCount     int    `json:"totalCount"`
}

### internal/cli/cli.go
type undoOutput struct {
TaskID  string `json:"taskId"`
Success bool   `json:"success"`
// Restored / Missing / Failed 来自 Executor.Undo 的报告。
Restored int `json:"restored"`
Missing  int `json:"missing"`
Failed   int `json:"failed"`
// UncertainCount 是「执行意图已登记但没有移动结果」的项数，需要用户自行核对回收站。
UncertainCount int    `json:"uncertainCount,omitempty"`
Note           string `json:"note,omitempty"`
}

### internal/cli/fileclean.go
type fileCleanDefaults struct {
LargeRoots []string
LargeMinMB int
DupRoots   []string
DupMinKB   int
}

### internal/cli/rules.go
type ruleListItem struct {
RuleID      string   `json:"ruleId"`
Name        string   `json:"name"`
Risk        string   `json:"risk"`
Kind        string   `json:"kind"`
Category    string   `json:"category"`
Regenerable bool     `json:"regenerable"`
Platforms   []string `json:"platforms,omitempty"`
Impact      string   `json:"impact,omitempty"`
}

### internal/cli/rules.go
type rulesListOutput struct {
Goos   string         `json:"goos"`
Total  int            `json:"total"`
Counts map[string]int `json:"countsByRisk"`
Rules  []ruleListItem `json:"rules"`
}

### internal/core/aiagent/aiagent.go
type Target struct {
// ID 稳定标识（agentKey/targetID），用于日志与候选 RuleID。
ID string
// Name 展示名（如「会话记录」）。
Name string
// Desc 一句话说明后果（如「本地 AI 会话，删后无法在 CLI 里回看」）。
Desc string
// Risk 风险级别，取值必须是 rule.Risk 的 7 级之一（字符串形式）。
Risk string
// Path 目标路径，支持 ~ 前缀；可以是目录或文件。
Path string
// Glob 非空时按 Path 目录下的 glob 模式匹配多个路径（合并为一个条目）。
Glob string
}

### internal/core/aiagent/aiagent.go
type Agent struct {
// Key 稳定标识。
Key string
// Name 展示名（如 Claude Code）。
Name string
// Desc 一句话定位。
Desc string
// Icon 品牌 logo 名（前端按它取真实品牌 SVG，而非通用图标）。
Icon string
// Logo 网站目录图标资产 key（对应 frontend/src/assets/agents/site/<key>.*）。
// 仅来自 aiidelist.com 的工具才有；手写条目没有对应网站条目时留空。
Logo string
// DetectEnv 环境变量名：其值指向 agent 的配置目录（如 CLAUDE_CONFIG_DIR）。
// 任一变量有值且指向存在的目录即视为已安装，优先于 DetectPaths。
DetectEnv []string
// DetectPaths 任一目录存在且非空壳即视为已安装（支持 ~ 前缀）。
DetectPaths []string
// DetectBins 任一可执行在 PATH 上即视为已安装。
DetectBins []string
// DetectApps 任一应用包存在于 /Applications 或 ~/Applications
// 即视为已安装（仅 darwin 生效，值为不含 .app 后缀的名字）。
DetectApps []string
// HomePath 主目录，详情页展示（展示用 ~ 缩写）。
HomePath string
// Targets 可清理目标；未知布局的 agent 可为空（只做发现不做清理）。
Targets []Target
// CatalogOnly 表示仅来自网站目录、无本地安装形态（纯 Web/Cloud 工具）。
// 这类条目无检测信号，installed 恒为 false，只用于清单展示与描述对齐。
CatalogOnly bool
}

### internal/core/aiagent/aiagent.go
type Item struct {
// AgentKey 所属 agent。
AgentKey string `json:"agentKey"`
// TargetID 目标 ID。
TargetID string `json:"targetID"`
// Name 展示名。
Name string `json:"name"`
// Desc 后果说明。
Desc string `json:"desc"`
// Risk 风险级别（rule.Risk 字符串）。
Risk string `json:"risk"`
// Path 主路径（展示用）。
Path string `json:"path"`
// Paths 实际命中的全部路径（glob 时可能多于一条）。
Paths []string `json:"paths"`
// SizeBytes 聚合大小（后端算好下发，前端不 stat）。
SizeBytes int64 `json:"sizeBytes"`
// FileCount 文件数。
FileCount int `json:"fileCount"`
}

### internal/core/aiagent/aiagent.go
type AgentScan struct {
// Key agent 标识。
Key string `json:"key"`
// Name 展示名。
Name string `json:"name"`
// Desc 一句话定位。
Desc string `json:"desc"`
// Icon 品牌 logo 名，前端渲染 agent 真实 logo。
Icon string `json:"icon"`
// Logo 网站目录图标资产 key，前端据此取本地镜像；无对应条目时省略。
Logo string `json:"logo,omitempty"`
// Installed 是否检测到（任一检测信号命中）。
Installed bool `json:"installed"`
// HomePath 主目录（~ 缩写展示）。
HomePath string `json:"homePath"`
// Items 可清理条目（已按大小降序）。未安装或无可清理项时为空。
Items []Item `json:"items"`
// TotalBytes 全部条目聚合大小。
TotalBytes int64 `json:"totalBytes"`
// ScannedAt 扫描时间。
ScannedAt time.Time `json:"scannedAt"`
}

### internal/core/aiagent/catalog.go
type catalogEntry struct {
Key, Slug, Name, Desc, Kind, HomePath string
Paths, Bins, Apps                     []string
CatalogOnly                           bool
}

### internal/core/aicost/aicost.go
type Price struct {
Input      float64
Output     float64
CacheRead  float64
CacheWrite float64
}

### internal/core/aicost/aicost.go
type Tokens struct {
Input      int64 `json:"input"`
Output     int64 `json:"output"`
CacheRead  int64 `json:"cacheRead"`
CacheWrite int64 `json:"cacheWrite"`
}

### internal/core/aimodels/aimodels.go
type Model struct {
Runtime   string `json:"runtime"`
Name      string `json:"name"`
Path      string `json:"path"`
SizeBytes int64  `json:"sizeBytes"`
FileCount int    `json:"fileCount"`
// Modified 是该模型目录/文件最近的修改时间（RFC3339），未知时为空。
Modified string `json:"modified,omitempty"`
}

### internal/core/appcatalog/catalog.go
type PackMeta struct {
// Source 为 builtin 或 remote。
Source string `json:"source"`
// Version 是目录格式版本。
Version int `json:"version"`
// BuiltAt 是生成时间（内置库取生成器写入的时间）。
BuiltAt string `json:"builtAt"`
// Casks / Winget 是记录数。
Casks  int `json:"casks"`
Winget int `json:"winget"`
// ZapPaths 是内置库里可用的残留路径总数。
ZapPaths int `json:"zapPaths"`
// SHA256 仅在 remote 时有值。
SHA256 string `json:"sha256,omitempty"`
// FetchedAt 是远程包的下载时间，仅 remote 时有值。
FetchedAt string `json:"fetchedAt,omitempty"`
}

### internal/core/appcatalog/catalog.go
type PackStatus struct {
Active PackMeta  `json:"active"`
Remote *PackMeta `json:"remote,omitempty"`
}

### internal/core/appcatalog/describe.go
type DescribeOptions struct {
// English 已废弃：数据在生成时即译成中文，此字段不再影响结果，
// 保留是为了不破坏既有调用点与配置兼容。
English bool
// Platform 决定用哪套匹配链路（darwin / windows）。
Platform string
// Fallback 是平台自带的描述（macOS 的 NSHumanReadableDescription），可为空。
Fallback string
// Publisher / RegistryKey 仅 Windows 使用，用于提高匹配准确率。
Publisher   string
RegistryKey string
}

### internal/core/appcatalog/match.go
type Match struct {
Kind       Kind            `json:"kind"`
ID         string          `json:"id"`   // cask token 或 winget PackageIdentifier
Name       string          `json:"name"` // 上游展示名
Desc       string          `json:"desc,omitempty"`
Homepage   string          `json:"homepage,omitempty"`
Confidence MatchConfidence `json:"confidence"`
// Zap 是该记录声明的残留路径（只有 cask 有）。
Zap []string `json:"zap,omitempty"`
}

### internal/core/appcatalog/match.go
type Query struct {
// BundleID 是 macOS 的 CFBundleIdentifier。
BundleID string
// AppName 是 .app 文件名（不含后缀）或 Windows 的 DisplayName。
AppName string
// Publisher 是 Windows 注册表 Publisher（可选）。
Publisher string
// RegistryKey 是 Windows 注册表 Uninstall 子键名（即 PSChildName）。
RegistryKey string
}

### internal/core/appcatalog/match.go
type index struct {
// wingetByID：PackageIdentifier 小写 -> winget 记录（与注册表子键名精确比对）。
wingetByID map[string]*Winget
// wingetByName：归一化 PackageName -> winget 记录（可能有多个，取第一个稳定顺序）。
wingetByName map[string]*Winget
// wingetByPubName：「发布商首段 + 名称」归一化 -> winget 记录，兜住
// 上游 PackageName 与注册表 DisplayName 不一致的情况。
wingetByPubName map[string]*Winget
// caskByApp：归一化后的 .app 名称 -> cask 记录。
caskByApp map[string]*Cask
// caskByToken：小写 token -> cask 记录（bundle ID 精确相等时使用）。
caskByToken map[string]*Cask
}

### internal/core/appcatalog/model.go
type Cask struct {
// Token 是 cask 的稳定标识（如 "aldente"）。它不是 bundle ID。
Token string `json:"t"`
// Name 是 cask 展示名（如 "AlDente"）。
Name string `json:"n"`
// Apps 是该 cask 安装的 .app 名称，不含 .app 后缀。
Apps []string `json:"a,omitempty"`
// Desc 是上游英文简介。
Desc string `json:"d,omitempty"`
// Zap 是上游声明的残留路径（含 ~ 前缀），已清洗，见 cleanZap。
Zap []string `json:"z,omitempty"`
}

### internal/core/appcatalog/model.go
type Winget struct {
// ID 是 PackageIdentifier（如 "Microsoft.VisualStudioCode"），
// 也是 Windows 注册表 Uninstall 子键名，可与 PSChildName 精确比对。
ID string `json:"i"`
// Name 是 PackageName，通常与注册表 DisplayName 一致。
Name string `json:"n"`
// Publisher 是上游发布商。
Publisher string `json:"p,omitempty"`
// ShortDesc 是上游英文简短描述。
ShortDesc string `json:"d,omitempty"`
// Homepage 是项目主页。
Homepage string `json:"h,omitempty"`
}

### internal/core/appcatalog/model.go
type Catalog struct {
Version int      `json:"version"`
BuiltAt string   `json:"builtAt"`
Casks   []Cask   `json:"casks,omitempty"`
Winget  []Winget `json:"winget,omitempty"`
}

### internal/core/appcatalog/model.go
type Source struct {
ID        Kind   `json:"id"`
Name      string `json:"name"`
URL       string `json:"url"`
License   string `json:"license"`
Copyright string `json:"copyright"`
}

### internal/core/archive/archive.go
type Retention struct {
MaxAgeDays          int `json:"maxAgeDays"`
MaxInactivityDays   int `json:"maxInactivityDays"`
MaxSessionsPerAgent int `json:"maxSessionsPerAgent"`
}

### internal/core/archive/archive.go
type Session struct {
Path      string
Agent     string
CreatedAt time.Time
ModTime   time.Time
Size      int64
}

### internal/core/archive/archive.go
type Decision struct {
Session Session
Archive bool
Reason  string
}

### internal/core/archive/generic.go
type GenericFile struct {
Path    string
Size    int64
ModTime time.Time
}

### internal/core/archive/generic.go
type GenericPolicy struct {
MinAgeDays int
MinMB      int64
MaxMB      int64
}

### internal/core/attribution/attribution.go
type Segment struct {
Key   string `json:"key"`
Label string `json:"label"`
Bytes int64  `json:"bytes"`
}

### internal/core/attribution/attribution.go
type Report struct {
Volume      space.Usage `json:"volume"`
VolumeKnown bool        `json:"volumeKnown"`
// Attributed 是所有被规则命中的字节（含不可清理项）。
Attributed int64 `json:"attributedBytes"`
// Reclaimable 是可勾选（selectable）的部分，即「现在就能清」的上限。
Reclaimable int64 `json:"reclaimableBytes"`
// Locked 是被风险模型锁住的部分（protected / unknown / measure_only）。
Locked int64 `json:"lockedBytes"`
// Unattributed = 已用 - 已归因。可能是负值（扫描期间文件变化），下限归零。
Unattributed int64            `json:"unattributedBytes"`
ByRisk       map[string]int64 `json:"byRisk"`
ByCategory   map[string]int64 `json:"byCategory"`
Segments     []Segment        `json:"segments"`
// Coverage 是已归因占已用的比例（0-1）；卷未知时为 0。
Coverage float64 `json:"coverage"`
Note     string  `json:"note,omitempty"`
}

### internal/core/clean/clean.go
type Result struct {
RuleID     string   `json:"ruleId"`
Action     Action   `json:"action"`
DryRun     bool     `json:"dryRun"`
Paths      []string `json:"paths"`
FreedBytes int64    `json:"freedBytes"`
// Moved records what the trash backend actually moved, for the undo ledger.
Moved []trash.Entry `json:"moved,omitempty"`
// Skipped lists paths the executor refused, with reasons (identity drift,
// trash unavailable, partial move failure).
Skipped []Skip `json:"skipped,omitempty"`
// Err is non-nil if the candidate could not be cleaned.
Err error `json:"-"`
}

### internal/core/clean/clean.go
type Skip struct {
Path   string `json:"path"`
Reason string `json:"reason"`
}

### internal/core/clean/clean.go
type Executor interface {
// Execute cleans the given candidates. When dry is true it only
// reports what would happen. method chooses the deletion strategy
// (MethodTrash keeps items recoverable; MethodPermanent removes them).
// ctx allows cancellation and is passed to any rule-level hooks.
Execute(ctx context.Context, candidates []scan.Candidate, dry bool, method Method) []Result
// Undo restores the items a previous Execute moved to trash.
Undo(results []Result) *UndoReport
}

### internal/core/clean/clean.go
type localExecutor struct {
policy *safety.Policy
bin    trash.Trash
vetoer Vetoer
runner CommandRunner
}

### internal/core/clean/clean.go
type Vetoer interface {
Veto(ctx context.Context, ruleID string) error
}

### internal/core/clean/clean.go
type UndoReport struct {
Restored []string
Failed   []Skip
Missing  []string
}

### internal/core/clean/command.go
type CommandRunner interface {
Run(ctx context.Context, argv []string) ([]byte, error)
}

### internal/core/clean/command.go
type execCommandRunner struct{}

### internal/core/clean/hook.go
type Hook struct {
// PreCheck runs before cleanup is attempted. Return an error to skip
// this candidate (e.g. "process is running", "not safe to clean now").
// The error will be recorded in the result and cleanup will not proceed.
PreCheck func(ctx context.Context, cand scan.Candidate, policy *safety.Policy) error
// PostRun runs after cleanup (if it succeeded). Useful for logging,
// metrics, or triggering follow-up actions. Errors here are recorded
// but do not fail the cleanup.
PostRun func(ctx context.Context, cand scan.Candidate, res *Result)
}

### internal/core/clean/journal.go
type JournalEntry struct {
RuleID string   `json:"ruleId"`
Name   string   `json:"name"`
Paths  []string `json:"paths"`
// Moved 是该项实际移入回收站的条目；为空表示尚未移动或移动失败。
Moved []trash.Entry `json:"moved,omitempty"`
// Done 表示该项已走完执行流程（含全部跳过/失败的分支）。
Done bool `json:"done"`
}

### internal/core/clean/journal.go
type Journal struct {
Version   int            `json:"version"`
TaskID    string         `json:"taskId"`
StartedAt string         `json:"startedAt"`
Status    JournalStatus  `json:"status"`
Method    string         `json:"method"`
Entries   []JournalEntry `json:"entries"`
}

### internal/core/clean/journal.go
type journalCheckpoint struct {
Index  int           `json:"index"`
RuleID string        `json:"ruleId"`
Name   string        `json:"name"`
Moved  []trash.Entry `json:"moved,omitempty"`
}

### internal/core/customcleanup/rules.go
type ModifiedTime struct {
Mode string `json:"mode"`
Days int    `json:"days,omitempty"`
}

### internal/core/customcleanup/rules.go
type Rule struct {
SchemaVersion          int          `json:"schemaVersion"`
ID                     string       `json:"id"`
Name                   string       `json:"name"`
Roots                  []string     `json:"roots"`
NamePatterns           []string     `json:"namePatterns"`
MinimumBytes           *int64       `json:"minimumBytes"`
MaximumBytes           *int64       `json:"maximumBytes"`
ModifiedTime           ModifiedTime `json:"modifiedTime"`
Recursive              bool         `json:"recursive"`
RemoveEmptyDirectories bool         `json:"removeEmptyDirectories"`
// SameFilesystem 让每个根只扫描同一挂载点；跨设备子目录整棵跳过。
SameFilesystem bool `json:"sameFilesystem"`
}

### internal/core/customcleanup/rules.go
type Preferences struct {
SchemaVersion        int    `json:"schemaVersion"`
IncludeStandardRules bool   `json:"includeStandardRules"`
Rules                []Rule `json:"rules"`
}

### internal/core/customcleanup/rules.go
type ScanResult struct {
Files            []Entry  `json:"files"`
EmptyDirectories []string `json:"emptyDirectories"`
MissingRoots     int      `json:"missingRoots"`
ScannedFiles     int64    `json:"scannedFiles"`
ScannedBytes     int64    `json:"scannedBytes"`
Truncated        bool     `json:"truncated"`
}

### internal/core/customcleanup/rules.go
type Entry struct {
Name       string `json:"name"`
Path       string `json:"path"`
ParentPath string `json:"parentPath"`
Size       int64  `json:"size"`
Modified   string `json:"modified"`
RuleID     string `json:"ruleId"`
RuleName   string `json:"ruleName"`
}

### internal/core/customcleanup/scan.go
type Progress struct {
ScannedFiles int64
ScannedBytes int64
CurrentPath  string
}

### internal/core/dirindex/index.go
type Record struct {
DirPath      string `json:"dir_path"`
LastScanTS   int64  `json:"last_scan_ts"`
LastChangeTS int64  `json:"last_change_ts"`
Dirty        bool   `json:"dirty_flag"`
CachedBytes  int64  `json:"cached_bytes"`
CachedCount  int    `json:"cached_count"`
RootMTime    int64  `json:"root_mtime"`
}

### internal/core/dirindex/index.go
type Store interface {
Load() (map[string]Record, error)
Save(map[string]Record) error
}

### internal/core/dirindex/index.go
type pathNode struct {
path     string
children map[string]*pathNode
}

### internal/core/dirindex/index.go
type Index struct {
mu      sync.Mutex
rows    map[string]Record
store   Store
now     func() time.Time
enabled bool
paths   *pathNode
}

### internal/core/dirindex/index.go
type FileStore struct{ Path string }

### internal/core/dirindex/index.go
type fileFormat struct {
Version int      `json:"version"`
Rows    []Record `json:"rows"`
}

### internal/core/dirindex/watcher.go
type Sink interface {
MarkChanged(path string)
// InvalidateAll 在事件丢失（队列溢出、监听中断）时调用。
InvalidateAll()
}

### internal/core/dirindex/watcher.go
type Watcher interface {
// Start 订阅 roots（递归），阻塞直到 ctx 取消或后端失败。
// 失败返回前必须调用 sink.InvalidateAll()：中断期间的变化无从得知。
Start(ctx context.Context, roots []string, sink Sink) error
// Name 用于诊断日志（"fsevents" / "inotify" / "readdirchanges" / "none"）。
Name() string
// ReplaysHistory 表示后端能回放进程未运行期间的变化（仅 FSEvents）。
// 为 false 时，进程启动后第一次扫描前必须 InvalidateAll。
ReplaysHistory() bool
}

### internal/core/dirindex/watcher.go
type noopWatcher struct{}

### internal/core/dirindex/watcher_darwin.go
type fseventsWatcher struct{}

### internal/core/dirindex/watcher_linux.go
type inotifyWatcher struct{}

### internal/core/dirindex/watcher_windows.go
type rdcWatcher struct{}

### internal/core/diskanalysis/incremental.go
type IncrementalState struct {
Version      int                     `json:"version"`      // 状态格式版本
Root         string                  `json:"root"`         // 扫描根目录
LastScanTime time.Time               `json:"lastScanTime"` // 上次完整扫描时间
DirStates    map[string]DirTimestamp `json:"dirStates"`    // 目录状态映射
}

### internal/core/diskanalysis/incremental.go
type DirTimestamp struct {
MTime      time.Time `json:"mtime"`      // 目录最后修改时间
FileCount  int64     `json:"fileCount"`  // 文件数
TotalBytes int64     `json:"totalBytes"` // 总大小
IsStale    bool      `json:"isStale"`    // 是否已过期（需要重新扫描）
}

### internal/core/diskanalysis/incremental.go
type IncrementalScanner struct {
StatePath string // 状态文件路径
State     *IncrementalState
mu        sync.RWMutex
// 配置选项
StaleThreshold time.Duration // 过期阈值
AutoSave       bool          // 是否自动保存状态
}

### internal/core/diskanalysis/incremental.go
type scannerWithIncremental struct {
*Scanner
Inc *IncrementalScanner
ctx context.Context
}

### internal/core/diskanalysis/optimized_scanner_simple.go
type SimpleOptimizedScanner struct {
Root     string
DirIndex DirIndex
Now      func() time.Time
// 配置
MaxWorkers int // 最大 worker 数
BatchSize  int // 批量处理大小
}

### internal/core/diskanalysis/optimized_scanner_simple.go
type PerformanceStats struct {
StartTime        time.Time
EndTime          time.Time
Directories      int64
Files            int64
Bytes            int64
CacheHits        int64
WorkerCount      int
BatchOperations  int64
}

### internal/core/diskanalysis/optimized_scanner_simple.go
type MemoryStats struct {
TotalMB     float64
AvailableMB float64
UsedPercent float64
}

### internal/core/diskanalysis/optimized_scanner_simple.go
type safeCounter struct {
value int64
mu    sync.RWMutex
}

### internal/core/diskanalysis/optimized_scanner_simple.go
type simpleScanRun struct {
root            string
ctx             context.Context
start           time.Time
filesScanned    safeCounter
bytesScanned    safeCounter
dirsScanned     safeCounter
results         map[string]int64
resultsMu       sync.RWMutex
}

### internal/core/diskanalysis/quick.go
type QuickChild struct {
Path  string
Name  string
IsDir bool
}

### internal/core/diskanalysis/quick.go
type QuickSizes struct {
Bytes   int64
Count   int64
Indexed bool
}

### internal/core/diskanalysis/quick.go
type QuickEntry struct {
Name      string
Path      string
Bytes     int64
IsDir     bool
FileCount int64
}

### internal/core/diskanalysis/quick.go
type QuickOptions struct {
// MaxChildren 是单次展开最多返回的直接子项数（按体积降序截断）。
MaxChildren int
}

### internal/core/diskanalysis/scan.go
type Progress struct {
CurrentPath  string `json:"currentPath"`
FilesChecked int64  `json:"filesChecked"`
BytesScanned int64  `json:"bytesScanned"`
ElapsedMs    int64  `json:"elapsedMs"`
Finished     bool   `json:"finished"`
}

### internal/core/diskanalysis/scan.go
type Coverage struct {
PermissionDenied int64 `json:"permissionDenied"`
ReadErrors       int64 `json:"readErrors"`
LinkOrMount      int64 `json:"linkOrMount"`
// QuickPath 为 true 表示结果来自系统索引的快速路径：只包含已索引文件，
// 未索引位置会被低估。UI 必须据此提示，不得把快速结果当成完整结果。
QuickPath bool `json:"quickPath"`
}

### internal/core/diskanalysis/scan.go
type EntryInfo struct {
Name       string                `json:"name"`
Path       string                `json:"path"`
Bytes      int64                 `json:"bytes"`
FileCount  int64                 `json:"fileCount"`
IsDir      bool                  `json:"isDir"`
Identity   identity.FileIdentity `json:"-"`
ModifiedAt int64                 `json:"modifiedAt"` // unix 毫秒
}

### internal/core/diskanalysis/scan.go
type DirNode struct {
Name      string     `json:"name"`
Path      string     `json:"path"`
Bytes     int64      `json:"bytes"`
FileCount int64      `json:"fileCount"`
Children  []*DirNode `json:"children"`
}

### internal/core/diskanalysis/scan.go
type DirRecord struct {
Identity  identity.FileIdentity `json:"-"`
Path      string                `json:"path"`
Bytes     int64                 `json:"bytes"`
FileCount int64                 `json:"fileCount"`
}

### internal/core/diskanalysis/scan.go
type Result struct {
SchemaVersion   int         `json:"schemaVersion"`
ScanID          string      `json:"scanId"`
Root            string      `json:"root"`
ScannedAt       time.Time   `json:"scannedAt"`
TotalBytes      int64       `json:"totalBytes"`
TotalEntryCount int64       `json:"totalEntryCount"`
SkippedCount    int64       `json:"skippedCount"`
Coverage        Coverage    `json:"coverage"`
Entries         []EntryInfo `json:"entries"`
Hierarchy       *DirNode    `json:"directoryHierarchy"`
Dirs            []DirRecord `json:"-"`
DirsTruncated   bool        `json:"-"`
}

### internal/core/diskanalysis/scan.go
type DirIndex interface {
Lookup(dir string) (bytes int64, count int, ok bool)
Put(dir string, bytes int64, count int, scanStarted time.Time)
}

### internal/core/diskanalysis/scan.go
type Scanner struct {
Root     string
DirIndex DirIndex
// Progress 在扫描期间被并发调用；本扫描器保证最多每 progressInterval
// 一次，结束状态必发。
Progress func(Progress)
// Now 用于测试注入；nil 时用 time.Now。
Now func() time.Time
}

### internal/core/diskanalysis/scan.go
type dirState struct {
identity  identity.FileIdentity
bytes     int64
files     int64
modTime   int64 // unix 毫秒
dirtyRead bool  // 子树内存在读取失败或被取消，聚合不完整，不回填缓存
cached    bool  // dirindex 命中，未实际遍历
}

### internal/core/diskanalysis/scan.go
type dirTask struct {
path      string
parent    *dirTask
isRoot    bool
st        dirState
processed bool       // 本目录条目循环已结束
pending   int        // 尚未折叠完成的子任务数
dirKids   []*dirTask // 直接子目录任务（折叠完成后释放，仅根目录保留引用）
}

### internal/core/diskanalysis/scan.go
type scanRun struct {
s       *Scanner
ctx     context.Context
root    string
rootDev uint64
start   time.Time
mu      sync.Mutex
cond    *sync.Cond
queue   []*dirTask
stopped bool
idle    int
workers sync.WaitGroup
done     chan struct{}
doneOnce sync.Once
fail     error
filesChecked atomic.Int64
bytesScanned atomic.Int64
coverage     Coverage // mu 内更新
skipped      atomic.Int64
visitedDirs  atomic.Int64
currentPath atomic.Value // string
lastEmitMs  atomic.Int64
dirstate map[string]*dirState
children map[string][]string // 仅目录子路径，供层级树构建
links    map[linkKey]struct{}
rootEnts []EntryInfo
dirstateTruncated bool // 目录数超出 SnapshotDirsLimit
}

### internal/core/diskanalysis/scan.go
type linkKey struct {
dev uint64
ino uint64
}

### internal/core/diskanalysis/scan_optimizer.go
type ScanOptimizer struct {
Root     string
Mode     ScanMode
StateDir string // 状态文件目录
// 各组件实例
incremental      *IncrementalScanner
systemTools      interface{} // 平台特定的系统工具
cacheScanner     *SmartCacheScanner
optimizedScanner *SimpleOptimizedScanner
// 配置
config *OptimizerConfig
// 统计
stats *OptimizerStats
mu    sync.RWMutex
}

### internal/core/diskanalysis/scan_optimizer.go
type OptimizerConfig struct {
// 通用配置
MaxScanTime    time.Duration // 最大扫描时间
MemoryLimitMB  int           // 内存限制（MB）
AutoChooseMode bool          // 自动选择最佳模式
// 增量扫描配置
IncrementalEnabled bool
StateTTL           time.Duration // 状态过期时间
// 系统工具配置
SystemToolsEnabled bool
DuTimeout          time.Duration
FindTimeout        time.Duration
// 缓存扫描配置
CacheOnlyEnabled bool
MaxDepth         int
RecentThreshold  time.Duration
// 并发配置
MaxWorkers int
BatchSize  int
}

### internal/core/diskanalysis/scan_optimizer.go
type OptimizerStats struct {
TotalScans        int64         `json:"totalScans"`
TotalBytesScanned int64         `json:"totalBytesScanned"`
TotalFilesScanned int64         `json:"totalFilesScanned"`
TotalTimeSaved    time.Duration `json:"totalTimeSaved"`
AvgScanTime       time.Duration `json:"avgScanTime"`
// 模式使用统计
ModeUsage map[ScanMode]int64 `json:"modeUsage"`
// 性能改进
CacheHits         int64 `json:"cacheHits"`
IncrementalHits   int64 `json:"incrementalHits"`
SystemToolSuccess int64 `json:"systemToolSuccess"`
NonCacheSkipped   int64 `json:"nonCacheSkipped"`
LastScanTime     time.Time     `json:"lastScanTime"`
LastScanMode     ScanMode      `json:"lastScanMode"`
LastScanDuration time.Duration `json:"lastScanDuration"`
}

### internal/core/diskanalysis/session.go
type Session struct {
mu    sync.Mutex
order []string // 最近使用在前
items map[string]*Result
}

### internal/core/diskanalysis/shallow.go
type ShallowResult struct {
Root       string      `json:"root"`
Mode       ShallowMode `json:"mode"`
ScannedAt  time.Time   `json:"scannedAt"`
Entries    []EntryInfo `json:"entries"`
TotalBytes int64       `json:"totalBytes"`
Coverage   Coverage    `json:"coverage"`
}

### internal/core/diskanalysis/smart_cache_scanner.go
type CachePattern struct {
// 缓存目录关键字
cacheKeywords []string
// 系统目录白名单（不扫描）
systemDirs map[string]bool
// 用户缓存目录
userCacheDirs []string
}

### internal/core/diskanalysis/smart_cache_scanner.go
type SmartCacheScanner struct {
Scanner *Scanner
Pattern *CachePattern
// 扫描配置
MaxDepth        int           // 最大扫描深度
MinCacheSize    int64         // 最小缓存大小阈值（字节）
RecentThreshold time.Duration // 最近修改时间阈值
// 统计信息
stats *CacheScanStats
}

### internal/core/diskanalysis/smart_cache_scanner.go
type CacheScanStats struct {
TotalDirsScanned    int64 // 扫描的总目录数
CacheDirsFound      int64 // 找到的缓存目录数
NonCacheDirsSkipped int64 // 跳过的非缓存目录数
SystemDirsSkipped   int64 // 跳过的系统目录数
FilesInCacheDirs    int64 // 缓存目录中的文件数
BytesInCacheDirs    int64 // 缓存目录中的字节数
StartTime           time.Time
EndTime             time.Time
}

### internal/core/diskanalysis/smart_cache_scanner.go
type smartCacheScanRun struct {
scanner *SmartCacheScanner
ctx     context.Context
root    string
start   time.Time
// 继承的字段
mu                sync.Mutex
cond              *sync.Cond
done              chan struct{}
doneOnce          sync.Once
fail              error
stopped           bool
currentPath       atomic.Value
bytesScanned      atomic.Int64
filesChecked      atomic.Int64
visitedDirs       atomic.Int64
skipped           atomic.Int64
coverage          Coverage
dirstate          map[string]*dirState
dirstateTruncated bool
children          map[string][]string
links             map[linkKey]struct{}
rootEnts          []EntryInfo
idle              int
workers           sync.WaitGroup
// 智能缓存特定字段
taskQueue       chan *dirTask
cacheDirs       map[string]bool // 标识为缓存目录
dirDepth        map[string]int  // 目录深度
nonCacheSkipped atomic.Int64    // 跳过的非缓存目录数
}

### internal/core/diskanalysis/snapshot.go
type Snapshot struct {
SchemaVersion   int         `json:"schemaVersion"`
ID              string      `json:"id"`
Root            string      `json:"root"`
ScannedAt       time.Time   `json:"scannedAt"`
TotalBytes      int64       `json:"totalBytes"`
TotalEntryCount int64       `json:"totalEntryCount"`
Truncated       bool        `json:"truncated"`
Dirs            []DirRecord `json:"dirs"`
}

### internal/core/diskanalysis/snapshot.go
type DirDelta struct {
Path       string `json:"path"`
BytesA     int64  `json:"bytesA"`
BytesB     int64  `json:"bytesB"`
DeltaBytes int64  `json:"deltaBytes"`
FilesA     int64  `json:"filesA"`
FilesB     int64  `json:"filesB"`
Added      bool   `json:"added"`
Removed    bool   `json:"removed"`
}

### internal/core/diskanalysis/snapshot.go
type DiffResult struct {
Root            string     `json:"root"`
ScannedAtA      time.Time  `json:"scannedAtA"`
ScannedAtB      time.Time  `json:"scannedAtB"`
TotalBytesA     int64      `json:"totalBytesA"`
TotalBytesB     int64      `json:"totalBytesB"`
TotalDeltaBytes int64      `json:"totalDeltaBytes"`
ChangedCount    int64      `json:"changedCount"`
AddedCount      int64      `json:"addedCount"`
RemovedCount    int64      `json:"removedCount"`
Truncated       bool       `json:"truncated"`
Dirs            []DirDelta `json:"dirs"`
}

### internal/core/diskanalysis/store.go
type SnapshotMeta struct {
ID              string    `json:"id"`
Root            string    `json:"root"`
ScannedAt       time.Time `json:"scannedAt"`
TotalBytes      int64     `json:"totalBytes"`
TotalEntryCount int64     `json:"totalEntryCount"`
Truncated       bool      `json:"truncated"`
}

### internal/core/diskanalysis/store.go
type SnapStore struct {
mu sync.Mutex
// Dir 是存储根目录（通常 ~/.cachepal/diskanalysis/snapshots）。
Dir string
// Now 用于测试注入；nil 时用 time.Now。
Now func() time.Time
}

### internal/core/diskanalysis/systools_darwin.go
type SystemTools struct {
// 配置选项
DuTimeout   time.Duration // du 命令超时时间
FindTimeout time.Duration // find 命令超时时间
}

### internal/core/diskanalysis/systools_darwin.go
type LargeFileInfo struct {
Path    string    `json:"path"`
Size    int64     `json:"size"`
ModTime time.Time `json:"modTime"`
}

### internal/core/diskanalysis/systools_darwin.go
type HybridScanner struct {
SystemTools    *SystemTools
Scanner        *Scanner
UseSystemTools bool // 是否使用系统工具
}

### internal/core/diskanalysis/systools_windows.go
type SystemToolsWindows struct {
PowerShellTimeout time.Duration // PowerShell 命令超时时间
}

### internal/core/diskanalysis/volumes.go
type Volume struct {
Name           string `json:"name"`
MountPoint     string `json:"mountPoint"`
TotalBytes     uint64 `json:"totalBytes"`
AvailableBytes uint64 `json:"availableBytes"`
UsedBytes      uint64 `json:"usedBytes"`
}

### internal/core/diskusage/diskusage.go
type FileUsage struct {
Path string `json:"path"`
// LogicalBytes 是 st_size。
LogicalBytes int64 `json:"logicalBytes"`
// AllocatedBytes 是 st_blocks*512（Windows 为簇对齐后的分配大小）。
AllocatedBytes int64 `json:"allocatedBytes"`
// SparseRatio = 1 - Allocated/Logical，下限 0。0.9 表示 90% 是空洞。
SparseRatio float64 `json:"sparseRatio"`
Sparse      bool    `json:"sparse"`
// 以下字段仅在 CloneKnown=true 时有意义（macOS APFS）。
CloneKnown bool   `json:"cloneKnown"`
CloneID    uint64 `json:"cloneId,omitempty"`
CloneRefs  uint32 `json:"cloneRefs,omitempty"`
// PrivateBytes 是该文件不与任何克隆共享的块（ATTR_CMNEXT_PRIVATESIZE），
// 即单独删除它时内核报告的可释放上限。
PrivateBytes int64 `json:"privateBytes,omitempty"`
MayShare     bool  `json:"mayShareBlocks,omitempty"`
SharesAll    bool  `json:"sharesAllBlocks,omitempty"`
// HardLinks 是 st_nlink；>1 时删除一条路径不释放任何块。
HardLinks uint64 `json:"hardLinks"`
Dev       uint64 `json:"dev"`
Inode     uint64 `json:"inode"`
}

### internal/core/diskusage/diskusage.go
type VolumeInfo struct {
FSType string `json:"fsType"`
APFS   bool   `json:"apfs"`
// CloneAware 为 true 表示 Probe 能给出克隆信息。
CloneAware bool `json:"cloneAware"`
}

### internal/core/diskusage/dupes.go
type Member struct {
FileUsage
// ReclaimIfDeletedAlone 是只删除这一个文件（其余保留）时预计释放的字节数。
ReclaimIfDeletedAlone int64 `json:"reclaimIfDeletedAlone"`
// ReclaimExact 为 true 表示来自内核报告（APFS privatesize 或硬链接判定），
// false 表示按已分配大小估算的上限。
ReclaimExact bool `json:"reclaimExact"`
}

### internal/core/diskusage/dupes.go
type Group struct {
SHA256       string     `json:"sha256"`
LogicalBytes int64      `json:"logicalBytes"`
Members      []Member   `json:"members"`
SharedHint   SharedHint `json:"sharedBlocksHint"`
// ReclaimKeepOne 是保留第一个成员、删除其余成员的预计释放量。
ReclaimKeepOne int64  `json:"reclaimKeepOne"`
Note           string `json:"note,omitempty"`
}

### internal/core/diskusage/dupes.go
type Report struct {
SchemaVersion int        `json:"schemaVersion"`
Volume        VolumeInfo `json:"volume"`
Degraded      bool       `json:"degraded"`
Groups        []Group    `json:"groups"`
}

### internal/core/diskusage/probe_darwin.go
type attrList struct {
bitmapCount, reserved                   uint16
common, volume, directory, file, cmnExt uint32
}

### internal/core/diskusage/probe_windows.go
type byHandleFileInfo struct {
FileAttributes     uint32
CreationTime       windows.Filetime
LastAccessTime     windows.Filetime
LastWriteTime      windows.Filetime
VolumeSerialNumber uint32
FileIndexHigh      uint32
FileIndexLow       uint32
NumberOfLinks      uint32
// 其余字段本包不使用，按对齐补齐到 Windows 头文件的完整布局。
_ uint32
_ uint16
_ [2]uint16
}

### internal/core/duplicates/duplicates.go
type Member struct {
Path       string `json:"path"`
Name       string `json:"name"`
ParentPath string `json:"parentPath"`
Size       int64  `json:"size"`
Modified   string `json:"modified"`
Policy     string `json:"policy"` // cleanable | protected
// Identity 是扫描时捕获的文件身份，服务层删除时复检；不下发前端。
Identity identity.FileIdentity `json:"-"`
}

### internal/core/duplicates/duplicates.go
type Group struct {
// ID 是组标识（sha256 前 16 hex），用于前端选择联动。
ID           string `json:"id"`
SHA256       string `json:"sha256"`
BytesPerFile int64  `json:"bytesPerFile"`
// ReclaimBytes 是保留一份、删除其余成员的预计释放量（diskusage 口径）。
ReclaimBytes int64    `json:"reclaimBytes"`
SharedHint   string   `json:"sharedHint"`
Note         string   `json:"note,omitempty"`
Members      []Member `json:"members"`
}

### internal/core/duplicates/duplicates.go
type Report struct {
Locations    []string `json:"locations"`
MinBytes     int64    `json:"minBytes"`
ScannedAt    string   `json:"scannedAt"`
FilesScanned int64    `json:"filesScanned"`
SkippedCount int      `json:"skippedCount"`
// Degraded 表示当前平台/卷不支持克隆探测，释放量为估算上限。
Degraded     bool    `json:"degraded"`
TotalReclaim int64   `json:"totalReclaim"`
Groups       []Group `json:"groups"`
}

### internal/core/duplicates/duplicates.go
type Exclusions struct {
Paths []string `json:"paths"`
Names []string `json:"names"`
// SameFilesystem 让每个根只扫描同一挂载点；遍历到跨设备子目录时整棵跳过。
SameFilesystem bool `json:"sameFilesystem"`
}

### internal/core/duplicates/duplicates.go
type Progress struct {
Stage        string `json:"stage"`
CurrentPath  string `json:"currentPath"`
FilesScanned int64  `json:"filesScanned"`
BytesScanned int64  `json:"bytesScanned"`
HashedFiles  int64  `json:"hashedFiles"`
ElapsedMs    int64  `json:"elapsedMs"`
}

### internal/core/duplicates/duplicates.go
type candidate struct {
path      string
size      int64
modTime   time.Time
protected bool
}

### internal/core/duplicates/duplicates.go
type DuplicateConfig struct {
MinBytes        int64 // 最小文件大小阈值
MaxHashWorkers  int   // 最大哈希并发数
UseSamplingOnly bool  // 仅使用采样哈希（快速模式）
SkipFullHash    bool  // 跳过全量哈希（大文件）
CacheHashes     bool  // 是否缓存哈希结果
}

### internal/core/duplicates/duplicates.go
type Scanner struct {
canceled atomic.Bool
cache    *fileHashCache
}

### internal/core/duplicates/hashcache.go
type hashEntry struct {
Size    int64     `json:"size"`
ModTime time.Time `json:"mtime"`
Hash    string    `json:"hash"`
}

### internal/core/duplicates/hashcache.go
type cacheFormat struct {
Version int                  `json:"version"`
Rows    map[string]hashEntry `json:"rows"`
}

### internal/core/duplicates/hashcache.go
type fileHashCache struct {
mu    sync.Mutex
path  string
rows  map[string]hashEntry
dirty bool
}

### internal/core/elevate/elevate.go
type Result struct {
OK     bool
Output string
Error  string
}

### internal/core/engine/engine.go
type Engine struct {
Reg      *rule.Registry
Policy   *safety.Policy
Executor clean.Executor
Guard    *guard.Guard
// Home 是本次装配认定的用户主目录（策略以此为边界）。
Home string
}

### internal/core/explain/explain.go
type Explanation struct {
What       string `json:"what"`
Purpose    string `json:"purpose"`
Risk       string `json:"risk"`
KeepImpact string `json:"keepImpact"`
Source     string `json:"source"` // "rule" | "ai"
}

### internal/core/explain/explain.go
type Result struct {
Explanation Explanation
Status      Status
Err         string // short, non-sensitive; safe for display
}

### internal/core/explain/explain.go
type AiExplainContext struct {
Name      string `json:"name"`
Kind      string `json:"kind"`
Risk      string `json:"risk"`
Category  string `json:"category"`
SizeMB    int64  `json:"sizeMB"`
ItemCount int    `json:"itemCount"`
Impact    string `json:"impact"`
AgeDays   int64  `json:"ageDays"`
// Structured impact metadata (design-baseline §2.2). All are metadata —
// never file contents — so they are safe to include in AI prompts.
RebuildCost       string `json:"rebuildCost,omitempty"`
RebuildCostNote   string `json:"rebuildCostNote,omitempty"`
RequiresNetwork   bool   `json:"requiresNetwork,omitempty"`
Shared            bool   `json:"shared,omitempty"`
AffectsLoginState bool   `json:"affectsLoginState,omitempty"`
PostCleanHint     string `json:"postCleanHint,omitempty"`
}

### internal/core/explain/explain.go
type Header struct {
Name  string `json:"name"`
Value string `json:"value"`
}

### internal/core/explain/explain.go
type Client struct {
Provider    string // ollama | openai-compatible
Endpoint    string
Model       string
APIKey      string // 可选；仅发送到用户配置的 endpoint
Reasoning   string // default | disabled（空 = default）
Temperature *float64
MaxTokens   *int
Timeout     time.Duration
Headers     []Header
}

### internal/core/explain/startup.go
type StartupItemMeta struct {
Name      string `json:"name"`
Kind      string `json:"kind"`
Source    string `json:"source"` // user | system
AppSystem bool   `json:"appSystem"`
CanToggle bool   `json:"canToggle"`
RunAtLoad bool   `json:"runAtLoad"`
Loaded    bool   `json:"loaded"`
Disabled  bool   `json:"disabled"`
Heavy     bool   `json:"heavy"` // heuristic: known resource-heavy daemon
}

### internal/core/explain/startup.go
type StartupExplanation struct {
Function      string `json:"function"`
EnableEffect  string `json:"enableEffect"`
DisableEffect string `json:"disableEffect"`
BootImpact    string `json:"bootImpact"`
Advice        string `json:"advice"`
Source        string `json:"source"` // rule | ai
}

### internal/core/explain/startup.go
type StartupOverviewContext struct {
Total       int    `json:"total"`
Enabled     int    `json:"enabled"`
UserLevel   int    `json:"userLevel"`
SystemLevel int    `json:"systemLevel"`
Toggleable  int    `json:"toggleable"`
HeavyCount  int    `json:"heavyCount"`
HeavyNames  string `json:"heavyNames,omitempty"`
}

### internal/core/explain/stream.go
type Delta struct {
Kind string `json:"kind"` // "text" | "reasoning"
Text string `json:"text"`
}

### internal/core/explain/stream.go
type Usage struct {
PromptTokens     *int64 `json:"promptTokens"`
CompletionTokens *int64 `json:"completionTokens"`
}

### internal/core/explain/stream.go
type streamState struct {
text      strings.Builder
reasoning strings.Builder
usage     Usage
done      bool
finish    string
}

### internal/core/explain/summary.go
type SummaryContext struct {
DiskTotalMB int64           `json:"diskTotalMB"`
DiskFreeMB  int64           `json:"diskFreeMB"`
ReclaimMB   int64           `json:"reclaimMB"`
SourceCount int             `json:"sourceCount"`
Coverage    string          `json:"coverage,omitempty"`
TopSources  []SummarySource `json:"topSources"`
GrowthTop   string          `json:"growthTop,omitempty"`
GrowthMB    int64           `json:"growthMB,omitempty"`
}

### internal/core/explain/summary.go
type SummarySource struct {
Name     string `json:"name"`
Category string `json:"category"`
SizeMB   int64  `json:"sizeMB"`
Risk     string `json:"risk"`
}

### internal/core/explain/system_analysis.go
type SystemAnalysisContext struct {
AnalysisType SystemAnalysisType `json:"analysisType"`
UserContext  string             `json:"userContext"`
}

### internal/core/explain/system_analysis.go
type SystemAnalysisResult struct {
Analysis   string          `json:"analysis"`
Suggestions []Suggestion   `json:"suggestions"`
Metrics    map[string]any  `json:"metrics"`
}

### internal/core/explain/system_analysis.go
type Suggestion struct {
Title       string `json:"title"`
Description string `json:"description"`
Action      string `json:"action"`      // navigate_to/run_scan/show_details/apply_optimization
Target      string `json:"target"`      // 目标页面/功能
Confidence  int    `json:"confidence"`  // 置信度 0-100
}

### internal/core/explain/system_analysis.go
type SystemAnalyzer interface {
AnalyzeSystem(ctx context.Context, req SystemAnalysisContext) (SystemAnalysisResult, error)
}

### internal/core/explain/system_analysis.go
type MockSystemAnalyzer struct{}

### internal/core/explain/system_analysis_service.go
type RealSystemAnalyzer struct {
client *Client
}

### internal/core/explain/template.go
type Field struct {
Key   string
Label string
}

### internal/core/explain/template.go
type Template struct{}

### internal/core/extras/extras.go
type LargeFile struct {
Path     string `json:"path"`
Size     int64  `json:"size"`
Modified string `json:"modified,omitempty"`
}

### internal/core/extras/extras.go
type PhotoGroup struct {
Hash  string   `json:"hash"`
Files []string `json:"files"`
}

### internal/core/extras/residue.go
type Residue struct {
Path       string      `json:"path"`
Bundle     string      `json:"bundle,omitempty"`
BundleID   string      `json:"bundleId,omitempty"` // Info.plist CFBundleIdentifier / helper IDs
Risk       ResidueRisk `json:"risk"`
Selectable bool        `json:"selectable"` // always false at list time; user opts in explicitly
}

### internal/core/extras/residue.go
type residueRoot struct {
rel  string
risk ResidueRisk
}

### internal/core/fda/fda.go
type Detection struct {
Status  Status `json:"status"`
Granted bool   `json:"granted"`
Detail  string `json:"detail"`
}

### internal/core/fda/fda.go
type Category struct {
ID        string `json:"id"`
NeedsFDA  bool   `json:"needsFDA"`
Available bool   `json:"available"`
Reason    string `json:"reason"`
}

### internal/core/gate/gate.go
type Config struct {
Enabled        bool
MinFreeGBScan  int
MinFreeGBClean int
MaxLoad        float64
MinMemGB       float64
}

### internal/core/gate/gate.go
type Result struct {
Decision Decision `json:"decision"`
Reasons  []string `json:"reasons,omitempty"`
FreeGB   float64  `json:"freeGB,omitempty"`
Load     float64  `json:"load,omitempty"`
}

### internal/core/gate/gate.go
type Snapshot struct {
// Load 是 1 分钟系统负载平均值（原始值，不是百分比）。
Load   float64
LoadOK bool
// FreeBytes 是 home 所在卷的可用字节数。
FreeBytes int64
FreeOK    bool
// NumCPU 是本机逻辑核心数，用于把 Load 归一化成 0..1 的占用率。
NumCPU int
}

### internal/core/gitstate/gitstate.go
type State struct {
// IsRepo 表示该目录位于一个 git 工作树内。
IsRepo bool `json:"isRepo"`
// Branch 是当前分支名（detached 时为 HEAD）。
Branch string `json:"branch,omitempty"`
// Dirty 表示有已跟踪文件被修改但未提交。
Dirty bool `json:"dirty"`
// DirtyFiles 是未提交的已跟踪文件数。
DirtyFiles int `json:"dirtyFiles"`
// Ahead 是领先上游的提交数；没有上游时为 0。
Ahead int `json:"ahead"`
// LastCommit 是最后一次提交时间（RFC3339），空表示未知。
LastCommit string `json:"lastCommit,omitempty"`
// IdleDays 是距最后一次提交的天数；-1 表示未知。
IdleDays int `json:"idleDays"`
// Err 非空表示无法判定（git 缺失、目录不可读、命令超时）。
Err string `json:"error,omitempty"`
}

### internal/core/gitstate/gitstate.go
type Inspector struct {
mu    sync.Mutex
cache map[string]State
}

### internal/core/guard/agent.go
type Agent struct {
ID   string
Name string
// Processes 是 agent 自身的进程名（大小写不敏感精确匹配）。
Processes []string
// Homes 是 agent 的用户目录（支持 ~ 前缀），存在即视为有安装痕迹。
Homes []string
// Binaries 是 PATH 中的可执行文件名。
Binaries []string
// DesktopApps 是桌面应用路径（macOS .app 或 Windows 安装目录，支持 $ENV 展开）。
DesktopApps []string
// RuleIDs 是归属于该 agent 的清理规则 ID；agent 运行时这些规则被否决。
RuleIDs []string
}

### internal/core/guard/agent.go
type Env struct {
Home     string
Exists   func(path string) bool
LookPath func(file string) (string, error)
}

### internal/core/guard/guard.go
type AgentState struct {
ID        string
Name      string
RuleIDs   []string
Installed bool
Running   bool
// MatchedProcesses 记录命中的进程名，供 UI 展示「请先退出 X」。
MatchedProcesses []string
}

### internal/core/guard/guard.go
type Status struct {
CheckedAt time.Time
Agents    []AgentState
}

### internal/core/guard/guard.go
type Config struct {
Agents   []Agent       // 要守护的 agent，默认 Builtins()
Lister   Lister        // 进程枚举，默认 SystemLister{}
Env      Env           // 安装检测环境，默认 DefaultEnv()
Interval time.Duration // 后台检测间隔，默认 60s；删除否决仍使用独立的 2s 新鲜度上限
}

### internal/core/guard/guard.go
type Guard struct {
cfg Config
mu     sync.RWMutex
last   Status
cancel context.CancelFunc
done   chan struct{}
}

### internal/core/guard/process.go
type Lister interface {
Running(ctx context.Context) ([]string, error)
}

### internal/core/guard/process.go
type CommandLineLister interface {
RunningCommandLines(ctx context.Context) (map[string]string, error)
}

### internal/core/guard/process.go
type SystemLister struct{}

### internal/core/identity/identity.go
type FileIdentity struct {
Dev      uint64
Inode    uint64
Size     int64
ModTime  time.Time
CTime    time.Time
HasInode bool
}

### internal/core/installer/installer.go
type Item struct {
Name     string `json:"name"`
Path     string `json:"path"`
Size     int64  `json:"size"`
Modified string `json:"modified"`
Source   string `json:"source"` // 所在位置标签
Kind     string `json:"kind"`   // 扩展名（不含点）
}

### internal/core/installer/installer.go
type Result struct {
Roots      []string `json:"roots"`
Items      []Item   `json:"items"`
TotalBytes int64    `json:"totalBytes"`
ScannedAt  string   `json:"scannedAt"`
Errors     []string `json:"errors,omitempty"`
}

### internal/core/largefiles/largefiles.go
type Entry struct {
Name       string `json:"name"`
Path       string `json:"path"`
ParentPath string `json:"parentPath"`
Size       int64  `json:"size"`
// Modified 为 RFC3339 UTC 时间字符串。
Modified string `json:"modified"`
// Identity 是扫描时捕获的文件身份，服务层删除时复检；不下发前端。
Identity identity.FileIdentity `json:"-"`
}

### internal/core/largefiles/largefiles.go
type Result struct {
Roots         []string `json:"roots"`
ScannedAt     string   `json:"scannedAt"`
MinBytes      int64    `json:"minBytes"`
TotalBytes    int64    `json:"totalBytes"`
TotalCount    int      `json:"totalCount"`
ReturnedCount int      `json:"returnedCount"`
Truncated     bool     `json:"truncated"`
SkippedCount  int      `json:"skippedCount"`
Entries       []Entry  `json:"entries"`
}

### internal/core/largefiles/largefiles.go
type Exclusions struct {
Paths []string `json:"paths"`
Names []string `json:"names"`
// SameFilesystem 让每个根只扫描同一挂载点；遍历到跨设备子目录时整棵跳过。
// 默认 false 保持既有行为。
SameFilesystem bool `json:"sameFilesystem"`
}

### internal/core/largefiles/largefiles.go
type Progress struct {
Stage        string `json:"stage"` // analyzing
CurrentPath  string `json:"currentPath"`
ItemsScanned int64  `json:"itemsScanned"`
BytesScanned int64  `json:"bytesScanned"`
FoundItems   int64  `json:"foundItems"`
FoundBytes   int64  `json:"foundBytes"`
ElapsedMs    int64  `json:"elapsedMs"`
}

### internal/core/largefiles/largefiles.go
type Scanner struct {
mu       sync.Mutex
retained []Entry
skipped  int
roots    []string
scanned  time.Time
canceled atomic.Bool
// initialMinBytes 扫描时使用的初始阈值，用于优化候选集大小。
initialMinBytes int64
// candidateFloor 是本次扫描的收入下限（max(硬下限, initialMinBytes)），
// 在 Scan 入口算好，热循环里只做一次整数比较。
candidateFloor int64
// spotlightCancel 让 Cancel() 能中断正在运行的 mdfind 子进程。
spotlightCancel context.CancelFunc
// seenFiles 按文件身份（dev+inode）去重：嵌套根被剔除后仍可能经
// 硬链接/重复路径命中同一文件，只保留第一次出现。
seenFiles map[identity.FileIdentity]bool
}

### internal/core/procmon/procmon.go
type Process struct {
PID     int
PPID    int
State   string
Name    string
Command string
}

### internal/core/procmon/procmon.go
type Zombie struct {
PID        int    `json:"pid"`
PPID       int    `json:"ppid"`
Name       string `json:"name"`
ParentName string `json:"parentName"`
Note       string `json:"note"`
}

### internal/core/procmon/procmon.go
type PortOwner struct {
Port    int    `json:"port"`
PID     int    `json:"pid"`
Name    string `json:"name"`
Address string `json:"address"`
}

### internal/core/procmon/procmon.go
type Snapshot struct {
Zombies   []Zombie    `json:"zombies"`
Ports     []PortOwner `json:"ports"`
Errors    []string    `json:"errors"`
CheckedAt time.Time   `json:"checkedAt"`
}

### internal/core/procmon/procmon.go
type Collector struct {
Run   Runner
Ports []int
}

### internal/core/projects/projects.go
type Cache struct {
RuleID    string `json:"ruleId"`
RuleName  string `json:"ruleName"`
Path      string `json:"path"`
SizeBytes int64  `json:"sizeBytes"`
ItemCount int    `json:"itemCount"`
}

### internal/core/projects/projects.go
type Project struct {
Root       string         `json:"root"`
Name       string         `json:"name"`
TotalBytes int64          `json:"totalBytes"`
Caches     []Cache        `json:"caches"`
Git        gitstate.State `json:"git"`
// Verdict: clean | review | blocked
Verdict string `json:"verdict"`
Reason  string `json:"reason"`
}

### internal/core/projects/projects.go
type Report struct {
ScannedAt  string    `json:"scannedAt"`
Roots      []string  `json:"roots"`
Projects   []Project `json:"projects"`
TotalBytes int64     `json:"totalBytes"`
// SafeBytes 是 verdict=clean 的项目缓存总量，即「无需确认就能清」的部分。
SafeBytes int64          `json:"safeBytes"`
Counts    map[string]int `json:"countsByVerdict"`
Note      string         `json:"note,omitempty"`
}

### internal/core/projects/purge.go
type PurgeItem struct {
RuleID     string       `json:"ruleId"`
Project    string       `json:"project"`
Path       string       `json:"path"`
Action     string       `json:"action"`
FreedBytes int64        `json:"freedBytes"`
Skipped    []clean.Skip `json:"skipped,omitempty"`
Error      string       `json:"error,omitempty"`
}

### internal/core/projects/purge.go
type ProjectSkip struct {
Root    string `json:"root"`
Verdict string `json:"verdict"`
Reason  string `json:"reason"`
}

### internal/core/projects/purge.go
type PurgeOutcome struct {
DryRun    bool          `json:"dryRun"`
Projects  []string      `json:"projects"`
Skipped   []ProjectSkip `json:"skipped"`
Items     []PurgeItem   `json:"items"`
Reclaimed int64         `json:"reclaimed"`
Note      string        `json:"note,omitempty"`
}

### internal/core/quarantine/manifest.go
type FileRecord struct {
// RelPath 相对于所属 ArtifactRecord 的根；根本身是文件时为 "."。
RelPath string `json:"rel"`
Size    int64  `json:"size"`
Mode    uint32 `json:"mode"`
// SHA256 为空表示符号链接（只记录 LinkTarget，不跟随）。
SHA256     string `json:"sha256,omitempty"`
LinkTarget string `json:"link,omitempty"`
}

### internal/core/quarantine/manifest.go
type ArtifactRecord struct {
OriginalPath string `json:"original"`
// StoredPath 相对于条目目录（entry dir），不含绝对路径，便于整体迁移隔离区。
StoredPath string       `json:"stored"`
Role       string       `json:"role"`
IsDir      bool         `json:"isDir"`
Files      []FileRecord `json:"files"`
}

### internal/core/quarantine/manifest.go
type Manifest struct {
Version   int       `json:"version"`
EntryID   string    `json:"entryId"`
PlanID    string    `json:"planId"`
SessionID string    `json:"sessionId"`
Agent     string    `json:"agent"`
Project   string    `json:"project"`
MovedAt   time.Time `json:"movedAt"`
ExpiresAt time.Time `json:"expiresAt"`
State     State     `json:"state"`
MessageCount   int   `json:"messageCount"`
AttachmentRefs int   `json:"attachmentRefs"`
TotalBytes     int64 `json:"totalBytes"`
FileCount      int   `json:"fileCount"`
Artifacts []ArtifactRecord `json:"artifacts"`
// IndexRefs 是引用该会话但不被移动的外部索引（如 Codex session_index.jsonl）。
// 隔离后这些索引可能指向缺失文件，Restore 后恢复一致。
IndexRefs []string `json:"indexRefs,omitempty"`
// Note 记录失败或回滚原因。
Note string `json:"note,omitempty"`
}

### internal/core/quarantine/plan.go
type Artifact struct {
Path string `json:"path"`
Role string `json:"role"`
}

### internal/core/quarantine/plan.go
type Session struct {
ID             string     `json:"id"`
Agent          string     `json:"agent"`
Project        string     `json:"project"`
Title          string     `json:"title,omitempty"`
Artifacts      []Artifact `json:"artifacts"`
MessageCount   int        `json:"messageCount"`
AttachmentRefs int        `json:"attachmentRefs"`
IndexRefs      []string   `json:"indexRefs,omitempty"`
LastActive     time.Time  `json:"lastActive"`
}

### internal/core/quarantine/plan.go
type PlanItem struct {
Session    Session `json:"session"`
TotalBytes int64   `json:"totalBytes"`
FileCount  int     `json:"fileCount"`
// Identity 是顶层路径在出清单时的身份快照，Execute 前复检（TOCTOU）。
Identity []identity.FileIdentity `json:"-"`
// Blocked 非空表示该会话不可隔离（被 safety 拒绝、路径缺失等），原因供展示。
Blocked string `json:"blocked,omitempty"`
}

### internal/core/quarantine/plan.go
type Plan struct {
ID        string     `json:"id"`
CreatedAt time.Time  `json:"createdAt"`
Items     []PlanItem `json:"items"`
// RetentionDays 是本次隔离的保留期，随清单一起确认。
RetentionDays int    `json:"retentionDays"`
Boundary      string `json:"boundary"`
Digest        string `json:"digest"`
}

### internal/core/quarantine/plan.go
type Confirmation struct {
PlanID      string    `json:"planId"`
Digest      string    `json:"digest"`
SessionIDs  []string  `json:"sessionIds"`
ConfirmedAt time.Time `json:"confirmedAt"`
}

### internal/core/quarantine/plan.go
type Checker interface {
CheckAll(paths []string) error
}

### internal/core/quarantine/store.go
type Store struct {
root string
now  func() time.Time
mu   sync.Mutex
}

### internal/core/quarantine/store.go
type Result struct {
SessionID string `json:"sessionId"`
EntryID   string `json:"entryId,omitempty"`
Err       string `json:"err,omitempty"`
}

### internal/core/quarantine/store.go
type journalLine struct {
At        time.Time `json:"at"`
Op        string    `json:"op"`
EntryID   string    `json:"entryId"`
PlanID    string    `json:"planId"`
SessionID string    `json:"sessionId"`
Agent     string    `json:"agent"`
Bytes     int64     `json:"bytes"`
Files     int       `json:"files"`
Paths     []string  `json:"paths"`
Note      string    `json:"note,omitempty"`
}

### internal/core/refcheck/refcheck.go
type Evidence struct {
File string `json:"file"`
Line int    `json:"line"`
Kind string `json:"kind"` // "consumer" | "historical"
}

### internal/core/refcheck/refcheck.go
type Result struct {
Verdict   Verdict    `json:"verdict"`
Evidence  []Evidence `json:"evidence,omitempty"`
Truncated bool       `json:"truncated,omitempty"`
}

### internal/core/refcheck/refcheck.go
type Checker struct {
roots      []string
perItem    time.Duration
global     time.Duration
mu         sync.Mutex
deadline   time.Time
started    bool
historical *regexp.Regexp
}

### internal/core/rule/loader.go
type ValidationError struct {
RuleID string // empty for registry-level problems
Field  string
Msg    string
}

### internal/core/rule/loader.go
type registryFileCacheEntry struct {
identity identity.FileIdentity
reg      *Registry
}

### internal/core/rule/merge.go
type MergeWarning struct {
RuleID string
Msg    string
}

### internal/core/rule/merge.go
type MergeOptions struct {
// AllowOverride 允许同 ID 的自定义规则或规则包替换内置规则。
// 即使为 true，风险等级也只能「更保守」，不能降级（见 MergeInto）。
AllowOverride bool
}

### internal/core/rule/registry.go
type Registry struct {
Version        int                `toml:"version"`
Rules          []Rule             `toml:"rules"`
Protected      []string           `toml:"protected"`       // paths never to delete (exact path match)
ProtectedPaths []string           `toml:"protected_paths"` // paths never to delete (prefix/subdir match)
Generic        []GenericCacheRoot `toml:"generic"`         // generic cache roots + size thresholds
LargeScan      LargeScan          `toml:"large_scan"`
}

### internal/core/rule/registry.go
type GenericCacheRoot struct {
Root   string `toml:"root"`
MinMB  int    `toml:"min_mb"`
Risk   Risk   `toml:"risk"`
Impact string `toml:"impact"`
// Category 是该通用缓存根的归属大类（通常为 system）。
Category string `toml:"category"`
}

### internal/core/rule/registry.go
type LargeScan struct {
FileMinMB    int      `toml:"file_min_mb"`
DirMinMB     int      `toml:"dir_min_mb"`
DirRoots     []string `toml:"dir_roots"`
DirDepth     int      `toml:"dir_depth"`
ExcludeUnder []string `toml:"exclude_under"`
}

### internal/core/rule/rule.go
type Rule struct {
ID          string   `toml:"id"`
Name        string   `toml:"name"`
Risk        Risk     `toml:"risk"`
Regenerable bool     `toml:"regenerable"`
Platforms   []string `toml:"platforms"` // darwin | linux | windows; empty = all
Kind        Kind     `toml:"kind"`
// LegacyDataType accepts the pre-existing `data_type` key so existing rule
// files keep working; it is folded into Kind (see Kind()).
LegacyDataType string   `toml:"data_type"`
Impact         string   `toml:"impact"`
Apps           []string `toml:"apps"`
MinMB          int      `toml:"min_mb"` // only recommend if size >= this
// Structured impact metadata (design-baseline §2.2). All fields are
// optional; empty/false means the UI falls back to the Impact text.
// RebuildCost is one of low | medium | high; RebuildCostNote carries the
// typical description (e.g. "首次构建约慢 3 倍").
RebuildCost       string `toml:"rebuild_cost"`
RebuildCostNote   string `toml:"rebuild_cost_note"`
RequiresNetwork   bool   `toml:"requires_network"`
Shared            bool   `toml:"shared"`
AffectsLoginState bool   `toml:"affects_login_state"`
PostCleanHint     string `toml:"post_clean_hint"`
// ImpactWarning 当用户选中该条目时将显示的警告/后果描述。
// 当 ImpactWarning 非空时，UI 将在清理确认前显示该警告块，
// 即使 Rule 中的 Impact 也会随候选项一起传递。此字段旨在替代
// FluentCleaner 的 Warning 字段，提供更安全的清理前提示。
ImpactWarning string `toml:"impact_warning"`
// ImpactConfirmRequired 当用户确认后是否需要二次确认。
// 当该字段为 true 时，UI 将在删除前再次弹出确认对话框，
// 增加一层安全防护，避免误操作。
ImpactConfirmRequired bool `toml:"impact_confirm_required"`
// NoPathDelete forbids path-based deletion even after the measure_only
// second confirmation. For system-critical locations (WinSxS, privileged
// package stores) that must only be handled through Guide. policy and
// clean enforce it independently of the rule file.
NoPathDelete bool `toml:"no_path_delete"`
// DefaultSelectedOverride, when non-nil, overrides Risk.DefaultSelected()
// for this rule. Used for safe-tier items whose regeneration is expensive.
DefaultSelectedOverride *bool `toml:"-"`
// Category 是归属大类（agent / devenv / devtool / browser / system），仅用于汇总页分组展示。
Category string `toml:"category"`
// Vendor 是品牌标识（如 claude、codex、vscode），前端据此取对应的 logo。
Vendor string `toml:"vendor"`
// Path-based cleanup fields
Mode    PathMode `toml:"mode"`
Paths   []string `toml:"paths"`
Exclude []string `toml:"exclude"`
// Command-based cleanup fields; when set, cleanup runs this argv array
// instead of file operations. No shell interpolation is performed.
Command []string `toml:"command"`
// Guide 是官方命令（argv 数组）。系统项可经 elevate 通道在二次确认后执行，
// 但不进入 policy→clean 路径删除流水线，也不经用户 shell。
Guide []string `toml:"guide"`
// NeedsOptIn marks rules that must stay hidden until the user explicitly
// enables that coverage area (e.g. agent session history). The risk gates
// still apply; this only controls whether the rule participates in a scan.
NeedsOptIn bool `toml:"needs_opt_in"`
// MinAgeDays is a rule-level retention window that overrides the global
// keepRecentDays when set. 0 means use the global value.
MinAgeDays int `toml:"min_age_days"`
// CohortWith lists rule IDs that must be cleaned in the same run so
// dependent indexes stay consistent (e.g. Codex sessions + index).
CohortWith []string `toml:"cohort_with"`
// Hook is an optional name linking this rule to a clean.Hook registered
// in Go code (e.g. "npm"). This is the stable bridge between declarative
// data and procedural logic: rules without a hook need no Go code, rules
// that need a pre-check or post-run step declare the hook name here and
// the engine invokes the registered hook by that name. Empty means no
// custom logic. See internal/core/clean/hook.go.
Hook string `toml:"hook"`
// Discover 字段：路径无法用固定位置描述、需在用户目录下按标记文件查找时使用（如 Rust 项目的 target/）。
// DiscoverRoots 为搜索根目录，DiscoverMarker 为标记文件名，DiscoverSubdir 为要测量的子目录，
// DiscoverDepth 为最大搜索深度（0 时取默认值）。
DiscoverRoots  []string `toml:"discover_roots"`
DiscoverMarker string   `toml:"discover_marker"`
DiscoverSubdir string   `toml:"discover_subdir"`
DiscoverDepth  int      `toml:"discover_depth"`
}

### internal/core/rulelint/lint.go
type Issue struct {
RuleID   string `json:"ruleId"`
RuleName string `json:"ruleName,omitempty"`
Severity string `json:"severity"`
Code     string `json:"code"`
Message  string `json:"message"`
// Path 是触发该问题的具体路径（结构性问题上为空）。
Path string `json:"path,omitempty"`
// Anchor 是最近一个存在的祖先目录，用来解释「为什么这样判断」。
Anchor string `json:"anchor,omitempty"`
}

### internal/core/rulelint/lint.go
type Result struct {
Goos string `json:"goos"`
Home string `json:"home"`
// Total 是注册表里的规则总数。
Total int `json:"total"`
// Applicable 是当前平台适用的规则数。
Applicable int `json:"applicable"`
// WithTargets 是至少有一个现存目标的规则数。
WithTargets int `json:"withTargets"`
// WithoutTargets 是适用但当前没有任何现存目标的规则数。
// 这通常意味着对应工具没装，不等于规则写错了。
WithoutTargets int            `json:"withoutTargets"`
Issues         []Issue        `json:"issues"`
Counts         map[string]int `json:"countsBySeverity"`
ByCode         map[string]int `json:"countsByCode"`
Note           string         `json:"note,omitempty"`
}

### internal/core/rulestats/rulestats.go
type Hit struct {
Name  string
Bytes int64
Items int
}

### internal/core/rulestats/rulestats.go
type RuleStat struct {
RuleID    string  `json:"ruleId"`
Name      string  `json:"name,omitempty"`
Scans     int     `json:"scans"`
Hits      int     `json:"hits"`
HitRate   float64 `json:"hitRate"`
Bytes     int64   `json:"bytes"`
Items     int     `json:"items"`
LastBytes int64   `json:"lastBytes"`
LastHitAt string  `json:"lastHitAt,omitempty"`
}

### internal/core/rulestats/rulestats.go
type Report struct {
GeneratedAt string     `json:"generatedAt"`
TotalScans  int        `json:"totalScans"`
Rules       []RuleStat `json:"rules"`
}

### internal/core/safety/safety.go
type Policy struct {
// Root is the normalized home root used for proactive symlink-jail checks.
Root string
// Protected is the set of absolute paths that must never be scanned,
// measured, or deleted. A candidate is rejected if it is a protected
// path or lies under one.
Protected []string
// ProtectedPaths are prefix-matched paths that must never be scanned,
// measured, or deleted. A candidate is rejected if its path starts
// with one of these prefixes. More flexible than exact Protected match.
ProtectedPaths []string
// DenyGlobs are patterns (matched against the cleaned absolute path)
// that must never be deleted regardless of which rule produced them.
// Used for system-critical locations.
DenyGlobs []string
// AllowSymlinks controls whether symlinked paths may be followed during
// measurement. Following symlinks can pull unrelated data into a size
// count and, worse, cause deletion to escape the cache directory.
AllowSymlinks bool
// allowPathsSet holds normalized paths the user explicitly opted into.
// Under these prefixes the built-in user-dir redline and protected
// basename/extension guards are relaxed; system/cloud/credential redlines
// and all custom deny globs still apply.
allowPathsSet []string
// userDirPrefixes marks prefixSet entries that came from user-dir redlines.
userDirPrefixes map[string]bool
// protectedSet, denyCompiled are derived for fast lookup.
protectedSet map[string]bool
// protectedPathsSet is a slice of prefix strings for fast under-check.
protectedPathsSet []string
// prefixSet 按祖先路径查找，开销与路径深度有关而非保护项数量。
prefixSet   map[string]bool
denyMu      sync.Mutex
denyMatches map[string]string
}

### internal/core/safety/safety.go
type RedlinePath struct {
Path     string
Category RedlineCategory
}

### internal/core/scan/adaptive_config.go
type AdaptiveConfig struct {
// 通用配置
UseDirIndex bool
MaxDepth    int
BatchSize   int
WorkerCount int
// 类型特定配置
LargeFileConfig    *LargeFileConfig
DuplicateConfig    *DuplicateConfig
DiskAnalysisConfig *DiskAnalysisConfig
ProjectConfig      *ProjectConfig
}

### internal/core/scan/adaptive_config.go
type LargeFileConfig struct {
MinBytes          int64
UseQuickScan      bool // macOS Spotlight
QuickScanFallback bool // 快速扫描失败时回退到完整扫描
MemoryOptimized   bool // 内存优化模式
}

### internal/core/scan/adaptive_config.go
type DuplicateConfig struct {
MinBytes        int64
MaxHashWorkers  int
UseSamplingOnly bool // 仅使用采样哈希
SkipFullHash    bool // 跳过全量哈希
CacheHashes     bool // 缓存哈希结果
}

### internal/core/scan/adaptive_config.go
type DiskAnalysisConfig struct {
UseTreemap      bool // 是否生成treemap
TreemapMaxNodes int  // treemap最大节点数
SnapshotEnabled bool // 是否创建快照
DiffEnabled     bool // 是否启用差异对比
}

### internal/core/scan/adaptive_config.go
type ProjectConfig struct {
MinBytes        int64
CheckGitStatus  bool // 检查Git状态
MaxProjectDepth int  // 最大项目深度
SkipBuildCache  bool // 跳过构建缓存
}

### internal/core/scan/adaptive_config.go
type ConfigGenerator struct {
SystemLoad      SystemLoad
ScanHistory     []ScanHistory
UserPreferences UserPreferences
// DirIndexEnabled 报告扫描层已有的目录缓存是否可用（由调用方注入）。
// 不可用时 UseDirIndex 必须为 false —— 否则配置会承诺一个不存在的加速，
// 调用方依据它做出的取舍就失去意义。
DirIndexEnabled bool
}

### internal/core/scan/adaptive_config.go
type SystemLoad struct {
CPULoad      float64 // 0-1
MemoryUsage  float64 // 0-1
DiskIO       float64 // 0-1
BatteryLevel float64 // 0-1, 0表示未知
IsLaptop     bool
IsSSD        bool
}

### internal/core/scan/adaptive_config.go
type ScanHistory struct {
Type         ScanType
Duration     time.Duration
FilesScanned int64
Success      bool
Timestamp    time.Time
}

### internal/core/scan/adaptive_config.go
type UserPreferences struct {
PreferSpeed     bool // 优先速度
PreferAccuracy  bool // 优先准确性
AllowBackground bool // 允许后台扫描
MemorySensitive bool // 内存敏感
}

### internal/core/scan/children.go
type Child struct {
Path      string `json:"path"`
Name      string `json:"name"`
IsDir     bool   `json:"isDir"`
SizeBytes int64  `json:"sizeBytes"`
ItemCount int    `json:"itemCount"`
// Identity 是列出时的快照，清理前由执行器复检（TOCTOU 防护）。
Identity identity.FileIdentity `json:"-"`
}

### internal/core/scan/optimizer.go
type ScanOptimizer struct {
mu sync.Mutex
// 历史性能数据：路径 -> 扫描时间
history map[string]time.Duration
// 文件数量统计：路径 -> 文件数量
fileCounts map[string]int64
}

### internal/core/scan/optimizer.go
type ScanStrategy struct {
// 模式：full, quick, hybrid
Mode string
// 是否使用目录缓存
UseDirIndex bool
// 并发worker数量
WorkerCount int
// 批次大小（用于批量处理）
BatchSize int
// 扫描深度限制
MaxDepth int
}

### internal/core/scan/scan.go
type Candidate struct {
// RuleID is the rule that produced this candidate.
RuleID string
// Name is the human-readable rule name.
Name string `json:"name"`
// Risk classifies how safe this target is. It is the single semantic that
// decides whether the candidate is default-selected, merely offered, or
// structurally locked (see rule.Risk).
Risk rule.Risk `json:"risk"`
// Kind describes what the data IS, independent of which agent owns it.
Kind rule.Kind `json:"kind"`
// Category 与 Vendor 来自规则，用于汇总页按归属分组、按品牌取 logo。
Category string `json:"category"`
Vendor   string `json:"vendor"`
// Paths are the concrete paths measured for this candidate. They remain the
// display/drill-down roots; ExecutePaths is the authoritative deletion set.
Paths []string `json:"paths"`
// PathMode preserves the rule's deletion semantics. In particular,
// PathModeContents must keep Paths as roots and delete ExecutePaths only.
PathMode rule.PathMode `json:"pathMode,omitempty"`
// ExecutePaths contains the exact paths the executor may touch. For whole
// and glob rules it mirrors Paths; for contents rules it contains the safe
// children expanded at scan time.
ExecutePaths []string `json:"executePaths,omitempty"`
// Command is the validated argv from a command-based rule. When non-empty,
// the executor runs it instead of performing path deletion.
Command []string `json:"command,omitempty"`
// SizeBytes is the total measured size across Paths.
SizeBytes int64 `json:"sizeBytes"`
// ItemCount is the number of files/dirs measured.
ItemCount int `json:"itemCount"`
// Regenerable indicates whether the data can be recreated.
Regenerable bool `json:"regenerable"`
// Impact is the human-readable explanation shown in the UI.
Impact string `json:"impact"`
// ImpactWarning 当用户选中该条目时将显示的警告/后果描述。
// 当 ImpactWarning 非空时，UI 将在清理确认前显示该警告块。
ImpactWarning string `json:"impactWarning,omitempty"`
// Structured impact metadata from the rule (design-baseline §2.2).
// All optional; the UI falls back to Impact when unset.
RebuildCost       string `json:"rebuildCost,omitempty"`
RebuildCostNote   string `json:"rebuildCostNote,omitempty"`
RequiresNetwork   bool   `json:"requiresNetwork,omitempty"`
Shared            bool   `json:"shared,omitempty"`
AffectsLoginState bool   `json:"affectsLoginState,omitempty"`
PostCleanHint     string `json:"postCleanHint,omitempty"`
// NoPathDelete: system-critical locations that may only be measured and
// guided to an official command, never deleted by path.
NoPathDelete bool `json:"noPathDelete,omitempty"`
// Selected is the checkbox state. It is derived from Risk.DefaultSelected()
// unless an explicit rule-level override applies. Non-selectable risks
// (protected/unknown/measure_only) are always false.
Selected bool `json:"selected"`
// HookName is the optional name of a clean.Hook registered for this
// rule (e.g. "npm"). Empty for rules that need no custom logic. The
// scanner copies it from the rule so the executor can invoke the hook
// by name without re-loading the rule registry.
HookName string `json:"hook,omitempty"`
// Identity is a frozen snapshot of Paths taken at scan time. The executor
// re-verifies it before deleting (TOCTOU defence): if a file drifted or was
// replaced between scan and clean, that path is aborted, not deleted.
Identity []identity.FileIdentity `json:"-"`
// Guide 是仅用于展示的官方命令（argv 数组），供 measure_only 项引导用户在终端执行。
// CachePal 从不执行它。
Guide []string `json:"guide,omitempty"`
// NeedsReview 表示候选在 24h 内有修改（safety.VerdictNeedsReview）。
// 它不阻止清理，但会把默认勾选降为 false，避免误删进行中的工作。
NeedsReview bool `json:"needsReview,omitempty"`
// NewestDaysAgo 是候选路径中最新一次修改距今天数（-1 = 未知）。
// 用于前端时间桶筛选；与 NeedsReview 共用同一套 mtime 事实。
NewestDaysAgo int64 `json:"newestDaysAgo"`
// ConfirmedMeasureOnly 表示用户已对 measure_only 项完成二次确认。
// 仅执行期使用（json:"-" 不下发前端），由 services / CLI 在用户确认后置位；
// policy 与 clean 都会校验它，未经确认的 measure_only 一律拒绝。
ConfirmedMeasureOnly bool `json:"-"`
// PathSizes 是逐路径测量结果，供趋势快照做目录级增长追踪。
// 只读遥测，不参与清理决策；仅记录 >= PathSizeMinBytes 的路径以控制体积。
PathSizes []PathSize `json:"pathSizes,omitempty"`
}

### internal/core/scan/scan.go
type PathSize struct {
Path  string `json:"path"`
Bytes int64  `json:"bytes"`
Count int    `json:"count"`
}

### internal/core/scan/scan.go
type Skipped struct {
Path   string `json:"path"`
Reason string `json:"reason"`
}

### internal/core/scan/scan.go
type Measured struct {
RuleID string `json:"ruleId"`
Name   string `json:"name,omitempty"`
Bytes  int64  `json:"bytes"`
Items  int    `json:"items"`
}

### internal/core/scan/scan.go
type Plan struct {
Candidates []Candidate
// Measured records every rule that produced measurable content in this
// scan, independent of later candidate filtering.
Measured []Measured `json:"measured,omitempty"`
// TotalBytes is the sum of selected candidates.
TotalBytes int64
// TotalSelected is the count of selected candidates.
TotalSelected int
// Skipped is capped evidence; SkipCounts holds the FULL per-reason totals
// so the UI reports exact numbers even when the list is truncated.
Skipped    []Skipped
SkipCounts map[string]int
}

### internal/core/scan/scanner.go
type Scanner struct {
reg    *rule.Registry
policy *safety.Policy
// home is the user's home directory. It is injected (rather than resolved
// here) so "~" expansion has a single source of truth shared with the
// safety policy, and so tests can point it at a temp tree.
home string
// onProgress, when non-nil, is invoked once per rule as its measurement
// finishes (name + done/total). It is called from multiple goroutines and
// must be safe for concurrent use. Errors are never propagated through it.
onProgress func(Progress)
// minAgeDays 排除最近 N 天内修改过的顶层条目（0 = 不过滤）。
// 用于设置里的 keepRecentDays：最近使用过的缓存不推荐清理。
minAgeDays int
// minBytes / maxBytes 在候选级别按测量大小筛选（0 = 不限）。
minBytes int64
maxBytes int64
// scope 限定扫描范围（已规范化的绝对路径）；为空表示全盘，不做限制。
scope []string
// skipped 在各 Scanner 副本（WithXxx）间共享指针，收集扫描时未能
// 计入结果的路径；mutex 保护并行规则 worker 的写入。
skipped *skippedCollector
// dirIndex 非空时，未变化的规则路径复用上次测量结果，跳过深度遍历。
// 为空（默认）时行为与引入前完全一致：每次全量。
dirIndex DirIndex
// workerLimit 是并行测量规则的并发上限；0 表示使用 maxScanWorkers。
workerLimit int
}

### internal/core/scan/scanner.go
type DirIndex interface {
Lookup(dir string) (bytes int64, count int, ok bool)
Put(dir string, bytes int64, count int, scanStarted time.Time)
}

### internal/core/scan/scanner.go
type skippedCollector struct {
mu     sync.Mutex
items  []Skipped
counts map[string]int
}

### internal/core/scan/scanner.go
type Progress struct {
Current      string
Done         int
Total        int
FilesChecked int
BytesScanned int64
}

### internal/core/scan/scanner.go
type contentsMeasurement struct {
size       int64
count      int
review     bool
whole      bool
targets    []string
identities []identity.FileIdentity
}

### internal/core/scan/scheduler.go
type ScanJob struct {
ID        string
Type      ScanType
Priority  ScanPriority
Roots     []string
Params    map[string]interface{}
Cancel    context.CancelFunc
StartedAt time.Time
}

### internal/core/scan/scheduler.go
type SystemMetrics struct {
Timestamp   time.Time
CPULoad     float64 // 0-1
MemoryUsage float64 // 0-1
ActiveScans int
TotalScans  int
}

### internal/core/scan/scheduler.go
type Scheduler struct {
mu sync.RWMutex
// 任务管理
jobs     map[string]*ScanJob
jobQueue []*ScanJob // 按优先级排序的队列
// 资源管理
maxConcurrent int
activeJobs    int
// 性能监控
metricsHistory []SystemMetrics
lastMetricTime time.Time
// 配置
config SchedulerConfig
}

### internal/core/scan/scheduler.go
type SchedulerConfig struct {
MaxConcurrent   int           // 最大并发任务数
MetricsInterval time.Duration // 指标收集间隔
AdaptiveMode    bool          // 是否启用自适应模式
LowCPULimit     float64       // 低CPU负载阈值
HighCPULimit    float64       // 高CPU负载阈值
LowMemoryLimit  float64       // 低内存阈值
}

### internal/core/sessions/aggregate.go
type AgeBuckets struct {
Within7d  int   `json:"within7d"`
D7To30    int   `json:"d7to30"`
Over30d   int   `json:"over30d"`
Bytes7d   int64 `json:"bytesWithin7d"`
Bytes7_30 int64 `json:"bytes7to30"`
BytesOver int64 `json:"bytesOver30d"`
}

### internal/core/sessions/aggregate.go
type Group struct {
Key          string     `json:"key"`
Agent        string     `json:"agent"`
Project      string     `json:"project"`
IDPrefix     string     `json:"idPrefix"`
SessionCount int        `json:"sessionCount"`
FileCount    int        `json:"fileCount"`
TotalBytes   int64      `json:"totalBytes"`
Ages         AgeBuckets `json:"ages"`
Newest       time.Time  `json:"newest"`
Oldest       time.Time  `json:"oldest"`
// SessionIDs 是组内会话。批量隔离时据此构造清单，但确认仍按会话逐个列出。
SessionIDs []string `json:"sessionIds"`
}

### internal/core/sessions/aggregate.go
type View struct {
SchemaVersion int       `json:"schemaVersion"`
GeneratedAt   time.Time `json:"generatedAt"`
PrefixLen     int       `json:"prefixLen"`
Disclaimer    string    `json:"disclaimer"`
Boundary      string    `json:"boundary"`
Groups        []Group   `json:"groups"`
}

### internal/core/sessions/discover.go
type Info struct {
quarantine.Session
TotalBytes int64     `json:"totalBytes"`
FileCount  int       `json:"fileCount"`
ModTime    time.Time `json:"modTime"`
// AccessTime 是对话记录文件的 atime；卷以 noatime 挂载时可能早于 ModTime，
// LastUsed 取两者较晚者。
AccessTime time.Time `json:"accessTime"`
LastUsed   time.Time `json:"lastUsed"`
// Tokens 是该会话转录里可读到的 token 用量；读不到时为 0。
// 价格不在这里折算——单价属于用户设置，由服务层按模型价目表计算。
Tokens aicost.Tokens `json:"tokens"`
// TokensByModel 是按模型拆分的用量，键为转录里记录的模型 id。
TokensByModel map[string]aicost.Tokens `json:"tokensByModel,omitempty"`
// TokensByDay 是按本地日期拆分的用量，供时间窗与预算展示。
TokensByDay map[string]aicost.Tokens `json:"tokensByDay,omitempty"`
// TokensByModelDay 是「模型 → 日期 → 用量」，供按时间窗拆分到模型。
TokensByModelDay map[string]map[string]aicost.Tokens `json:"tokensByModelDay,omitempty"`
}

### internal/core/sessions/discover.go
type transcriptStats struct {
messages    int
attachments int
cwd         string
// tokens 是本文件可读到的 token 用量合计；tokensByModel 按模型拆分。
// 读不到 usage 的转录保持零值，不伪造。
tokens        aicost.Tokens
tokensByModel map[string]aicost.Tokens
// tokensByDay 按本地日期（YYYY-MM-DD）分桶，供「预算/时间窗」展示。
// 行里没有可解析时间戳时归入空键，只计入全量，不猜测日期。
tokensByDay map[string]aicost.Tokens
// tokensByModelDay 是「模型 → 日期 → 用量」，用于按时间窗拆分到模型。
tokensByModelDay map[string]map[string]aicost.Tokens
}

### internal/core/sessions/discover.go
type claudeUsageEntry struct {
model  string
day    string
tokens aicost.Tokens
}

### internal/core/sessionsync/sync.go
type Config struct {
SchemaVersion int    `json:"schemaVersion"`
Target        string `json:"target"`     // 同步根目录（同步盘路径）
Passphrase    string `json:"passphrase"` // 加密口令
}

### internal/core/sessionsync/sync.go
type RemoteSession struct {
ID           string `json:"id"`
Agent        string `json:"agent"`
Project      string `json:"project"`
Title        string `json:"title,omitempty"`
MessageCount int    `json:"messageCount"`
SizeBytes    int64  `json:"sizeBytes"`
LastUsed     string `json:"lastUsed"`   // 打包时会话的最后活跃时间（RFC3339）
PackagedAt   string `json:"packagedAt"` // 本条记录写入时间（RFC3339）
Device       string `json:"device"`
File         string `json:"file"`     // 包在 Store 内的相对路径，如 claude/<id>.cspack
Checksum     string `json:"checksum"` // 解密后明文 tar.gz 的 SHA-256
}

### internal/core/sessionsync/sync.go
type Manifest struct {
SchemaVersion int             `json:"schemaVersion"`
UpdatedAt     string          `json:"updatedAt"`
Sessions      []RemoteSession `json:"sessions"`
}

### internal/core/sessionsync/sync.go
type PushResult struct {
Pushed    []string `json:"pushed"`
Skipped   []string `json:"skipped"`
Conflicts []string `json:"conflicts"`
Errors    []string `json:"errors"`
}

### internal/core/sessionsync/sync.go
type PullResult struct {
Restored []string `json:"restored"`
Skipped  []string `json:"skipped"`
Errors   []string `json:"errors"`
}

### internal/core/sessionsync/sync.go
type entryMeta struct {
SchemaVersion int       `json:"schemaVersion"`
ID            string    `json:"id"`
Agent         string    `json:"agent"`
Project       string    `json:"project"`
MessageCount  int       `json:"messageCount"`
LastUsed      time.Time `json:"lastUsed"`
Files         []struct {
Path string `json:"path"`
Role string `json:"role"`
} `json:"files"`
}

### internal/core/sessionsync/sync.go
type RemoteSummary struct {
Count      int            `json:"count"`
Bytes      int64          `json:"bytes"`
PerAgent   map[string]int `json:"perAgent"`
UpdatedAt  string         `json:"updatedAt"`
HasStore   bool           `json:"hasStore"`
StoreError string         `json:"storeError,omitempty"`
}

### internal/core/sessionsync/sync.go
type LocalSummary struct {
Count    int            `json:"count"`
Bytes    int64          `json:"bytes"`
PerAgent map[string]int `json:"perAgent"`
}

### internal/core/skills/skills.go
type Info struct {
// Dir 所属技能根目录的展开绝对路径（如 /Users/x/.claude/skills）。
Dir string `json:"dir"`
// Name 技能名：优先 SKILL.md frontmatter 的 name，否则目录名。
Name string `json:"name"`
// DirName 实际目录/软链名（可能与 name 不同，如带版本后缀）。
DirName string `json:"dirName"`
// Description SKILL.md 的 description；缺失为空。
Description string `json:"description,omitempty"`
// Path 条目绝对路径（实体目录或软链本身）。
Path string `json:"path"`
// Link 标记该条目是软链。
Link bool `json:"link"`
// LinkTarget 软链指向（原样，未展开）；非软链为空。
LinkTarget string `json:"linkTarget,omitempty"`
// LinkValid 软链目标是否存在；非软链恒为 true。
LinkValid bool `json:"linkValid"`
// SizeBytes 实体目录大小（不含软链目标）；软链条目为 0。
SizeBytes int64 `json:"sizeBytes"`
// FileCount 实体目录内的文件数；软链条目为 0。
FileCount int `json:"fileCount"`
// Hash 内容哈希（只统计文本与代码文件，阈值内）；超限或读取失败为空。
Hash string `json:"hash,omitempty"`
// Issues 问题标记（broken_link / no_meta / duplicate / diverged）。
Issues []string `json:"issues,omitempty"`
// Modified 最后修改时间（RFC3339）。实体目录取目录自身 mtime 与内部文件 mtime 的最大值。
Modified string `json:"modified,omitempty"`
// InstalledAt 条目创建时间（ctime，近似安装时间），RFC3339。
InstalledAt string `json:"installedAt,omitempty"`
}

### internal/core/skills/skills.go
type Summary struct {
// Dirs 实际扫描的目录（存在的）。
Dirs []string `json:"dirs"`
// Skills 全部条目（含软链与问题条目）。
Skills []Info `json:"skills"`
// TotalBytes 实体目录的总大小（软链不计入，避免重复统计）。
TotalBytes int64 `json:"totalBytes"`
// ScannedAt 扫描时间。
ScannedAt time.Time `json:"scannedAt"`
}

### internal/core/skills/skills.go
type Scanner struct {
// Dirs 是要扫描的技能根目录（支持 ~ 前缀）。
Dirs []string
// Home 用于展开 ~；为空时按 os.UserHomeDir 解析。
Home string
}

### internal/core/skills/skills.go
type skillMeta struct {
name string
desc string
}

### internal/core/space/space.go
type Usage struct {
// Path 是被查询的路径（卷由它推断）。
Path string `json:"path"`
// Total 是卷总容量。
Total int64 `json:"totalBytes"`
// Used 是已用字节（Total - 非特权可用块），与 Finder/df 的口径一致。
Used int64 `json:"usedBytes"`
// Free 是当前用户可用字节（保留块不计入）。
Free int64 `json:"freeBytes"`
}

### internal/core/state/state.go
type Settings struct {
ScanRoots []string `json:"scanRoots"`
SkillDirs []string `json:"skillDirs"`
}

### internal/core/state/state.go
type ScanRecord struct {
StartedAt        string `json:"startedAt"`
DurationMs       int64  `json:"durationMs"`
SourceCount      int    `json:"sourceCount"`
ItemCount        int    `json:"itemCount"`
ReclaimableBytes int64  `json:"reclaimableBytes"`
}

### internal/core/sysmaint/contextmenu/contextmenu.go
type Entry struct {
ID                string    `json:"id"` // regRoot + "||" + regSubpath
DisplayName       string    `json:"displayName"`
KeyName           string    `json:"keyName"`
RegistryPath      string    `json:"registryPath"`
RegRoot           string    `json:"regRoot"` // HKCU | HKLM
RegSubpath        string    `json:"regSubpath"`
Scope             string    `json:"scope"` // file | folder | background | drive | library
IconPath          string    `json:"iconPath,omitempty"`
Command           string    `json:"command,omitempty"`
ExePath           string    `json:"exePath,omitempty"`
ExeStatus         ExeStatus `json:"exeStatus"`
NeedsAdmin        bool      `json:"needsAdmin"`
IsSystemProtected bool      `json:"isSystemProtected"`
RiskLevel         string    `json:"riskLevel"` // safe | caution | danger
}

### internal/core/sysmaint/contextmenu/contextmenu.go
type ScanResult struct {
Entries        []Entry `json:"entries"`
InvalidCount   int     `json:"invalidCount"`
ScanDurationMS int64   `json:"scanDurationMs"`
}

### internal/core/sysmaint/contextmenu/contextmenu.go
type DeleteRequest struct {
ID         string `json:"id"`
RegRoot    string `json:"regRoot"`
RegSubpath string `json:"regSubpath"`
}

### internal/core/sysmaint/contextmenu/contextmenu.go
type DeleteDetail struct {
ID      string `json:"id"`
Success bool   `json:"success"`
Error   string `json:"error,omitempty"`
}

### internal/core/sysmaint/contextmenu/contextmenu.go
type DeleteResult struct {
DeletedCount int            `json:"deletedCount"`
FailedCount  int            `json:"failedCount"`
Details      []DeleteDetail `json:"details"`
BackupReg    string         `json:"backupReg,omitempty"` // 合并备份 .reg，双击可导入恢复
Message      string         `json:"message,omitempty"`
}

### internal/core/sysmaint/contextmenu/verdict.go
type ScanTarget struct {
Scope   string
RelPath string
}

### internal/core/sysmaint/optimization/definitions_win.go
type winScalar struct {
d uint32
s string
}

### internal/core/sysmaint/optimization/definitions_win.go
type winSpec struct {
key       string
value     string
kind      winValueKind
optimized winScalar
def       winScalar
}

### internal/core/sysmaint/optimization/optimization.go
type Item struct {
ID                string
Category          Category
Risk              Risk
Name              string
Description       string
Optimized         bool
Available         bool
RequiresRestart   bool
RequiresElevation bool
}

### internal/core/sysmaint/optimization/optimization_darwin.go
type prefValue struct {
kind valueKind
b    bool
i    int64
s    string
}

### internal/core/sysmaint/optimization/optimization_darwin.go
type settingSpec struct {
domain       string
key          string
kind         valueKind
defaultValue *prefValue
recommended  *prefValue
disabled     *prefValue
}

### internal/core/sysmaint/optimization/optimization_other.go
type ErrUnsupported struct{}

### internal/core/sysmaint/privacy/privacy.go
type Item struct {
ID                    string    `json:"id"`
App                   string    `json:"app"`
Category              Category  `json:"category"`
Path                  string    `json:"path"`
SizeBytes             int64     `json:"sizeBytes"`
FileCount             int       `json:"fileCount"`
Consequence           string    `json:"consequence"`
Recovery              string    `json:"recovery"`
RequiresSecondConfirm bool      `json:"requiresSecondConfirm"`
Risk                  rule.Risk `json:"risk"`
// Excluded 非空时该项被边界规则排除，只展示不提供清理。
Excluded string `json:"excluded,omitempty"`
// BlockedByPermission 表示该读取失败来自系统权限限制，可被 UI 转成授权引导。
BlockedByPermission bool `json:"blockedByPermission,omitempty"`
}

### internal/core/sysmaint/privacy/privacy.go
type ScanResult struct {
ScanID      string           `json:"scanId"`
Platform    string           `json:"platform"`
GeneratedAt time.Time        `json:"generatedAt"`
Boundary    string           `json:"boundary"`
Items       []Item           `json:"items"`
Permission  *PermissionIssue `json:"permission,omitempty"`
}

### internal/core/sysmaint/privacy/privacy.go
type PermissionIssue struct {
Kind            string   `json:"kind"`
Title           string   `json:"title"`
Description     string   `json:"description"`
Instructions    string   `json:"instructions"`
CanOpenSettings bool     `json:"canOpenSettings"`
AffectedPaths   []string `json:"affectedPaths,omitempty"`
Detail          string   `json:"detail,omitempty"`
}

### internal/core/sysmaint/privacy/privacy.go
type PlanItem struct {
ID                    string                  `json:"id"`
App                   string                  `json:"app"`
Category              Category                `json:"category"`
Path                  string                  `json:"path"`
SizeBytes             int64                   `json:"sizeBytes"`
FileCount             int                     `json:"fileCount"`
Consequence           string                  `json:"consequence"`
RequiresSecondConfirm bool                    `json:"requiresSecondConfirm"`
Risk                  rule.Risk               `json:"-"`
Identity              []identity.FileIdentity `json:"-"`
}

### internal/core/sysmaint/privacy/privacy.go
type Plan struct {
ID        string     `json:"id"`
ScanID    string     `json:"scanId"`
CreatedAt time.Time  `json:"createdAt"`
ExpiresAt time.Time  `json:"expiresAt"`
Items     []PlanItem `json:"items"`
Digest    string     `json:"digest"`
Boundary  string     `json:"boundary"`
}

### internal/core/sysmaint/privacy/privacy.go
type Confirmation struct {
PlanID  string   `json:"planId"`
Digest  string   `json:"digest"`
ItemIDs []string `json:"itemIds"`
// SecondConfirm 只在清单含需二次确认的项时才有意义。
SecondConfirm bool      `json:"secondConfirm"`
ConfirmedAt   time.Time `json:"confirmedAt"`
}

### internal/core/sysmaint/privacy/privacy.go
type ResultItem struct {
ID     string `json:"id"`
Path   string `json:"path"`
Status string `json:"status"` // moved / skipped / failed
Error  string `json:"error,omitempty"`
Moved  int    `json:"moved"`
}

### internal/core/sysmaint/privacy/privacy.go
type Result struct {
TaskID     string       `json:"taskId"`
PlanID     string       `json:"planId"`
TrashName  string       `json:"trashName"`
StartedAt  time.Time    `json:"startedAt"`
FinishedAt time.Time    `json:"finishedAt"`
Items      []ResultItem `json:"items"`
FreedBytes int64        `json:"freedBytes"`
Restorable bool         `json:"restorable"`
}

### internal/core/sysmaint/privacy/privacy.go
type UndoReport struct {
TaskID   string   `json:"taskId"`
Restored []string `json:"restored"`
Missing  []string `json:"missing"`
Failed   []string `json:"failed"`
}

### internal/core/sysmaint/privacy/privacy.go
type Checker interface {
CheckAll(paths []string) error
}

### internal/core/sysmaint/privacy/privacy.go
type Engine struct {
Exec  clean.Executor
Bin   interface{ Available() bool }
Guard Checker
Now   func() time.Time
NewID func(prefix string) string
mu      sync.Mutex
scans   map[string]*ScanResult
plans   map[string]*Plan
history map[string][]clean.Result
}

### internal/core/sysmaint/privacy/privacy.go
type CatalogItem struct {
ID          string
App         string
Category    Category
Path        string
Consequence string
Risk        rule.Risk
Second      bool
}

### internal/core/sysmaint/process/process.go
type Info struct {
PID       int32
PPID      int32
CPU       float64 // ps pcpu 原样
RSS       int64   // 字节（ps rss KB * 1024）
StartTime string  // ps etime 原样（如 "3-02:11:45"），展示用
Command   string  // 完整 args，供「如何启动」展示
User      string  // 属主用户名；空表示未知（未取到不阻塞清单）
Ports     []int   // 监听端口（去重升序）；端口查询失败时为空，不阻塞清单
}

### internal/core/sysmaint/process/process.go
type Lister interface {
// List 返回当前用户可见的进程清单（解析失败的行跳过，不返回错误给整批）。
List() ([]Info, error)
// CurrentUser 返回当前属主名，用于「仅允许结束当前用户进程」判定；
// 取不到时返回空串，届时 Kill 走保守路径（见 Kill 判定）。
CurrentUser() string
}

### internal/core/sysmaint/process/process.go
type KillRequest struct {
PID  int32
User string
}

### internal/core/sysmaint/process/process.go
type KillResult struct {
Outcome KillOutcome
Message string
}

### internal/core/sysmaint/process/process_unix.go
type PSLister struct{}

### internal/core/sysmaint/process/process_windows.go
type TasklistLister struct{}

### internal/core/sysmaint/refresh/refresh.go
type Action struct {
ID      string `json:"id"`
Name    string `json:"name"`
Detail  string `json:"detail"`
Command string `json:"command"` // 仅展示，实际执行走 CommandFor
}

### internal/core/sysmaint/refresh/refresh.go
type Result struct {
ID      string `json:"id"`
OK      bool   `json:"ok"`
Message string `json:"message"`
}

### internal/core/sysmaint/refresh/refresh.go
type DiskHealth struct {
Status    string `json:"status"` // Healthy / Warning / Unhealthy / Unknown
Detail    string `json:"detail"`
Optimized string `json:"optimized"` // 只读建议：trim / reindex / none
}

### internal/core/sysmaint/regresidue/regresidue.go
type Entry struct {
Path           string   `json:"path"`           // 主键路径（HKCR\Applications\<name>）
Name           string   `json:"name"`           // 应用键名
AssociatedPath string   `json:"associatedPath"` // 提取并展开后的 exe 路径
Issue          string   `json:"issue"`          // 用户可见的原因说明
RelatedPaths   []string `json:"relatedPaths,omitempty"`
}

### internal/core/sysmaint/regresidue/regresidue.go
type DeleteResult struct {
OK        bool   `json:"ok"`
BackupReg string `json:"backupReg,omitempty"` // 备份 .reg 文件路径（恢复：双击导入）
Message   string `json:"message,omitempty"`
}

### internal/core/sysmaint/slim/slim.go
type Item struct {
ID          ItemID `json:"id"`
Name        string `json:"name"`
Description string `json:"description"`
Warning     string `json:"warning"`
SizeBytes   int64  `json:"sizeBytes,omitempty"`
StatusText  string `json:"statusText"`
// Guide 是官方命令原文（measure_only 语义：只复制不执行）。
Guide string `json:"guide"`
// Analyzing 为 true 表示后台分析中（仅 winsxs）；结果经事件推送。
Analyzing bool `json:"analyzing"`
// VHDs 是发现的虚拟磁盘清单（wsl2vhdx 条目，其余条目为空）。
VHDs []VHDDisk `json:"vhds,omitempty"`
}

### internal/core/sysmaint/slim/slim.go
type VHDDisk struct {
Path      string `json:"path"`
SizeBytes int64  `json:"sizeBytes"`
}

### internal/core/sysmaint/slim/slim.go
type WinSxSResult struct {
AnalyzedAt time.Time `json:"analyzedAt"`
StatusText string    `json:"statusText"`
SizeBytes  int64     `json:"sizeBytes,omitempty"`
OK         bool      `json:"ok"`
}

### internal/core/sysmaint/startup/ai_analysis.go
type StartupAnalysisData struct {
TotalCount      int                  `json:"totalCount"`
EnabledCount    int                  `json:"enabledCount"`
DisabledCount   int                  `json:"disabledCount"`
UnknownCount    int                  `json:"unknownCount"`
UserItems       []StartupItemDetail  `json:"userItems"`
SystemItems     []StartupItemDetail  `json:"systemItems"`
HighImpactItems []HighImpactItem     `json:"highImpactItems"`
Recommendations []StartupRecommendation `json:"recommendations"`
}

### internal/core/sysmaint/startup/ai_analysis.go
type StartupItemDetail struct {
Name        string    `json:"name"`
Path        string    `json:"path"`
Enabled     bool      `json:"enabled"`
Source      Source    `json:"source"`
ImpactScore int       `json:"impactScore"` // 1-100分，影响程度
LastUsed    time.Time `json:"lastUsed,omitempty"`
Description string    `json:"description,omitempty"`
}

### internal/core/sysmaint/startup/ai_analysis.go
type HighImpactItem struct {
Name        string `json:"name"`
ImpactScore int    `json:"impactScore"`
Reason      string `json:"reason"`
Action      string `json:"action"` // disable/keep/monitor
}

### internal/core/sysmaint/startup/ai_analysis.go
type StartupRecommendation struct {
Title       string `json:"title"`
Description string `json:"description"`
Priority    int    `json:"priority"` // 1-5，1为最高优先级
Action      string `json:"action"`   // disable/enable/monitor
Confidence  int    `json:"confidence"` // 1-100，置信度
}

### internal/core/sysmaint/startup/startup.go
type Item struct {
Label       string `json:"label"`                 // launchd label / Run 值名
Path        string `json:"path"`                  // plist 路径 / 注册表值位置
Program     string `json:"program"`               // Program / ProgramArguments[0] / Run 命令
RunAtLoad   bool   `json:"runAtLoad"`             // 登录即运行
Loaded      bool   `json:"loaded"`                // 当前已加载（launchctl list 命中）
Disabled    bool   `json:"disabled"`              // 在 disabled db 中
Source      Source `json:"source"`                // user / system
CanToggle   bool   `json:"canToggle"`             // 是否允许禁用/启用（user 且非系统程序）
Unknown     bool   `json:"unknown"`               // launchctl 状态不可得（fail-closed，锁定操作）
AppleSystem bool   `json:"appleSystem,omitempty"` // com.apple.* / 系统路径程序
IconDataURL string `json:"iconDataUrl,omitempty"` // 程序图标，读取失败时为空
Arguments   string `json:"arguments,omitempty"`   // 启动参数（不含程序本身）
Kind        string `json:"kind"`                  // 后台服务 / 登录项 / 启动文件夹
}

### internal/core/sysmaint/startup/startup.go
type ToggleResult struct {
Outcome ToggleOutcome
Message string
}

### internal/core/sysmaint/startup/startup_darwin.go
type macScanner struct{}

### internal/core/sysmaint/startup/startup_windows.go
type regValue struct {
name    string
command string
}

### internal/core/sysmaint/uninstall/ai_analysis.go
type AppAnalysisData struct {
TotalApps      int                `json:"totalApps"`
LargeApps      []AppDetail        `json:"largeApps"`      // 占用空间大的应用
UnusedApps     []AppDetail        `json:"unusedApps"`     // 长期未使用的应用
DuplicateApps  []DuplicateApp     `json:"duplicateApps"`  // 重复应用
Recommendations []AppRecommendation `json:"recommendations"`
Metrics        map[string]any     `json:"metrics"`
}

### internal/core/sysmaint/uninstall/ai_analysis.go
type AppDetail struct {
Name        string    `json:"name"`
BundleID    string    `json:"bundleId"`
SizeGB      float64   `json:"sizeGB"`
LastUsed    time.Time `json:"lastUsed,omitempty"`
DaysSinceUsed int     `json:"daysSinceUsed"`
Category    string    `json:"category"`
Description string    `json:"description,omitempty"`
}

### internal/core/sysmaint/uninstall/ai_analysis.go
type DuplicateApp struct {
Name      string   `json:"name"`
Versions  []string `json:"versions"`
TotalSizeGB float64 `json:"totalSizeGB"`
RecommendedAction string `json:"recommendedAction"`
}

### internal/core/sysmaint/uninstall/ai_analysis.go
type AppRecommendation struct {
Title       string `json:"title"`
Description string `json:"description"`
Priority    int    `json:"priority"`    // 1-5，1为最高优先级
Action      string `json:"action"`       // uninstall/keep/review
AppName     string `json:"appName,omitempty"`
Confidence  int    `json:"confidence"`   // 1-100，置信度
ImpactScore int    `json:"impactScore"`  // 1-100，影响分数
}

### internal/core/sysmaint/uninstall/uninstall.go
type App struct {
Name          string `json:"name"`
Path          string `json:"path"` // .app 绝对路径
BundleID      string `json:"bundleId"`
Version       string `json:"version"`
InstalledAt   string `json:"installedAt,omitempty"`
LastUsedAt    string `json:"lastUsedAt,omitempty"`
SizeBytes     int64  `json:"sizeBytes,omitempty"`   // 惰性统计，清单阶段可空
IconDataURL   string `json:"iconDataUrl,omitempty"` // 受限尺寸的应用图标 Data URL
Running       bool   `json:"running"`               // 正在运行（卸载被拒绝）
RunningKnown  bool   `json:"runningKnown"`          // false 表示运行状态查询失败
MetadataError string `json:"metadataError,omitempty"`
// UninstallMode 描述该条目是否能由 CachePal 直接移入回收站。
// guide_only 仅展示系统官方卸载入口，禁止把安装目录当作可清理路径。
UninstallMode   string `json:"uninstallMode"`
InstallSource   string `json:"installSource,omitempty"`
Publisher       string `json:"publisher,omitempty"`
InstallLocation string `json:"installLocation,omitempty"`
// RegistryKey 是 Windows 注册表 Uninstall 子键名（PSChildName），
// 用于与 winget 的 PackageIdentifier 精确比对；其他平台为空。
RegistryKey string `json:"registryKey,omitempty"`
// UninstallCommand 是 Windows 注册表 UninstallString / QuietUninstallString 的原始命令。
// json:"-" 保证它不会下发到前端：卸载命令只能由后端按稳定扫描结果构造。
UninstallCommand string `json:"-"`
// Description 应用简介：由 ResolveDescription 计算得出
//（平台自带描述 → 人工中文库 → 软件信息库）。仅供展示，不参与卸载判定。
Description string `json:"description,omitempty"`
// PlistDescription 是应用自带（Info.plist 的 NSHumanReadableDescription）的原始文本。
// 与 Description 分开保存，让 ResolveDescription 能判断「平台是否真有描述」，
// 而不会把已解析过的结果误当成平台原文。
PlistDescription string `json:"plistDescription,omitempty"`
// DescriptionSource 标注 Description 的来源：plist / curated / upstream / empty。
DescriptionSource string `json:"descriptionSource,omitempty"`
// CatalogMatch 是命中的上游记录标识（cask token / winget 包 ID），空表示未命中。
CatalogMatch   string   `json:"catalogMatch,omitempty"`
UninstallGuide []string `json:"uninstallGuide,omitempty"`
CanUninstall   bool     `json:"canUninstall"`
}

### internal/core/sysmaint/uninstall/uninstall.go
type ScanReport struct {
Roots           []string `json:"roots"`
VisitedRoots    int      `json:"visitedRoots"`
Discovered      int      `json:"discovered"`
SkippedMetadata int      `json:"skippedMetadata"`
Errors          []string `json:"errors,omitempty"`
}

### internal/core/sysmaint/uninstall/uninstall.go
type Leftover struct {
Path       string `json:"path"`
Location   string `json:"location"` // 所在目录类别（Preferences/Caches/...）
Kind       string `json:"kind"`     // bundle（精确 bundle ID 匹配）| name（名称变体）| group（Group Containers）| catalog（上游声明）
Confidence string `json:"confidence"`
Reason     string `json:"reason"`
}

### internal/core/sysmaint/uninstall/uninstall_darwin.go
type bundleMetadataCacheEntry struct {
Size             int64  `json:"size"`
ModifiedNS       int64  `json:"modifiedNs"`
Name             string `json:"name"`
BundleID         string `json:"bundleId"`
Version          string `json:"version"`
PlistDescription string `json:"plistDescription,omitempty"`
}

### internal/core/sysstatus/machine_darwin.go
type machineReader struct {
reads int
clusters  []byte // 'P' / 'E' by logical CPU
prevTicks [][4]uint32
prevAt                      time.Time
diskOK                      bool
prevDiskRead, prevDiskWrite uint64
ifKinds    map[string]string // BSD name → "wifi", "ethernet", or "" for another kind
prevIf     map[string]ifBytes
store      uintptr // SCDynamicStore
primaryKey uintptr // its State:/Network/Global/IPv4 key
netKind    string
gpu uint32 // the IOAccelerator service
smc     uint32 // AppleSMC connection; 0 when it couldn't be opened
fans    int    // FNum; -1 unknown
smcKeys map[uint32]smcKeyInfo
hid, hidServices uintptr   // the IOHID client and its sensor array, which keeps the services below alive
dies             []uintptr // SoC die sensors
nand             uintptr   // the SSD's NAND sensor
rot              sensorRotation
primed           bool // readSome has read every die sensor once
displaySig string
}

### internal/core/sysstatus/machine_darwin.go
type ifBytes struct{ in, out uint64 }

### internal/core/sysstatus/machine_darwin.go
type smcParam struct {
Key      uint32
Vers     [6]byte
_        [2]byte
PLimit   [16]byte
DataSize uint32 // keyInfo.dataSize
DataType uint32 // keyInfo.dataType
DataAttr uint8  // keyInfo.dataAttributes
_        [3]byte
Result   uint8
Status   uint8
Data8    uint8 // the command
_        uint8
Data32   uint32
Bytes    [32]byte
}

### internal/core/sysstatus/machine_darwin.go
type smcKeyInfo struct{ size, typ uint32 }

### internal/core/sysstatus/machine_windows.go
type windowsSampler struct {
prevIn, prevOut uint64
prevAt          time.Time
ifIndex         uint32
ifKind          string
ready           bool
}

### internal/core/sysstatus/native_darwin.go
type machTimebaseInfo struct{ numer, denom uint32 }

### internal/core/sysstatus/native_darwin.go
type vmStats64 struct {
Free, Active, Inactive, Wire     uint32
ZeroFill, Reactivations          uint64
Pageins, Pageouts                uint64
Faults, CowFaults, Lookups, Hits uint64
Purges                           uint64
Purgeable, Speculative           uint32
Decompressions, Compressions     uint64
Swapins, Swapouts                uint64
CompressorPages, Throttled       uint32 // pages the compressor holds in physical memory
ExternalPages, InternalPages     uint32
TotalUncompressed                uint64 // uncompressed size of what sits in the compressor
Swapped                          uint64
}

### internal/core/sysstatus/native_darwin.go
type hostCPULoad struct {
Ticks [4]uint32 // user, system, idle, nice
}

### internal/core/sysstatus/sampler.go
type machineSampler interface {
Read(now time.Time) *MachineSample
Close()
}

### internal/core/sysstatus/sampler.go
type Sampler struct {
mu sync.Mutex
machine             machineSampler
info                MachineInfo // 静态机器信息（含 SSD）只在构造时读一次
prevBusy, prevTotal uint64
prevAt              time.Time
lastUsage           float64
battery        *BatteryStatus
batteryAt      time.Time
batteryReading bool
batteryCancel  context.CancelFunc
closed         bool
lastSample     *Sample
sampledAt      time.Time
}

### internal/core/sysstatus/status_windows.go
type windowsMemoryStatus struct {
Length, Load                                                                                         uint32
TotalPhys, AvailPhys, TotalPageFile, AvailPageFile, TotalVirtual, AvailVirtual, AvailExtendedVirtual uint64
}

### internal/core/sysstatus/status_windows.go
type windowsPerformanceInfo struct {
Size                                                                                uint32
CommitTotal, CommitLimit, CommitPeak, PhysicalTotal, PhysicalAvailable, SystemCache uintptr
KernelTotal, KernelPaged, KernelNonpaged, PageSize                                  uintptr
HandleCount, ProcessCount, ThreadCount                                              uint32
}

### internal/core/sysstatus/status_windows.go
type windowsPowerStatus struct {
ACLineStatus, BatteryFlag, BatteryLifePercent, SystemStatusFlag byte
BatteryLifeTime, BatteryFullLifeTime                            uint32
}

### internal/core/sysstatus/types.go
type MemoryStatus struct {
Total      uint64 `json:"total"`
Used       uint64 `json:"used"`
App        uint64 `json:"app"`
Wired      uint64 `json:"wired"`
Compressed uint64 `json:"compressed"`
Cached     uint64 `json:"cached"`
Pressure   uint64 `json:"pressure"` // 1 正常，2 警告，4 严重；未知按 1
SwapUsed   uint64 `json:"swapUsed"`
SwapTotal  uint64 `json:"swapTotal"`
}

### internal/core/sysstatus/types.go
type CPUStatus struct {
Usage  float64 `json:"usage"`
Load1  float64 `json:"load1"`
Load5  float64 `json:"load5"`
Load15 float64 `json:"load15"`
}

### internal/core/sysstatus/types.go
type BatteryStatus struct {
Percent      int     `json:"percent"`
Charging     bool    `json:"charging"`
Full         bool    `json:"full"`
Plugged      bool    `json:"plugged"`
Cycles       int     `json:"cycles"`
MaxCapacity  int     `json:"maxCapacity"`
Condition    string  `json:"condition"`
Temperature  float64 `json:"temperature"`
AdapterWatts int     `json:"adapterWatts"`
}

### internal/core/sysstatus/types.go
type DiskStat struct {
Total int64 `json:"total"`
Used  int64 `json:"used"`
Free  int64 `json:"free"`
}

### internal/core/sysstatus/types.go
type SSDInfo struct {
Model    string `json:"model"`
Capacity uint64 `json:"capacity"`
SMART    bool   `json:"smart"`
Warning  int    `json:"warning"`
TempC    int    `json:"tempC"`
Spare    int    `json:"spare"`
Used     int    `json:"used"`
Written  uint64 `json:"written"`
}

### internal/core/sysstatus/types.go
type DisplayInfo struct {
ID      uint32 `json:"id"`
Name    string `json:"name"`
Builtin bool   `json:"builtin"`
Width   int    `json:"width"`
Height  int    `json:"height"`
Hz      int    `json:"hz"`
}

### internal/core/sysstatus/types.go
type MachineInfo struct {
Model      string        `json:"model"`
ModelID    string        `json:"modelId"`
PerfCores  int           `json:"perfCores"`
EffCores   int           `json:"effCores"`
GPUCores   int           `json:"gpuCores"`
Displays   []DisplayInfo `json:"displays"`
DisplaySig string        `json:"displaySig"`
SSD        *SSDInfo      `json:"ssd"`
}

### internal/core/sysstatus/types.go
type MachineSample struct {
Thermal    int     `json:"thermal"`
ChipTemp   float64 `json:"chipTemp"`
FanCount   int     `json:"fanCount"`
Fans       []int   `json:"fans"`
Power      float64 `json:"power"`
PerfCPU    float64 `json:"perfCpu"`
EffCPU     float64 `json:"effCpu"`
GPU        float64 `json:"gpu"`
GPUMemory  uint64  `json:"gpuMemory"`
DiskRead   float64 `json:"diskRead"`
DiskWrite  float64 `json:"diskWrite"`
DiskTemp   float64 `json:"diskTemp"`
NetDown    float64 `json:"netDown"`
NetUp      float64 `json:"netUp"`
NetKind    string  `json:"netKind"`
DisplaySig string  `json:"displaySig"`
}

### internal/core/sysstatus/types.go
type Sample struct {
Memory    MemoryStatus   `json:"memory"`
CPU       CPUStatus      `json:"cpu"`
Disk      DiskStat       `json:"disk"`
Battery   *BatteryStatus `json:"battery"`
Machine   *MachineSample `json:"machine"`
Health    int            `json:"health"` // 0–100 的健康分，未知指标按满分处理；只读展示，不参与清理决策
UpdatedAt string         `json:"updatedAt"`
}

### internal/core/sysstatus/types.go
type sensorRotation struct {
latest []float64
next   int
}

### internal/core/sysstatus/types.go
type swapUsage struct {
Total, Avail, Used uint64
PageSize           uint32
Encrypted          bool
}

### internal/core/sysstatus/types.go
type powerScan struct {
charge, health, acPower, charger map[string]any
acOn                             bool
cycles                           int
}

### internal/core/trash/trash.go
type Trash interface {
// Move sends each path to the trash. It returns an Entry for every
// successfully moved path (OriginalPath + TrashedName, for undo) and
// per-path errors. One path failing does not abort the others.
Move(ctx context.Context, paths []string) (moved []Entry, err error)
// Name identifies the backend in a report (e.g. "macOS Trash").
Name() string
// Available reports whether the backend is currently usable. When false
// the caller must offer no operation rather than fall back to hard
// delete — see the "offer nothing rather than hard-delete" rule.
Available() bool
}

### internal/core/trash/trash.go
type Restorer interface {
Restore(ctx context.Context, entry Entry) error
}

### internal/core/trash/trash.go
type Entry struct {
OriginalPath string `json:"original"`
TrashedName  string `json:"trashed_name"`
Size         int64  `json:"size"`
MovedAt      string `json:"moved_at"`
}

### internal/core/trash/trash.go
type MoveError struct {
Reasons []string
}

### internal/core/trash/trash_darwin.go
type DarwinTrash struct{}

### internal/core/trash/trash_linux.go
type LinuxTrash struct{}

### internal/core/trash/trash_other.go
type OtherTrash struct{}

### internal/core/trash/trash_windows.go
type WindowsTrash struct{}

### internal/core/trash/trash_windows.go
type shFileOpW struct {
Hwnd   uintptr
Func   uint32
Flags  uint32
PFrom  *uint16
PTo    *uint16
FLAny  uint16
FAnyOp uint32
PName  *uint16
}

### internal/fakeroot/fakeroot.go
type File struct {
Path    string
Content string
}

### internal/mcp/auth.go
type grantAllowance struct {
Version       int      `json:"version"`
Enabled       bool     `json:"enabled"`
RuleAllowlist []string `json:"ruleAllowlist"` // 空 = 除敏感项外的全部规则
MaxBytes      int64    `json:"maxBytes"`      // 单次 clean 的体积上限；0 = 不额外限制
IssuedAt      string   `json:"issuedAt"`
ExpiresAt     string   `json:"expiresAt"` // 授权有效期，过期即失效
Nonce         string   `json:"nonce"`     // 与会话 nonce 匹配
Sig           string   `json:"sig"`       // HMAC-SHA256(规整后的字段)
}

### internal/mcp/auth.go
type grantFile struct {
Allowance grantAllowance `json:"allowance"`
Sig       string         `json:"sig"`
}

### internal/mcp/auth.go
type authorization struct {
once      sync.Once
allow     grantAllowance
ok        bool
reason    string
loadedAt  time.Time
cachedFor time.Duration
}

### internal/mcp/grant_ui.go
type GrantStatusDTO struct {
// Enabled 表示当前存在有效授权（签名正确、未过期、已启用）。
Enabled bool `json:"enabled"`
// Reason 在未授权时说明原因，可直接展示给用户。
Reason string `json:"reason"`
// RuleAllowlist 是用户限定可清理的规则；空表示全部非敏感规则。
RuleAllowlist []string `json:"ruleAllowlist"`
// MaxBytes 是单次清理的体积上限，0 表示不额外限制。
MaxBytes int64 `json:"maxBytes"`
// ExpiresAt 是授权过期时间（RFC3339）。
ExpiresAt string `json:"expiresAt"`
// Nonce 是会话绑定值；已授权时用于写入客户端配置。
Nonce string `json:"nonce,omitempty"`
}

### internal/mcp/grant_ui.go
type GrantOptions struct {
// RuleAllowlist 限定可清理的规则；空表示全部非敏感规则。
RuleAllowlist []string
// MaxBytes 是单次清理体积上限；0 表示不额外限制。
MaxBytes int64
// TTLHours 是授权有效期（小时）；<=0 时默认 24。
TTLHours int
}

### internal/mcp/plan.go
type planRecord struct {
items   map[string]planItem
created time.Time
expires time.Time
}

### internal/mcp/plan.go
type planStore struct {
mu sync.Mutex
m  map[string]planRecord
}

### internal/mcp/server.go
type Server struct {
in  io.Reader
out io.Writer
eng *coreengine.Engine
plans *planStore
// auth 是用户的删除授权快照（见 auth.go）。默认未授权时 cachepal_clean
// 整体拒绝，授权只能由 GUI 写入，agent 无法自行获得。
auth authorization
mu sync.Mutex // 串行化 stdout 写入，避免并发响应交错
}

### internal/mcp/server.go
type rpcRequest struct {
JSONRPC string          `json:"jsonrpc"`
ID      json.RawMessage `json:"id,omitempty"`
Method  string          `json:"method"`
Params  json.RawMessage `json:"params,omitempty"`
}

### internal/mcp/server.go
type rpcError struct {
Code    int    `json:"code"`
Message string `json:"message"`
Data    any    `json:"data,omitempty"`
}

### internal/mcp/server.go
type rpcResponse struct {
JSONRPC string          `json:"jsonrpc"`
ID      json.RawMessage `json:"id"`
Result  json.RawMessage `json:"result,omitempty"`
Error   *rpcError       `json:"error,omitempty"`
}

### internal/mcp/server.go
type content struct {
Type string `json:"type"`
Text string `json:"text"`
}

### internal/mcp/server.go
type toolResult struct {
Content           []content `json:"content"`
StructuredContent any       `json:"structuredContent,omitempty"`
IsError           bool      `json:"isError,omitempty"`
}

### internal/mcp/tools.go
type toolDef struct {
Name        string         `json:"name"`
Title       string         `json:"title,omitempty"`
Description string         `json:"description"`
InputSchema map[string]any `json:"inputSchema"`
Annotations map[string]any `json:"annotations,omitempty"`
}

### internal/mcp/tools.go
type candidateView struct {
RuleID        string   `json:"ruleId"`
Name          string   `json:"name"`
Risk          string   `json:"risk"`
Kind          string   `json:"kind"`
Category      string   `json:"category,omitempty"`
Vendor        string   `json:"vendor,omitempty"`
SizeBytes     int64    `json:"sizeBytes"`
ItemCount     int      `json:"itemCount"`
Regenerable   bool     `json:"regenerable"`
Impact        string   `json:"impact,omitempty"`
ImpactWarning string   `json:"impactWarning,omitempty"`
Selectable    bool     `json:"selectable"`
Selected      bool     `json:"selected"`
PathCount     int      `json:"pathCount"`
Paths         []string `json:"paths"`
}

### internal/mcp/tools.go
type riskAgg struct {
Count int   `json:"count"`
Bytes int64 `json:"bytes"`
}

### internal/mcp/tools.go
type scanOut struct {
ScannedAt          string             `json:"scannedAt"`
Scope              []string           `json:"scope"`
ScopeNote          string             `json:"scopeNote,omitempty"`
TotalAllBytes      int64              `json:"totalAllBytes"`
TotalSelectedBytes int64              `json:"totalSelectedBytes"`
CandidateCount     int                `json:"candidateCount"`
Returned           int                `json:"returned"`
Truncated          bool               `json:"truncated"`
ByRisk             map[string]riskAgg `json:"byRisk"`
Candidates         []candidateView    `json:"candidates"`
Skipped            map[string]int     `json:"skipped,omitempty"`
Hint               string             `json:"hint,omitempty"`
}

### internal/mcp/tools.go
type planItem struct {
RuleID      string   `json:"ruleId"`
Name        string   `json:"name"`
Risk        string   `json:"risk"`
Verdict     string   `json:"verdict"`
SizeBytes   int64    `json:"sizeBytes"`
ItemCount   int      `json:"itemCount"`
Regenerable bool     `json:"regenerable"`
Paths       []string `json:"paths,omitempty"`
Reason      string   `json:"reason,omitempty"`
}

### internal/mcp/tools.go
type planOut struct {
ScannedAt     string     `json:"scannedAt"`
Scope         []string   `json:"scope"`
PlanToken     string     `json:"planToken,omitempty"`
ExpiresInSec  int        `json:"expiresInSeconds,omitempty"`
GoalGB        float64    `json:"goalGB,omitempty"`
GoalMet       bool       `json:"goalMet"`
SelectedBytes int64      `json:"selectedBytes"`
SelectedCount int        `json:"selectedCount"`
Items         []planItem `json:"items"`
Excluded      []planItem `json:"excluded,omitempty"`
NextStep      string     `json:"nextStep"`
}

### internal/mcp/tools.go
type explainOut struct {
RuleID          string   `json:"ruleId"`
Name            string   `json:"name"`
Risk            string   `json:"risk"`
RiskMeaning     string   `json:"riskMeaning"`
Kind            string   `json:"kind"`
Category        string   `json:"category"`
Regenerable     bool     `json:"regenerable"`
Impact          string   `json:"impact,omitempty"`
ImpactWarning   string   `json:"impactWarning,omitempty"`
RebuildCost     string   `json:"rebuildCost,omitempty"`
RebuildCostNote string   `json:"rebuildCostNote,omitempty"`
RequiresNetwork bool     `json:"requiresNetwork"`
Shared          bool     `json:"shared"`
AffectsLogin    bool     `json:"affectsLoginState"`
PostCleanHint   string   `json:"postCleanHint,omitempty"`
Paths           []string `json:"pathPatterns,omitempty"`
Command         []string `json:"command,omitempty"`
Guide           []string `json:"guide,omitempty"`
NoPathDelete    bool     `json:"noPathDelete"`
Verdict         string   `json:"verdict"`
VerdictReason   string   `json:"verdictReason"`
}

### internal/mcp/tools.go
type cleanItemOut struct {
RuleID     string       `json:"ruleId"`
Action     string       `json:"action"`
FreedBytes int64        `json:"freedBytes"`
Paths      []string     `json:"paths,omitempty"`
Skipped    []clean.Skip `json:"skipped,omitempty"`
Error      string       `json:"error,omitempty"`
}

### internal/mcp/tools.go
type cleanOut struct {
DryRun     bool           `json:"dryRun"`
Scope      []string       `json:"scope,omitempty"`
RuleIDs    []string       `json:"ruleIds"`
Missing    []string       `json:"missing,omitempty"`
TotalBytes int64          `json:"totalBytes"`
Reclaimed  int64          `json:"reclaimed"`
Items      []cleanItemOut `json:"items"`
UndoHint   string         `json:"undoHint,omitempty"`
Note       string         `json:"note,omitempty"`
}

### internal/mcp/tools.go
type ruleView struct {
RuleID      string `json:"ruleId"`
Name        string `json:"name"`
Risk        string `json:"risk"`
Kind        string `json:"kind"`
Category    string `json:"category"`
Regenerable bool   `json:"regenerable"`
Impact      string `json:"impact,omitempty"`
}

### internal/mcp/tools.go
type rulesOut struct {
Total  int            `json:"total"`
Counts map[string]int `json:"countsByRisk"`
Rules  []ruleView     `json:"rules"`
}

### internal/mcp/tools.go
type historyScan struct {
StartedAt        string `json:"startedAt"`
DurationMs       int64  `json:"durationMs"`
SourceCount      int    `json:"sourceCount"`
ItemCount        int    `json:"itemCount"`
ReclaimableBytes int64  `json:"reclaimableBytes"`
}

### internal/mcp/tools.go
type historyPending struct {
TaskID         string `json:"taskId"`
StartedAt      string `json:"startedAt"`
Method         string `json:"method"`
MovedCount     int    `json:"movedCount"`
UncertainCount int    `json:"uncertainCount"`
TotalCount     int    `json:"totalCount"`
}

### internal/mcp/tools.go
type historyOut struct {
Scans   []historyScan    `json:"scans"`
Pending []historyPending `json:"pending"`
Note    string           `json:"note,omitempty"`
}

### internal/policy/policy.go
type Skip struct {
RuleID string
Reason string
}

### internal/policy/policy.go
type Budget struct {
MaxItems     int
MaxBytes     int64
MaxSensitive int
}

### internal/policy/policy.go
type Authorizer struct {
safety  *safety.Policy
granted map[Capability]bool
budget  Budget
// ref is optional. When set, a Consumer hit blocks deletion of that item.
ref *refcheck.Checker
mu            sync.Mutex
usedItems     int
usedBytes     int64
usedSensitive int
}

### internal/services/ai_usage.go
type AIUsageService struct {
Settings *SettingsService
}

### internal/services/ai_usage.go
type AIUsageModelDTO struct {
Model       string  `json:"model"`
Input       int64   `json:"input"`
Output      int64   `json:"output"`
CacheRead   int64   `json:"cacheRead"`
CacheWrite  int64   `json:"cacheWrite"`
TotalTokens int64   `json:"totalTokens"`
Priced      bool    `json:"priced"`
Cost        float64 `json:"cost"`
}

### internal/services/ai_usage.go
type AIUsageAgentDTO struct {
Key            string            `json:"key"`
Name           string            `json:"name"`
Input          int64             `json:"input"`
Output         int64             `json:"output"`
CacheRead      int64             `json:"cacheRead"`
CacheWrite     int64             `json:"cacheWrite"`
TotalTokens    int64             `json:"totalTokens"`
EstimatedCost  float64           `json:"estimatedCost"`
UnpricedTokens int64             `json:"unpricedTokens"`
Models         []AIUsageModelDTO `json:"models"`
}

### internal/services/ai_usage.go
type AIUsageDTO struct {
ScannedAt      string            `json:"scannedAt"`
Currency       string            `json:"currency"`
Input          int64             `json:"input"`
Output         int64             `json:"output"`
CacheRead      int64             `json:"cacheRead"`
CacheWrite     int64             `json:"cacheWrite"`
TotalTokens    int64             `json:"totalTokens"`
EstimatedCost  float64           `json:"estimatedCost"`
UnpricedTokens int64             `json:"unpricedTokens"`
UnpricedModels []string          `json:"unpricedModels"`
ObservedModels []string          `json:"observedModels"`
Agents         []AIUsageAgentDTO `json:"agents"`
Models         []AIUsageModelDTO `json:"models"`
// BudgetUSD 是设置里的 30 天预算上限；0 表示未设置。
BudgetUSD  float64 `json:"budgetUSD"`
PeriodDays int     `json:"periodDays"`
Note       string  `json:"note"`
}

### internal/services/ai_usage.go
type AIAssetToolDTO struct {
Key         string `json:"key"`
Name        string `json:"name"`
Desc        string `json:"desc"`
Icon        string `json:"icon"`
Logo        string `json:"logo,omitempty"`
HomePath    string `json:"homePath"`
TotalBytes  int64  `json:"totalBytes"`
TargetCount int    `json:"targetCount"`
}

### internal/services/ai_usage.go
type AIAssetModelDTO struct {
Runtime   string `json:"runtime"`
Name      string `json:"name"`
Path      string `json:"path"`
SizeBytes int64  `json:"sizeBytes"`
FileCount int    `json:"fileCount"`
Modified  string `json:"modified,omitempty"`
}

### internal/services/ai_usage.go
type AIAssetsDTO struct {
ScannedAt  string            `json:"scannedAt"`
Tools      []AIAssetToolDTO  `json:"tools"`
Models     []AIAssetModelDTO `json:"models"`
ModelBytes int64             `json:"modelBytes"`
Note       string            `json:"note"`
}

### internal/services/aiagents.go
type AIAgentsService struct {
ctx context.Context
mu       sync.Mutex
executor clean.Executor
// lastScans 缓存最近一次扫描（按 agentKey），Trash 按勾选路径回查。
lastScans map[string]aiagent.AgentScan
// byPath 勾选路径 → 条目（跨 agent 汇总的回查索引）。
byPath map[string]aiagent.Item
// identities 保存最近一次扫描时每个条目的路径身份快照。
identities map[string][]identity.FileIdentity
// taskRuns 记录每次清理的 clean.Result，供 Undo 精确还原一次运行。
taskRuns map[string][]clean.Result
}

### internal/services/aiagents.go
type AgentItemDTO struct {
AgentKey  string   `json:"agentKey"`
TargetID  string   `json:"targetID"`
Name      string   `json:"name"`
Desc      string   `json:"desc"`
Risk      string   `json:"risk"`
Path      string   `json:"path"`
Paths     []string `json:"paths"`
SizeBytes int64    `json:"sizeBytes"`
FileCount int      `json:"fileCount"`
}

### internal/services/aiagents.go
type AgentScanDTO struct {
Key        string         `json:"key"`
Name       string         `json:"name"`
Desc       string         `json:"desc"`
Icon       string         `json:"icon"`
Logo       string         `json:"logo,omitempty"`
Installed  bool           `json:"installed"`
HomePath   string         `json:"homePath"`
Items      []AgentItemDTO `json:"items"`
TotalBytes int64          `json:"totalBytes"`
ScannedAt  string         `json:"scannedAt"`
}

### internal/services/aiagents.go
type AIAgentsListDTO struct {
Agents     []AgentScanDTO `json:"agents"`
ScannedAt  string         `json:"scannedAt"`
TotalBytes int64          `json:"totalBytes"`
}

### internal/services/aiagents.go
type AgentTrashResultDTO struct {
TaskID       string              `json:"taskID"`
DeletedCount int                 `json:"deletedCount"`
SkippedCount int                 `json:"skippedCount"`
FailedCount  int                 `json:"failedCount"`
Reclaimed    int64               `json:"reclaimed"`
Undoable     bool                `json:"undoable"`
Items        []AgentTrashItemDTO `json:"items"`
}

### internal/services/aiagents.go
type AgentTrashItemDTO struct {
Path   string `json:"path"`
Name   string `json:"name"`
Status string `json:"status"`
Note   string `json:"note,omitempty"`
}

### internal/services/aiexplain_service.go
type AiExplainDeltaDTO struct {
RequestID string `json:"requestId"`
Kind      string `json:"kind"` // "text" | "reasoning"
Text      string `json:"text"`
}

### internal/services/aiexplain_service.go
type AiExplainDoneDTO struct {
RequestID        string               `json:"requestId"`
Status           string               `json:"status"` // ok | cancelled | timeout | connection | quota | invalid_response | empty_response | not_configured | unknown
Err              string               `json:"err"`
Explanation      *explain.Explanation `json:"explanation,omitempty"`
PromptTokens     *int64               `json:"promptTokens,omitempty"`
CompletionTokens *int64               `json:"completionTokens,omitempty"`
}

### internal/services/aiexplain_service.go
type AiItemRequestDTO struct {
Name              string `json:"name"`
Kind              string `json:"kind"`
Risk              string `json:"risk"`
Category          string `json:"category"`
SizeMB            int64  `json:"sizeMB"`
ItemCount         int    `json:"itemCount"`
Impact            string `json:"impact"`
AgeDays           int64  `json:"ageDays"`
RebuildCost       string `json:"rebuildCost,omitempty"`
RebuildCostNote   string `json:"rebuildCostNote,omitempty"`
RequiresNetwork   bool   `json:"requiresNetwork,omitempty"`
Shared            bool   `json:"shared,omitempty"`
AffectsLoginState bool   `json:"affectsLoginState,omitempty"`
PostCleanHint     string `json:"postCleanHint,omitempty"`
}

### internal/services/aiexplain_service.go
type AiExplainService struct {
settings *SettingsService
ctx      context.Context
mu      sync.Mutex
cancels map[string]context.CancelFunc
}

### internal/services/aiexplain_service.go
type SystemAnalysisRequestDTO struct {
AnalysisType string `json:"analysisType"`
Context      string `json:"context"`
}

### internal/services/aiexplain_service.go
type SystemAnalysisResultDTO struct {
RequestID   string                     `json:"requestId"`
Analysis    string                     `json:"analysis"`
Suggestions []SystemSuggestionDTO      `json:"suggestions"`
Metrics     map[string]interface{}     `json:"metrics"`
}

### internal/services/aiexplain_service.go
type SystemSuggestionDTO struct {
Title       string `json:"title"`
Description string `json:"description"`
Action      string `json:"action"`
Target      string `json:"target"`
Confidence  int    `json:"confidence"`
}

### internal/services/appcatalog_service.go
type catalogListEntry struct {
Version string `json:"version"`
URL     string `json:"url"`
SHA256  string `json:"sha256"`
Size    int64  `json:"size,omitempty"`
BuiltAt string `json:"builtAt,omitempty"`
}

### internal/services/appcatalog_service.go
type catalogList struct {
// Current 指向当前应使用的数据包。
Current *catalogListEntry `json:"current,omitempty"`
// Packs 是可选的多版本列表（取第一个作为 current 的兜底）。
Packs []catalogListEntry `json:"packs,omitempty"`
}

### internal/services/appcatalog_service.go
type AppCatalogInfoDTO struct {
// Source 为 builtin 或 remote。
Source string `json:"source"`
// BuiltAt 是数据生成时间。
BuiltAt string `json:"builtAt"`
// Casks / Winget / ZapPaths 是数据规模。
Casks    int `json:"casks"`
Winget   int `json:"winget"`
ZapPaths int `json:"zapPaths"`
// SHA256 是当前远程包的校验值（内置库为空）。
SHA256 string `json:"sha256,omitempty"`
// FetchedAt 是远程包下载时间。
FetchedAt string `json:"fetchedAt,omitempty"`
// Feed 是当前使用的数据源地址。
Feed string `json:"feed"`
// Sources 是数据来源与许可证署名。
Sources []appcatalog.Source `json:"sources"`
}

### internal/services/appcatalog_service.go
type AppCatalogService struct {
Settings *SettingsService
httpDo   func(*http.Client, *http.Request) (*http.Response, error)
}

### internal/services/appupdates.go
type AppUpdateDTO struct {
ID       string `json:"id"`       // 应用安装路径
Source   string `json:"source"`   // mas | brew | sparkle | electron | ""
Current  string `json:"current"`  // 已安装版本
Latest   string `json:"latest"`   // 来源最新版本
State    string `json:"state"`    // update | current | unknown | error
Reason   string `json:"reason"`   // no-source | uncomparable | bad-url | network | ...
NotesURL string `json:"notesUrl"` // 发行说明（仅 https）
Action   string `json:"action"`   // brew | open-store | open-app | ""
}

### internal/services/appupdates.go
type AppUpgradeResultDTO struct {
ID      string `json:"id"`
Done    bool   `json:"done"`
Version string `json:"version"`
Code    string `json:"code"` // in-use | brew-failed | open-failed | not-checked | busy | unsupported | ""
Detail  string `json:"detail"`
Command string `json:"command"` // brew 失败时供用户手动执行的命令
}

### internal/services/appupdates.go
type AppUpdateProgressDTO struct {
TaskID  string `json:"taskId"`
Phase   string `json:"phase"` // scanning | checking | done | cancelled | error
Done    int    `json:"done"`
Total   int    `json:"total"`
Current string `json:"current"`
Error   string `json:"error,omitempty"`
}

### internal/services/appupdates.go
type AppUpdateItemDTO struct {
Progress AppUpdateProgressDTO `json:"progress"`
Update   AppUpdateDTO         `json:"update"`
}

### internal/services/appupdates.go
type AppUpdateDoneDTO struct {
Progress AppUpdateProgressDTO `json:"progress"`
Updates  []AppUpdateDTO       `json:"updates"`
Error    string               `json:"error,omitempty"`
}

### internal/services/appupdates.go
type appUpdateAction struct {
kind     string // brew | open-store | open-app
token    string
path     string
url      string
latest   string
revision uint64
}

### internal/services/appupdates.go
type AppUpdatesService struct {
ctx      context.Context
Settings *SettingsService
mu         sync.Mutex
scanCancel context.CancelFunc
scanTaskID string
last       []AppUpdateDTO
}

### internal/services/appupdates_darwin.go
type auAppcastEnclosure struct {
Version string `xml:"http://www.andymatuschak.org/xml-namespaces/sparkle version,attr"`
Short   string `xml:"http://www.andymatuschak.org/xml-namespaces/sparkle shortVersionString,attr"`
}

### internal/services/appupdates_darwin.go
type auAppcastItem struct {
Version   string               `xml:"http://www.andymatuschak.org/xml-namespaces/sparkle version"`
Short     string               `xml:"http://www.andymatuschak.org/xml-namespaces/sparkle shortVersionString"`
MinOS     string               `xml:"http://www.andymatuschak.org/xml-namespaces/sparkle minimumSystemVersion"`
Channel   string               `xml:"http://www.andymatuschak.org/xml-namespaces/sparkle channel"`
Notes     string               `xml:"http://www.andymatuschak.org/xml-namespaces/sparkle releaseNotesLink"`
FullNotes string               `xml:"http://www.andymatuschak.org/xml-namespaces/sparkle fullReleaseNotesLink"`
Enclosure []auAppcastEnclosure `xml:"enclosure"`
}

### internal/services/appupdates_darwin.go
type auBrewCask struct {
token, version string
apps           []string
}

### internal/services/appupdates_darwin.go
type auAppBundle struct {
id, path, bundleID string
short, build       string
feed               string
name, exec         string
mas                bool
electron           map[string]string
}

### internal/services/appupdates_darwin.go
type auSources struct {
brew      func(context.Context) []auBrewCask
fetch     func(context.Context, string) ([]byte, error)
region    string
osVersion string
}

### internal/services/appupdates_darwin.go
type auPendingAction struct {
id         string
generation uint64
action     appUpdateAction
}

### internal/services/backup_ledger.go
type BackupEntry struct {
Path      string `json:"path"`
Backend   string `json:"backend"`
Location  string `json:"location"`
CheckedAt string `json:"checkedAt"`
}

### internal/services/backup_ledger.go
type backupLedger struct {
Entries []BackupEntry `json:"entries"`
}

### internal/services/catalog_signing.go
type catalogSigner interface {
// Verify 校验断言内容与签名；签名为 nil 时由实现决定是否必须存在。
Verify(assertion []byte, sig *RuleCatalogSignature) error
// Enforced 表示当前构建是否强制要求签名存在。
Enforced() bool
}

### internal/services/catalog_signing.go
type ed25519Signer struct {
pub      ed25519.PublicKey
enforced bool
}

### internal/services/catalog_signing.go
type invalidSigner struct{ problem string }

### internal/services/clean_journal.go
type PendingCleanDTO struct {
TaskID         string `json:"taskId"`
StartedAt      string `json:"startedAt"`
MovedCount     int    `json:"movedCount"`
UncertainCount int    `json:"uncertainCount"`
TotalCount     int    `json:"totalCount"`
}

### internal/services/clean_journal.go
type RecoverResultDTO struct {
Restored       int `json:"restored"`
Missing        int `json:"missing"`
Failed         int `json:"failed"`
UncertainCount int `json:"uncertainCount"`
}

### internal/services/clean_snapshot.go
type CleanSnapshotEntryDTO struct {
RuleID       string `json:"ruleId,omitempty"`
OriginalPath string `json:"originalPath"`
TrashedName  string `json:"trashedName,omitempty"`
SizeBytes    int64  `json:"sizeBytes"`
MovedAt      string `json:"movedAt,omitempty"`
}

### internal/services/clean_snapshot.go
type cleanSnapshotRecord struct {
TaskID    string         `json:"taskId"`
CreatedAt string         `json:"createdAt"`
Items     []clean.Result `json:"items"`
}

### internal/services/cleanworkbench.go
type CleanWorkbenchEntryDTO struct {
Key        string `json:"key"`
Group      string `json:"group"` // cache | installer | residue | startup
Name       string `json:"name"`
Detail     string `json:"detail"`
SizeBytes  int64  `json:"sizeBytes"`
Selectable bool   `json:"selectable"`
Default    bool   `json:"default"`
Target     string `json:"target"`
}

### internal/services/cleanworkbench.go
type CleanWorkbenchGroupDTO struct {
ID     string `json:"id"`
Name   string `json:"name"`
Total  int64  `json:"total"`
Count  int    `json:"count"`
Target string `json:"target,omitempty"` // 专门入口的 view name；空表示本页内可勾选清理
}

### internal/services/cleanworkbench.go
type CleanWorkbenchDTO struct {
Groups    []CleanWorkbenchGroupDTO `json:"groups"`
Entries   []CleanWorkbenchEntryDTO `json:"entries"`
ScannedAt string                   `json:"scannedAt"`
Errors    []string                 `json:"errors,omitempty"`
}

### internal/services/cleanworkbench.go
type CleanWorkbenchCleanDTO struct {
TaskID       string                  `json:"taskId"`
DeletedCount int                     `json:"deletedCount"`
Reclaimed    int64                   `json:"reclaimed"`
UndoTasks    []string                `json:"undoTasks"`
Items        []CleanWorkbenchItemDTO `json:"items"`
}

### internal/services/cleanworkbench.go
type CleanWorkbenchItemDTO struct {
Key    string `json:"key"`
Name   string `json:"name"`
Status string `json:"status"`
Note   string `json:"note,omitempty"`
}

### internal/services/cleanworkbench.go
type CleanWorkbenchService struct {
Task      *TaskService
Installer *InstallerService
}

### internal/services/customcleanup.go
type CustomCleanupRuleDTO struct {
SchemaVersion          int      `json:"schemaVersion"`
ID                     string   `json:"id"`
Name                   string   `json:"name"`
Roots                  []string `json:"roots"`
NamePatterns           []string `json:"namePatterns"`
MinimumMB              float64  `json:"minimumMB"`
MaximumMB              float64  `json:"maximumMB"`
ModifiedMode           string   `json:"modifiedMode"`
ModifiedDays           int      `json:"modifiedDays"`
Recursive              bool     `json:"recursive"`
RemoveEmptyDirectories bool     `json:"removeEmptyDirectories"`
SameFilesystem         bool     `json:"sameFilesystem"`
}

### internal/services/customcleanup.go
type CustomCleanupPreferencesDTO struct {
SchemaVersion        int                    `json:"schemaVersion"`
IncludeStandardRules bool                   `json:"includeStandardRules"`
Rules                []CustomCleanupRuleDTO `json:"rules"`
}

### internal/services/customcleanup.go
type CustomScanPrepareDTO struct {
ScanID        string   `json:"scanId"`
FileCount     int      `json:"fileCount"`
BytesCount    int64    `json:"bytesCount"`
EmptyDirCount int      `json:"emptyDirCount"`
MissingRoots  int      `json:"missingRoots"`
Truncated     bool     `json:"truncated"`
Roots         []string `json:"roots"`
RuleNames     []string `json:"ruleNames"`
}

### internal/services/customcleanup.go
type customCleanupSession struct {
scanID          string
preferences     customcleanup.Preferences
result          customcleanup.ScanResult
includeStandard bool
}

### internal/services/customcleanup.go
type CustomCleanupService struct {
ctx  context.Context
path string
mu       sync.Mutex
sessions map[string]*customCleanupSession
order    []string
}

### internal/services/diskanalysis.go
type DiskVolumeDTO struct {
Name           string `json:"name"`
MountPoint     string `json:"mountPoint"`
TotalBytes     uint64 `json:"totalBytes"`
AvailableBytes uint64 `json:"availableBytes"`
UsedBytes      uint64 `json:"usedBytes"`
}

### internal/services/diskanalysis.go
type DiskVolumeListDTO struct {
Denied  bool            `json:"denied"`
Volumes []DiskVolumeDTO `json:"volumes"`
}

### internal/services/diskanalysis.go
type DiskFoldersDTO struct {
Denied  bool     `json:"denied"`
Home    string   `json:"home"`
Folders []string `json:"folders"`
Recent  []string `json:"recent"`
}

### internal/services/diskanalysis.go
type DiskCoverageDTO struct {
PermissionDenied int64 `json:"permissionDenied"`
ReadErrors       int64 `json:"readErrors"`
LinkOrMount      int64 `json:"linkOrMount"`
}

### internal/services/diskanalysis.go
type DiskScanDoneDTO struct {
TaskID          string          `json:"taskId"`
ScanID          string          `json:"scanId"`
Root            string          `json:"root"`
Cancelled       bool            `json:"cancelled"`
Error           string          `json:"error,omitempty"`
TotalBytes      int64           `json:"totalBytes"`
TotalEntryCount int64           `json:"totalEntryCount"`
SkippedCount    int64           `json:"skippedCount"`
Coverage        DiskCoverageDTO `json:"coverage"`
}

### internal/services/diskanalysis.go
type DiskEntryDTO struct {
Name       string `json:"name"`
Path       string `json:"path"`
Bytes      int64  `json:"bytes"`
FileCount  int64  `json:"fileCount"`
IsDir      bool   `json:"isDir"`
ModifiedAt int64  `json:"modifiedAt"`
}

### internal/services/diskanalysis.go
type DiskDirNodeDTO struct {
Name      string           `json:"name"`
Path      string           `json:"path"`
Bytes     int64            `json:"bytes"`
FileCount int64            `json:"fileCount"`
Children  []DiskDirNodeDTO `json:"children"`
}

### internal/services/diskanalysis.go
type DiskAnalysisResultDTO struct {
Denied          bool            `json:"denied"`
Error           string          `json:"error,omitempty"`
ScanID          string          `json:"scanId"`
Root            string          `json:"root"`
ScannedAt       string          `json:"scannedAt"`
TotalBytes      int64           `json:"totalBytes"`
TotalEntryCount int64           `json:"totalEntryCount"`
SkippedCount    int64           `json:"skippedCount"`
Coverage        DiskCoverageDTO `json:"coverage"`
Entries         []DiskEntryDTO  `json:"entries"`
RemainderCount  int             `json:"remainderCount"`
Hierarchy       *DiskDirNodeDTO `json:"directoryHierarchy"`
}

### internal/services/diskanalysis.go
type DiskShallowDTO struct {
Denied     bool            `json:"denied"`
Root       string          `json:"root"`
Mode       string          `json:"mode"`
ScannedAt  string          `json:"scannedAt"`
Entries    []DiskEntryDTO  `json:"entries"`
TotalBytes int64           `json:"totalBytes"`
QuickPath  bool            `json:"quickPath"`
Coverage   DiskCoverageDTO `json:"coverage"`
}

### internal/services/diskanalysis.go
type DiskRemainderPageDTO struct {
Denied  bool           `json:"denied"`
Error   string         `json:"error,omitempty"`
Entries []DiskEntryDTO `json:"entries"`
Total   int            `json:"total"`
}

### internal/services/diskanalysis.go
type DiskSnapshotMetaDTO struct {
ID              string `json:"id"`
Root            string `json:"root"`
ScannedAt       string `json:"scannedAt"`
TotalBytes      int64  `json:"totalBytes"`
TotalEntryCount int64  `json:"totalEntryCount"`
Truncated       bool   `json:"truncated"`
}

### internal/services/diskanalysis.go
type DiskSnapshotListDTO struct {
Denied    bool                  `json:"denied"`
Root      string                `json:"root"`
Error     string                `json:"error,omitempty"`
Snapshots []DiskSnapshotMetaDTO `json:"snapshots"`
}

### internal/services/diskanalysis.go
type DiskDirDeltaDTO struct {
Path       string `json:"path"`
BytesA     int64  `json:"bytesA"`
BytesB     int64  `json:"bytesB"`
DeltaBytes int64  `json:"deltaBytes"`
FilesA     int64  `json:"filesA"`
FilesB     int64  `json:"filesB"`
Added      bool   `json:"added"`
Removed    bool   `json:"removed"`
}

### internal/services/diskanalysis.go
type DiskDiffDTO struct {
Denied          bool              `json:"denied"`
Error           string            `json:"error,omitempty"`
Root            string            `json:"root"`
ScannedAtA      string            `json:"scannedAtA"`
ScannedAtB      string            `json:"scannedAtB"`
TotalBytesA     int64             `json:"totalBytesA"`
TotalBytesB     int64             `json:"totalBytesB"`
TotalDeltaBytes int64             `json:"totalDeltaBytes"`
ChangedCount    int64             `json:"changedCount"`
AddedCount      int64             `json:"addedCount"`
RemovedCount    int64             `json:"removedCount"`
Truncated       bool              `json:"truncated"`
Dirs            []DiskDirDeltaDTO `json:"dirs"`
}

### internal/services/diskanalysis.go
type diskSession struct {
sizes      map[string]int64
isDir      map[string]bool
identities map[string]identity.FileIdentity
}

### internal/services/diskanalysis.go
type DiskAnalysisService struct {
ctx           context.Context
Settings      *SettingsService
CustomCleanup *CustomCleanupService
session   *diskanalysis.Session
snapshots *diskanalysis.SnapStore
index     *dirindex.Index
executor  clean.Executor
history   []HistoryDTO
taskRuns  map[string][]clean.Result
mu    sync.Mutex
disk  map[string]*diskSession // scanID → 删除校验会话
order []string
scanMu     sync.Mutex
scanCancel context.CancelFunc
scanTaskID string
scanWG     sync.WaitGroup
stopping   bool
}

### internal/services/elevated_guide.go
type ElevatedGuideResultDTO struct {
OK      bool   `json:"ok"`
Message string `json:"message"`
Output  string `json:"output"`
}

### internal/services/fda.go
type FDADTO struct {
Status     fda.Status     `json:"status"`
Granted    bool           `json:"granted"`
Detail     string         `json:"detail"`
Categories []fda.Category `json:"categories"`
IsMacOS    bool           `json:"isMacOS"`
}

### internal/services/file_archive.go
type FileArchiveDTO struct {
Path      string `json:"path"`
Name      string `json:"name"`
SizeBytes int64  `json:"sizeBytes"`
ModTime   string `json:"modTime"`
}

### internal/services/file_archive.go
type FileArchivePreviewDTO struct {
Enabled    bool             `json:"enabled"`
ColdRoot   string           `json:"coldRoot"`
MinAgeDays int              `json:"minAgeDays"`
Files      []FileArchiveDTO `json:"files"`
Note       string           `json:"note"`
}

### internal/services/file_archive.go
type FileArchiveResultDTO struct {
Archived []string `json:"archived"` // 归档产物路径
Skipped  []string `json:"skipped"`
Errors   []string `json:"errors"`
}

### internal/services/fileclean.go
type FileCleanProgressDTO struct {
TaskID      string `json:"taskId"`
Stage       string `json:"stage"` // analyzing | validating | hashing
CurrentPath string `json:"currentPath,omitempty"`
// FilesScanned/BytesScanned 是遍历侧计数；FoundItems/FoundBytes 供大文件
// 使用（已发现候选），HashedFiles 供重复文件使用（已完整读取校验的文件）。
FilesScanned int64  `json:"filesScanned"`
BytesScanned int64  `json:"bytesScanned"`
FoundItems   int64  `json:"foundItems,omitempty"`
FoundBytes   int64  `json:"foundBytes,omitempty"`
HashedFiles  int64  `json:"hashedFiles,omitempty"`
ElapsedMs    int64  `json:"elapsedMs"`
Error        string `json:"error,omitempty"`
}

### internal/services/fileclean.go
type FileCleanItemDTO struct {
Path   string `json:"path"`
Name   string `json:"name,omitempty"`
Status string `json:"status"` // deleted / skipped / failed
Note   string `json:"note,omitempty"`
}

### internal/services/fileclean.go
type FileCleanResultDTO struct {
TaskID       string             `json:"taskId"`
DeletedCount int                `json:"deletedCount"`
SkippedCount int                `json:"skippedCount"`
FailedCount  int                `json:"failedCount"`
Reclaimed    int64              `json:"reclaimed"`
Undoable     bool               `json:"undoable"`
Items        []FileCleanItemDTO `json:"items"`
}

### internal/services/fileclean.go
type LargeFileEntryDTO struct {
Name       string `json:"name"`
Path       string `json:"path"`
ParentPath string `json:"parentPath"`
Size       int64  `json:"size"`
Modified   string `json:"modified"`
}

### internal/services/fileclean.go
type LargeFilesResultDTO struct {
TaskID        string              `json:"taskId"`
Roots         []string            `json:"roots"`
ScannedAt     string              `json:"scannedAt"`
MinBytes      int64               `json:"minBytes"`
TotalBytes    int64               `json:"totalBytes"`
TotalCount    int                 `json:"totalCount"`
ReturnedCount int                 `json:"returnedCount"`
Truncated     bool                `json:"truncated"`
SkippedCount  int                 `json:"skippedCount"`
Entries       []LargeFileEntryDTO `json:"entries"`
}

### internal/services/fileclean.go
type DupEntryDTO struct {
Path       string `json:"path"`
Name       string `json:"name"`
ParentPath string `json:"parentPath"`
Size       int64  `json:"size"`
Modified   string `json:"modified"`
Policy     string `json:"policy"` // cleanable | protected
}

### internal/services/fileclean.go
type DupGroupDTO struct {
ID           string        `json:"id"`
SHA256       string        `json:"sha256"`
BytesPerFile int64         `json:"bytesPerFile"`
ReclaimBytes int64         `json:"reclaimBytes"`
SharedHint   string        `json:"sharedHint"`
Note         string        `json:"note,omitempty"`
Members      []DupEntryDTO `json:"members"`
}

### internal/services/fileclean.go
type DuplicatesResultDTO struct {
TaskID       string        `json:"taskId"`
Locations    []string      `json:"locations"`
MinBytes     int64         `json:"minBytes"`
ScannedAt    string        `json:"scannedAt"`
FilesScanned int64         `json:"filesScanned"`
SkippedCount int           `json:"skippedCount"`
Degraded     bool          `json:"degraded"`
TotalReclaim int64         `json:"totalReclaim"`
GroupCount   int           `json:"groupCount"`
Groups       []DupGroupDTO `json:"groups"` // 首页
}

### internal/services/fileclean.go
type DupGroupsPageDTO struct {
TaskID string        `json:"taskId"`
Offset int           `json:"offset"`
Total  int           `json:"total"`
Groups []DupGroupDTO `json:"groups"`
}

### internal/services/fileclean.go
type fileCleanUndoRecord struct {
TaskID string         `json:"taskId"`
Items  []clean.Result `json:"items"`
}

### internal/services/fileclean_dupes.go
type DuplicatesService struct {
ctx           context.Context
Settings      *SettingsService
CustomCleanup *CustomCleanupService
mu       sync.Mutex
executor clean.Executor
history  []HistoryDTO
taskRuns map[string][]clean.Result
// 会话保存完整分组报告（上限 8 个，FIFO 淘汰），GetGroups 分页取余。
sessions map[string]*duplicates.Report
order    []string
scanMu     sync.Mutex
scanner    *duplicates.Scanner
scanTaskID string
}

### internal/services/fileclean_large.go
type LargeFilesService struct {
ctx           context.Context
Settings      *SettingsService
CustomCleanup *CustomCleanupService
mu       sync.Mutex
executor clean.Executor
history  []HistoryDTO
taskRuns map[string][]clean.Result
// 会话上限 8 个，FIFO 淘汰（mangodisk 同款）。
sessions map[string]*largeFilesSession
order    []string
scanMu     sync.Mutex
scanner    *largefiles.Scanner
scanTaskID string
}

### internal/services/fileclean_large.go
type largeFilesSession struct {
taskID        string
scanner       *largefiles.Scanner
sizes         map[string]int64 // path -> size（删除前比对，防漂移）
identities    map[string]identity.FileIdentity
roots         []string
customEntries []LargeFileEntryDTO // 来自自定义规则扫描；scanner 为 nil 时用
}

### internal/services/greet.go
type GreetService struct{}

### internal/services/installer.go
type InstallerItemDTO struct {
Name     string `json:"name"`
Path     string `json:"path"`
Size     int64  `json:"size"`
Modified string `json:"modified"`
Source   string `json:"source"`
Kind     string `json:"kind"`
}

### internal/services/installer.go
type InstallerResultDTO struct {
TaskID     string             `json:"taskId"`
Roots      []string           `json:"roots"`
Items      []InstallerItemDTO `json:"items"`
TotalBytes int64              `json:"totalBytes"`
ScannedAt  string             `json:"scannedAt"`
Errors     []string           `json:"errors,omitempty"`
}

### internal/services/installer.go
type InstallerService struct {
ctx      context.Context
Settings *SettingsService
mu       sync.Mutex
executor clean.Executor
history  []HistoryDTO
taskRuns map[string][]clean.Result
sessions map[string]map[string]installer.Item // scanID -> path -> item
}

### internal/services/notify.go
type sysNotifier struct {
once sync.Once
ns   *notifications.NotificationService
err  error
}

### internal/services/overview.go
type OverviewDTO struct {
Device    DeviceStatusDTO   `json:"device"`
Hardware  HardwareInfoDTO   `json:"hardware"`
Cleanup   CleanupStatusDTO  `json:"cleanup"`
Disk      DiskDTO           `json:"disk"`
Disks     []OverviewDiskDTO `json:"disks"`
UpdatedAt string            `json:"updatedAt"`
}

### internal/services/overview.go
type DeviceStatusDTO struct {
CPUPercent           float64  `json:"cpuPercent"`
MemoryPercent        float64  `json:"memoryPercent"`
GPUPercent           *float64 `json:"gpuPercent,omitempty"`
CPUTemperatureC      *float64 `json:"cpuTemperatureC,omitempty"`
NetworkUploadBps     float64  `json:"networkUploadBps"`
NetworkDownloadBps   float64  `json:"networkDownloadBps"`
DiskReadBps          float64  `json:"diskReadBps"`
DiskWriteBps         float64  `json:"diskWriteBps"`
CPUAvailable         bool     `json:"cpuAvailable"`
MemoryAvailable      bool     `json:"memoryAvailable"`
GPUAvailable         bool     `json:"gpuAvailable"`
TemperatureAvailable bool     `json:"temperatureAvailable"`
NetworkAvailable     bool     `json:"networkAvailable"`
DiskIOAvailable      bool     `json:"diskIOAvailable"`
}

### internal/services/overview.go
type HardwareInfoDTO struct {
DeviceName  string `json:"deviceName"`
CPUName     string `json:"cpuName"`
CoreCount   int    `json:"coreCount"`
ThreadCount int    `json:"threadCount"`
MemoryBytes int64  `json:"memoryBytes"`
GPUName     string `json:"gpuName"`
OSName      string `json:"osName"`
OSVersion   string `json:"osVersion"`
Arch        string `json:"arch"`
}

### internal/services/overview.go
type CleanupStatusDTO struct {
ReclaimableBytes int64  `json:"reclaimableBytes"`
ScannedAt        string `json:"scannedAt"`
SourceCount      int    `json:"sourceCount"`
ItemCount        int    `json:"itemCount"`
}

### internal/services/overview_disks.go
type OverviewDiskDTO struct {
Name           string `json:"name"`
MountPoint     string `json:"mountPoint"`
TotalBytes     int64  `json:"totalBytes"`
AvailableBytes int64  `json:"availableBytes"`
UsedBytes      int64  `json:"usedBytes"`
System         bool   `json:"system"`
}

### internal/services/overview_windows.go
type memoryStatusEx struct {
Length               uint32
MemoryLoad           uint32
TotalPhys            uint64
AvailPhys            uint64
TotalPageFile        uint64
AvailPageFile        uint64
TotalVirtual         uint64
AvailVirtual         uint64
AvailExtendedVirtual uint64
}

### internal/services/process_diag.go
type ProcessDiagnosticsDTO struct {
Zombies   []procmon.Zombie    `json:"zombies"`
Ports     []procmon.PortOwner `json:"ports"`
Errors    []string            `json:"errors"`
CheckedAt string              `json:"checkedAt"`
}

### internal/services/process_diag.go
type TerminateResultDTO struct {
OK      bool   `json:"ok"`
Message string `json:"message"`
}

### internal/services/quarantine.go
type QuarantineService struct {
ctx      context.Context
Settings *SettingsService
mu    sync.Mutex
store *quarantine.Store
bin   trash.Trash
guard quarantine.Checker
// plans 保存最近生成的清单，Execute 时必须能取回同一份（digest 绑定）。
// 应用重启后内存清单丢失，调用方需重新 Prepare — 这正是确认过期语义。
plans map[string]*quarantine.Plan
}

### internal/services/quarantine.go
type QuarantineSessionDTO struct {
ID             string   `json:"id"`
Agent          string   `json:"agent"`
Project        string   `json:"project"`
Title          string   `json:"title,omitempty"`
MessageCount   int      `json:"messageCount"`
AttachmentRefs int      `json:"attachmentRefs"`
LastActive     string   `json:"lastActive"`
TotalBytes     int64    `json:"totalBytes"`
FileCount      int      `json:"fileCount"`
Paths          []string `json:"paths"`
IndexRefs      []string `json:"indexRefs,omitempty"`
}

### internal/services/quarantine.go
type QuarantineGroupDTO struct {
GroupID         string `json:"groupId"`
Agent           string `json:"agent"`
ProjectPath     string `json:"projectPath"`
SessionIDPrefix string `json:"sessionIdPrefix"`
SessionCount    int    `json:"sessionCount"`
FileCount       int    `json:"fileCount"`
TotalBytes      int64  `json:"totalBytes"`
LastAccessAt    string `json:"lastAccessAt"`
Within7d        int    `json:"within7d"`
D7To30          int    `json:"d7to30"`
Over30d         int    `json:"over30d"`
// SessionIDs 用于展开回精确会话；批量隔离先展开再逐个进确认清单。
SessionIDs []string `json:"sessionIds"`
}

### internal/services/quarantine.go
type QuarantinePreviewDTO struct {
SchemaVersion int                    `json:"schemaVersion"`
GeneratedAt   string                 `json:"generatedAt"`
Platform      string                 `json:"platform"`
Boundary      string                 `json:"boundary"`
Disclaimer    string                 `json:"disclaimer"`
Groups        []QuarantineGroupDTO   `json:"groups"`
Sessions      []QuarantineSessionDTO `json:"sessions"`
}

### internal/services/quarantine.go
type QuarantineItemDTO struct {
SessionID    string   `json:"sessionId"`
Agent        string   `json:"agent"`
Project      string   `json:"project"`
Title        string   `json:"title,omitempty"`
TotalBytes   int64    `json:"totalBytes"`
FileCount    int      `json:"fileCount"`
MessageCount int      `json:"messageCount"`
Artifacts    []string `json:"artifacts"`
IndexRefs    []string `json:"indexRefs,omitempty"`
Blocked      string   `json:"blocked,omitempty"`
}

### internal/services/quarantine.go
type QuarantinePlanDTO struct {
PlanID        string              `json:"planId"`
CreatedAt     string              `json:"createdAt"`
Digest        string              `json:"digest"`
RetentionDays int                 `json:"retentionDays"`
Boundary      string              `json:"boundary"`
Items         []QuarantineItemDTO `json:"items"`
}

### internal/services/quarantine.go
type QuarantineConfirmDTO struct {
PlanID      string   `json:"planId"`
Digest      string   `json:"digest"`
SessionIDs  []string `json:"sessionIds"`
ConfirmedAt string   `json:"confirmedAt"`
}

### internal/services/quarantine.go
type QuarantineResultDTO struct {
SessionID string `json:"sessionId"`
EntryID   string `json:"entryId,omitempty"`
Err       string `json:"err,omitempty"`
}

### internal/services/quarantine.go
type QuarantineExecuteDTO struct {
Boundary string                `json:"boundary"`
Results  []QuarantineResultDTO `json:"results"`
Err      string                `json:"err,omitempty"`
}

### internal/services/quarantine.go
type QuarantineEntryDTO struct {
EntryID        string   `json:"entryId"`
SessionID      string   `json:"sessionId"`
Agent          string   `json:"agent"`
Project        string   `json:"project"`
State          string   `json:"state"`
MovedAt        string   `json:"movedAt"`
ExpiresAt      string   `json:"expiresAt"`
MessageCount   int      `json:"messageCount"`
AttachmentRefs int      `json:"attachmentRefs"`
TotalBytes     int64    `json:"totalBytes"`
FileCount      int      `json:"fileCount"`
OriginalPaths  []string `json:"originalPaths"`
Note           string   `json:"note,omitempty"`
Expired        bool     `json:"expired"`
}

### internal/services/quarantine.go
type QuarantineListDTO struct {
Boundary string               `json:"boundary"`
Root     string               `json:"root"`
Entries  []QuarantineEntryDTO `json:"entries"`
Err      string               `json:"err,omitempty"`
}

### internal/services/quarantine.go
type QuarantineOpDTO struct {
OK  bool   `json:"ok"`
Err string `json:"err,omitempty"`
}

### internal/services/residue.go
type ResidueDTO struct {
Path       string             `json:"path"`
Bundle     string             `json:"bundle,omitempty"`
BundleID   string             `json:"bundleId,omitempty"`
Risk       extras.ResidueRisk `json:"risk"`
Selectable bool               `json:"selectable"`
}

### internal/services/restore_center.go
type RestoreCenterService struct {
Settings *SettingsService
Task     *TaskService
}

### internal/services/restore_center.go
type RestoreCenterEntryDTO struct {
Kind        string `json:"kind"`
TaskID      string `json:"taskId,omitempty"`
StartedAt   string `json:"startedAt,omitempty"`
Original    string `json:"original,omitempty"`
TrashedName string `json:"trashedName,omitempty"`
Location    string `json:"location,omitempty"`
CheckedAt   string `json:"checkedAt,omitempty"`
Source      string `json:"source,omitempty"`
Exists      bool   `json:"exists"`
Undoable    bool   `json:"undoable"`
}

### internal/services/restore_center.go
type RestoreCenterDTO struct {
Entries        []RestoreCenterEntryDTO `json:"entries"`
UndoableCount  int                     `json:"undoableCount"`
BackupDirEmpty bool                    `json:"backupDirEmpty"`
}

### internal/services/rule_overrides.go
type RuleEditDTO struct {
ID       string   `json:"id"`
Name     string   `json:"name"`
Impact   string   `json:"impact"`
Category string   `json:"category"`
Risk     string   `json:"risk"`
Paths    []string `json:"paths"`
}

### internal/services/rule_overrides.go
type CustomRuleCreateDTO struct {
Name     string   `json:"name"`
Impact   string   `json:"impact"`
Category string   `json:"category"`
Risk     string   `json:"risk"`
Mode     string   `json:"mode"`
Paths    []string `json:"paths"`
}

### internal/services/rule_store.go
type RuleCatalogEntry struct {
ID          string `json:"id"`
Name        string `json:"name"`
Version     string `json:"version"`
Description string `json:"description"`
Author      string `json:"author,omitempty"`
URL         string `json:"url"`
SHA256      string `json:"sha256"`
RuleCount   int    `json:"ruleCount,omitempty"`
Homepage    string `json:"homepage,omitempty"`
// MinAppVersion 是本包要求的最低客户端版本（不带 v）。低于该版本拒绝安装：
// 包内可能出现旧客户端看不懂的 TOML 字段，静默忽略会造成语义漂移。
MinAppVersion string `json:"minAppVersion,omitempty"`
// Platforms 是本包适用的平台（darwin / linux / windows）；空表示全平台。
Platforms []string `json:"platforms,omitempty"`
// Category / Tags 仅用于列表分组与筛选。
Category string   `json:"category,omitempty"`
Tags     []string `json:"tags,omitempty"`
// Verified 表示该包由 CachePal 官方发布（与清单签名一起构成信任链）。
Verified bool `json:"verified,omitempty"`
// Warnings 是安装前展示给用户的提示（例如包含大体积目录）。
Warnings []string `json:"warnings,omitempty"`
}

### internal/services/rule_store.go
type RuleCatalog struct {
Version int                `json:"version"`
Packs   []RuleCatalogEntry `json:"packs"`
// GeneratedAt 是清单生成时间，仅展示用途。
GeneratedAt string `json:"generatedAt,omitempty"`
// Revoked 是已撤回的规则包 ID：已安装的仍可停用，但不再允许安装或更新。
Revoked []string `json:"revoked,omitempty"`
// Signature 是清单签名（Ed25519，base64），由官方源发布时提供。
// 存在时字段必然校验：签名无效的清单整体丢弃并回退缓存。
Signature *RuleCatalogSignature `json:"signature,omitempty"`
}

### internal/services/rule_store.go
type RuleCatalogSignature struct {
Alg string `json:"alg"` // 目前只有 ed25519
Key string `json:"key"` // 公钥指纹：sha256(公钥) 前 16 位十六进制
Sig string `json:"sig"` // base64(签名)
}

### internal/services/rule_store.go
type RulePackManifest struct {
ID          string `json:"id"`
Name        string `json:"name"`
Version     string `json:"version"`
Description string `json:"description,omitempty"`
Author      string `json:"author,omitempty"`
RuleCount   int    `json:"ruleCount,omitempty"`
// SourcePackID 与 SourceSHA256 由发布工具（scripts/rulepack）写入，记录
// 生成该产物时的清单条目。仅备份用途，客户端不据此做任何信任判断。
SourcePackID string `json:"sourcePackId,omitempty"`
SourceSHA256 string `json:"sourceSHA256,omitempty"`
}

### internal/services/rule_store.go
type InstalledRulePack struct {
ID          string `json:"id"`
Name        string `json:"name"`
Version     string `json:"version"`
Description string `json:"description,omitempty"`
Author      string `json:"author,omitempty"`
SHA256      string `json:"sha256"`
Source      string `json:"source,omitempty"` // remote / local
InstalledAt string `json:"installedAt"`
Enabled     bool   `json:"enabled"`
// Verified 记录安装时清单是否为官方来源（本地导入为 false）。
Verified bool `json:"verified,omitempty"`
}

### internal/services/rule_store.go
type RulePackLedger struct {
Version int                 `json:"version"`
Packs   []InstalledRulePack `json:"packs"`
}

### internal/services/rule_store.go
type RemotePackDTO struct {
ID               string   `json:"id"`
Name             string   `json:"name"`
Version          string   `json:"version"`
Description      string   `json:"description"`
Author           string   `json:"author,omitempty"`
Homepage         string   `json:"homepage,omitempty"`
RuleCount        int      `json:"ruleCount"`
Category         string   `json:"category,omitempty"`
Tags             []string `json:"tags,omitempty"`
Platforms        []string `json:"platforms,omitempty"`
Verified         bool     `json:"verified"`
Warnings         []string `json:"warnings,omitempty"`
Installed        bool     `json:"installed"`
InstalledVersion string   `json:"installedVersion,omitempty"`
Enabled          bool     `json:"enabled"`
UpdateAvailable  bool     `json:"updateAvailable"`
// Blocked 非空表示本机不能安装或更新该包，内容是给用户看的原因：
// 已被撤回、客户端版本过低、不适用于本机平台。
Blocked string `json:"blocked,omitempty"`
// Revoked 表示清单已撤回该包；已安装的仍可停用或卸载。
Revoked bool `json:"revoked"`
}

### internal/services/rule_store.go
type RuleStoreStatusDTO struct {
// URL 是当前实际使用的清单地址；Off 为真时为空。
URL string `json:"url"`
// DefaultURL 是官方默认地址，界面可展示或一键恢复。
DefaultURL string `json:"defaultUrl"`
// Custom 表示用户显式设置了自定义地址。
Custom bool `json:"custom"`
// Off 表示用户关闭了远程商店（只用内置与本地包）。
Off bool `json:"off"`
// AppVersion 是本机客户端版本，minAppVersion 据此判断。
AppVersion string `json:"appVersion"`
// SignatureEnforced 表示当前客户端是否强制校验清单签名。
SignatureEnforced bool `json:"signatureEnforced"`
}

### internal/services/rule_store.go
type InstalledPackDTO struct {
ID          string   `json:"id"`
Name        string   `json:"name"`
Version     string   `json:"version"`
Description string   `json:"description,omitempty"`
Author      string   `json:"author,omitempty"`
Source      string   `json:"source,omitempty"`
InstalledAt string   `json:"installedAt"`
Enabled     bool     `json:"enabled"`
RuleCount   int      `json:"ruleCount"`
Tags        []string `json:"tags,omitempty"`
Verified    bool     `json:"verified"`
// Revoked 表示当前清单已撤回该包，建议停用或卸载。
Revoked bool `json:"revoked"`
}

### internal/services/rule_store.go
type RulePackRuleDTO struct {
ID        string   `json:"id"`
Name      string   `json:"name"`
Risk      string   `json:"risk"`
Category  string   `json:"category,omitempty"`
Platforms []string `json:"platforms,omitempty"`
// Paths 是规则声明的路径本身（可能含 ~ 与占位符），供用户审阅。
Paths []string `json:"paths,omitempty"`
// Targets 是解析到本机后的绝对路径，仅列已存在于本机的。
Targets []string `json:"targets,omitempty"`
// MeasuredBytes 是 Targets 合计大小；测量失败时为 0。
MeasuredBytes int64 `json:"measuredBytes"`
// Discover 为真表示该规则靠标记文件在目录下查找，Targets 为空属正常。
Discover bool `json:"discover"`
}

### internal/services/rule_store.go
type RulePackPreviewDTO struct {
Pack     RemotePackDTO     `json:"pack"`
Manifest RulePackManifest  `json:"manifest"`
Rules    []RulePackRuleDTO `json:"rules"`
// Conflicts 是与内置规则或本机自定义规则同 ID 的规则（默认不会覆盖）。
Conflicts []string `json:"conflicts,omitempty"`
// UnknownPaths 是无法解析或不在用户目录下的目标（这些不会被测量）。
UnknownPaths []string `json:"unknownPaths,omitempty"`
// TotalBytes 是本机已存在的目标合计大小。
TotalBytes int64 `json:"totalBytes"`
// WouldEnable 表示安装后是否直接启用（官方包为真，第三方包为假）。
WouldEnable bool `json:"wouldEnable"`
// Verified 与清单条目一致，便于界面显示信任等级。
Verified bool `json:"verified"`
}

### internal/services/rule_store.go
type RuleStoreService struct {
Settings *SettingsService
mu       sync.Mutex
// httpDo 仅供测试注入（httptest）。不改变生产路径。
httpDo func(*http.Client, *http.Request) (*http.Response, error)
// signer 可覆盖清单验签实现，测试用；nil 时使用内置公钥。
signer catalogSigner
}

### internal/services/rule_store.go
type cachedRuleCatalog struct {
FetchedAt string      `json:"fetchedAt"`
Source    string      `json:"source,omitempty"` // 拉取来源；切换地址后旧缓存不复用
Catalog   RuleCatalog `json:"catalog"`
}

### internal/services/rule_store.go
type parsedRulePack struct {
Manifest RulePackManifest
Files    map[string][]byte // 键为 zip 内相对路径（不含 manifest.json）
Registry rule.Registry
}

### internal/services/rules_list.go
type RuleDTO struct {
ID            string   `json:"id"`
Name          string   `json:"name"`
Category      string   `json:"category"`
Impact        string   `json:"impact"`
ImpactWarning string   `json:"impactWarning,omitempty"`
Paths         []string `json:"paths"`
Risk          string   `json:"risk"`
Guide         []string `json:"guide,omitempty"`
NoPathDelete  bool     `json:"noPathDelete"`
// Source 为 builtin（内置规则）或 custom（自定义规则目录下的规则）。
// 内置优先；仅在 allowBuiltinRuleEdit 开启时，同 ID 的自定义规则才会覆盖内置规则。
Source string `json:"source"`
// Modified 表示该内置规则存在本地覆盖文件（开关关闭时可能尚未生效）。
Modified bool `json:"modified"`
}

### internal/services/scan_history.go
type ScanHistoryDTO struct {
// StartedAt 是扫描开始时间，格式与清理历史一致（本地时间）。
StartedAt string `json:"startedAt"`
// DurationMs 是本次扫描耗时（毫秒），由后端计时。
DurationMs int64 `json:"durationMs"`
// SourceCount 是本次扫描到的来源（规则）数。
SourceCount int `json:"sourceCount"`
// ItemCount 是扫描到的可清理项总数。
ItemCount int `json:"itemCount"`
// ReclaimableBytes 是本次扫描报告的可回收空间。
ReclaimableBytes int64 `json:"reclaimableBytes"`
}

### internal/services/scan_monitor.go
type ScanPerformanceRecord struct {
Timestamp     time.Time `json:"timestamp"`
ScanType      string    `json:"scan_type"` // largefiles, diskanalysis, etc.
Mode          string    `json:"mode"`      // full, quick, hybrid
Roots         []string  `json:"roots"`
MinBytes      int64     `json:"min_bytes"`
FilesScanned  int64     `json:"files_scanned"`
BytesScanned  int64     `json:"bytes_scanned"`
FilesFound    int64     `json:"files_found"`
BytesFound    int64     `json:"bytes_found"`
DurationMs    int64     `json:"duration_ms"`
MemoryUsageMB int       `json:"memory_usage_mb"`
Success       bool      `json:"success"`
Error         string    `json:"error,omitempty"`
}

### internal/services/scan_monitor.go
type ScanMonitor struct {
mu         sync.Mutex
records    []ScanPerformanceRecord
maxRecords int
dataPath   string
}

### internal/services/scan_trend.go
type ScanTrendDTO struct {
At      string           `json:"at"`
Sources []TrendSourceDTO `json:"sources"`
// Dirs holds directory-level measurements (>=1MB) for growth ranking.
// Absent in legacy snapshots — readers must treat nil as "no data".
Dirs []TrendDirDTO `json:"dirs,omitempty"`
}

### internal/services/scan_trend.go
type TrendDirDTO struct {
Path  string `json:"path"`
Bytes int64  `json:"bytes"`
}

### internal/services/scan_trend.go
type TrendSourceDTO struct {
ID       string `json:"id"`
Category string `json:"category"`
Bytes    int64  `json:"bytes"`
Items    int    `json:"items"`
}

### internal/services/scan_trend.go
type GrowthDTO struct {
ID         string `json:"id"`
Category   string `json:"category"`
DeltaBytes int64  `json:"deltaBytes"`
WindowDays int    `json:"windowDays"`
Stale      bool   `json:"stale"` // rule no longer appears in the latest scan
Label      string `json:"label"`
}

### internal/services/scan_trend.go
type DirGrowthDTO struct {
Path       string `json:"path"`
DeltaBytes int64  `json:"deltaBytes"`
WindowDays int    `json:"windowDays"`
Stale      bool   `json:"stale"` // path missing from the latest snapshot
}

### internal/services/scan_trend.go
type TrendResultDTO struct {
Enabled     bool           `json:"enabled"`
Snapshots   []ScanTrendDTO `json:"snapshots"`
Growth7     []GrowthDTO    `json:"growth7"`
Growth30    []GrowthDTO    `json:"growth30"`
DirGrowth7  []DirGrowthDTO `json:"dirGrowth7"`
DirGrowth30 []DirGrowthDTO `json:"dirGrowth30"`
APFS        APFSDTO        `json:"apfs"`
}

### internal/services/scan_trend.go
type APFSDTO struct {
Supported bool     `json:"supported"`
Count     int      `json:"count"`
Snapshots []string `json:"snapshots"`
Hint      string   `json:"hint"`
}

### internal/services/session_archive.go
type ArchiveDecisionDTO struct {
Path      string `json:"path"`
Agent     string `json:"agent"`
SizeBytes int64  `json:"sizeBytes"`
ModTime   string `json:"modTime"`
Archive   bool   `json:"archive"`
Reason    string `json:"reason"`
}

### internal/services/session_archive.go
type ArchivePreviewDTO struct {
Enabled     bool                 `json:"enabled"`
ColdRoot    string               `json:"coldRoot"`
Retention   archive.Retention    `json:"retention"`
PerAgent    map[string]int       `json:"perAgent"`
Decisions   []ArchiveDecisionDTO `json:"decisions"`
ArchivedCnt int                  `json:"archivedCount"`
}

### internal/services/session_archive.go
type ArchiveResultDTO struct {
Archived []string `json:"archived"`
Skipped  []string `json:"skipped"`
Errors   []string `json:"errors"`
}

### internal/services/session_sync.go
type SessionSyncDTO struct {
Configured    bool   `json:"configured"`
Target        string `json:"target"`
PassphraseSet bool   `json:"passphraseSet"`
}

### internal/services/session_sync.go
type SessionSyncStatusDTO struct {
SessionSyncDTO
Local  sessionsync.LocalSummary  `json:"local"`
Remote sessionsync.RemoteSummary `json:"remote"`
}

### internal/services/session_sync.go
type SessionSyncPushDTO struct {
Pushed    []string `json:"pushed"`
Skipped   []string `json:"skipped"`
Conflicts []string `json:"conflicts"`
Errors    []string `json:"errors"`
}

### internal/services/session_sync.go
type SessionSyncPullDTO struct {
Restored []string `json:"restored"`
Skipped  []string `json:"skipped"`
Errors   []string `json:"errors"`
}

### internal/services/settings.go
type SettingsService struct {
path     string
mu       sync.RWMutex
snapshot *Settings
}

### internal/services/settings.go
type AiHeader struct {
Name  string `json:"name"`
Value string `json:"value"`
}

### internal/services/settings.go
type ModelPrice struct {
Model      string  `json:"model"`
Input      float64 `json:"input"`
Output     float64 `json:"output"`
CacheRead  float64 `json:"cacheRead"`
CacheWrite float64 `json:"cacheWrite"`
}

### internal/services/settings.go
type Settings struct {
// General
Language    string `json:"language"`
Theme       string `json:"theme"`
CloseAction string `json:"closeAction"`
// Cleaning
DefaultMethod     string `json:"defaultMethod"`
AutoClean         bool   `json:"autoClean"`
AutoCleanSchedule string `json:"autoCleanSchedule"`
KeepRecentDays    int    `json:"keepRecentDays"`
// Notifications
NotifyOnComplete   bool `json:"notifyOnComplete"`
LowDiskThresholdGb int  `json:"lowDiskThresholdGb"`
// Rules
CustomRulesDir string `json:"customRulesDir"`
// AllowBuiltinRuleEdit 默认关闭；开启后同 ID 的自定义规则或远程规则包可覆盖内置规则。
AllowBuiltinRuleEdit bool `json:"allowBuiltinRuleEdit"`
// RuleStoreURL 是远程规则商店清单地址；为空时使用本地缓存或内置空清单。
RuleStoreURL     string `json:"ruleStoreURL"`
MouseHaloEnabled bool   `json:"mouseHaloEnabled"`
// Updates
AutoCheckUpdates bool `json:"autoCheckUpdates"`
// Advanced
ConfirmPolicy    string `json:"confirmPolicy"`
ScanSystemCaches bool   `json:"scanSystemCaches"`
// 启动行为与扫描范围
AutoScanOnLaunch bool     `json:"autoScanOnLaunch"`
ScanCategories   []string `json:"scanCategories"`
AutoStart        bool     `json:"autoStart"`
// ScanRoots 扫描范围：盘符或目录列表；为空表示全盘。
ScanRoots []string `json:"scanRoots"`
// 以下字段来自 2026-12-01 集成裁决（temp/cache-cleanup-integration-design.md）。
// Cleaning
MinItemMB            int      `json:"minItemMB"`
MaxItemMB            int      `json:"maxItemMB"`
BudgetMaxItems       int      `json:"budgetMaxItems"`
BudgetMaxBytes       int64    `json:"budgetMaxBytes"`
BudgetMaxSensitive   int      `json:"budgetMaxSensitive"`
IgnoredRuleIDs       []string `json:"ignoredRuleIds"`
HistoryRetentionDays int      `json:"historyRetentionDays"`
// ScanHistoryCount 扫描历史保留条数：每次扫描都记录，0 = 不记录。
ScanHistoryCount int `json:"scanHistoryCount"`
// ScanTrendEnabled 扫描快照差分（默认开）：只读持久化按来源大小，展示增长榜。
ScanTrendEnabled bool  `json:"scanTrendEnabled"`
ShowUnknownItems bool  `json:"showUnknownItems"`
TimeBuckets      []int `json:"timeBuckets"`
TargetFreeGB     int   `json:"targetFreeGB"`
// AI tools
AgentDeepClean     bool `json:"agentDeepClean"`
AgentRetentionDays int  `json:"agentRetentionDays"`
AgentKeepArchived  bool `json:"agentKeepArchived"`
// SessionArchive* 驱动会话归档（design-baseline §6 / P1-1）。默认关。
SessionArchiveEnabled  bool `json:"sessionArchiveEnabled"`
SessionArchiveMaxAge   int  `json:"sessionArchiveMaxAgeDays"`
SessionArchiveInactive int  `json:"sessionArchiveMaxInactivityDays"`
SessionArchiveMaxCount int  `json:"sessionArchiveMaxSessionsPerAgent"`
// FileArchive* 驱动通用旧文件归档。默认关；只压缩不删除原文件。
FileArchiveEnabled    bool `json:"fileArchiveEnabled"`
FileArchiveMinAgeDays int  `json:"fileArchiveMinAgeDays"`
// Per-agent retention overrides (P1-1b): map[agent]maxAgeDays.
SessionArchivePerAgent map[string]int `json:"sessionArchivePerAgent"`
SkillsManagement       bool           `json:"skillsManagement"`
SkillsAutoCheckUpdates bool           `json:"skillsAutoCheckUpdates"`
SkillDirs              []string       `json:"skillDirs"`
SkillIdleWindowDays    int            `json:"skillIdleWindowDays"`
// Space accounting
SizeAccounting    string   `json:"sizeAccounting"`
SpaceReconcile    bool     `json:"spaceReconcile"`
LargeFilesEnabled bool     `json:"largeFilesEnabled"`
LargeFileMinMB    int      `json:"largeFileMinMB"`
LargeFilesRoots   []string `json:"largeFilesRoots"`
// DuplicateFiles* 驱动重复文件清理（系统维护模块）。默认开；
// MinKB 单位为 KB（mangodisk 预设 200KB/1MB/10MB/100MB/500MB）。
DuplicateFilesEnabled bool     `json:"duplicateFilesEnabled"`
DuplicateFileMinKB    int      `json:"duplicateFileMinKB"`
DuplicateFilesRoots   []string `json:"duplicateFilesRoots"`
// DuplicateKeeperRule 是前端智能选择的保留规则：
// shortestPath / shortestName / oldestModified / newestModified。
DuplicateKeeperRule  string  `json:"duplicateKeeperRule"`
SimilarPhotosEnabled bool    `json:"similarPhotosEnabled"`
PhotoSimilarity      float64 `json:"photoSimilarity"`
PhotoScanLimit       int     `json:"photoScanLimit"`
AppResidueEnabled    bool    `json:"appResidueEnabled"`
// 系统维护模块开关（docs/sysmaint-design.md §4）：全部默认开，开启后
// 才渲染对应侧栏入口与服务方法可用；不进主清理链路。
SysmaintMetrics     bool `json:"sysmaintMetrics"`
SysmaintProcess     bool `json:"sysmaintProcess"`
SysmaintStartup     bool `json:"sysmaintStartup"`
SysmaintUninstall   bool `json:"sysmaintUninstall"`
SysmaintRegistry    bool `json:"sysmaintRegistry"`
SysmaintContextMenu bool `json:"sysmaintContextMenu"` // Windows 右键菜单残留清理，默认开
SysmaintSlim        bool `json:"sysmaintSlim"`
SysmaintDisk        bool `json:"sysmaintDisk"`     // 磁盘空间分析（只读分析 + 回收站删除）
InstallerEnabled    bool `json:"installerEnabled"` // 安装包清理（默认开；只读扫描 + 回收站删除）
// 软件信息库（随仓库分发的 Homebrew Cask / winget 元数据，简介已译为中文）
// AppCatalogURL 是「检查更新」的数据源地址；为空时使用本仓库的默认地址。
AppCatalogURL string `json:"appCatalogURL"`
// AI analysis
AIExplain   bool   `json:"aiExplain"`
AIProvider  string `json:"aiProvider"` // ollama | openai-compatible
AIEndpoint  string `json:"aiEndpoint"`
AIModel     string `json:"aiModel"`
AIAPIKey    string `json:"aiApiKey"`    // 用户提供的 API Key，仅发送到配置的 endpoint
AIReasoning string `json:"aiReasoning"` // default | disabled（disabled 对齐 mangodisk：发送 thinking/enable_thinking 关闭标志）
// AITemperature / AIMaxTokens 为 nil 表示「服务商默认」：请求体不携带该字段
// （mangodisk transport.rs 同语义：只有显式覆盖才写入 body）。
AITemperature *float64 `json:"aiTemperature"`
AIMaxTokens   *int     `json:"aiMaxTokens"`
AITimeoutMs   int      `json:"aiTimeoutMs"`
AIBatchSize   int      `json:"aiBatchSize"`
// AICustomHeaders 追加到 AI 请求的自定义请求头（name/value）；
// 值支持 {uuid}/{timestamp} 占位符，每次请求展开一次。
AICustomHeaders []AiHeader `json:"aiCustomHeaders"`
// ModelPrices 是本地 token 用量估算使用的模型价目表（USD / 百万 token）。
// 仅用于「用量与花费」展示，不参与任何清理决策；未配置的模型不按 0 计价。
ModelPrices []ModelPrice `json:"modelPrices"`
// ModelBudgetUSD 是 30 天用量的预算上限（USD）；0 表示不设预算。
// 只用于展示进度，不阻止任何操作。
ModelBudgetUSD float64 `json:"modelBudgetUSD"`
// Safety
RefCheckEnabled      bool     `json:"refCheckEnabled"`
RefCheckScope        string   `json:"refCheckScope"`
RefCheckBudgetMs     int      `json:"refCheckBudgetMs"`
ProductionGlobs      []string `json:"productionGlobs"`
BackupLedgerPath     string   `json:"backupLedgerPath"`
CloudSyncProtected   bool     `json:"cloudSyncProtected"`
UserDirsProtected    bool     `json:"userDirsProtected"`
AllowUserDirsCleanup bool     `json:"allowUserDirsCleanup"`
CustomProtectedNames []string `json:"customProtectedNames"`
CustomProtectedExts  []string `json:"customProtectedExts"`
// CustomProtectedPaths 是用户自定义路径白名单（前缀匹配）：命中的路径及其
// 子路径在任何清理入口都不可删除，优先级低于内置硬红线但高于所有规则。
CustomProtectedPaths []string `json:"customProtectedPaths"`
// AllowCleanupPaths 是用户显式放行的清理路径（前缀匹配）：豁免用户目录
// 红线与受保护文件名/扩展名；系统、云盘、凭证红线仍然生效。
AllowCleanupPaths []string `json:"allowCleanupPaths"`
LinuxTrashBackend string   `json:"linuxTrashBackend"`
// Performance
PerfGate            bool    `json:"perfGate"`
GateMinFreeGBScan   int     `json:"gateMinFreeGBScan"`
GateMinFreeGBClean  int     `json:"gateMinFreeGBClean"`
GateMaxLoad         float64 `json:"gateMaxLoad"`
GateMinMemGB        float64 `json:"gateMinMemGB"`
GateBatchSize       int     `json:"gateBatchSize"`
GateCheckIntervalMs int     `json:"gateCheckIntervalMs"`
// Auto clean
AutoCleanTime        string `json:"autoCleanTime"`
AutoCleanRiskMax     string `json:"autoCleanRiskMax"`
AutoCleanRequireIdle bool   `json:"autoCleanRequireIdle"`
// Policy budget
PolicyMaxItems     int `json:"policyMaxItems"`
PolicyMaxBytesMB   int `json:"policyMaxBytesMB"`
PolicyMaxSensitive int `json:"policyMaxSensitive"`
// SettingsVersion 用于一次性迁移旧版设置，不暴露给前端。
SettingsVersion int `json:"settingsVersion"`
}

### internal/services/settings_transfer.go
type settingsTransfer struct {
Version     int      `json:"version"`
ExportedAt  string   `json:"exportedAt"`
ScanRoots   []string `json:"scanRoots"`
Categories  []string `json:"scanCategories"`
ScanSystem  bool     `json:"scanSystemCaches"`
MinItemMB   int      `json:"minItemMB"`
MaxItemMB   int      `json:"maxItemMB"`
Ignored     []string `json:"ignoredRuleIds"`
Method      string   `json:"defaultMethod"`
KeepDays    int      `json:"keepRecentDays"`
BudgetItems int      `json:"budgetMaxItems"`
BudgetBytes int64    `json:"budgetMaxBytes"`
BudgetSens  int      `json:"budgetMaxSensitive"`
Sysmaint    bool     `json:"sysmaintEnabled"`
Protected   []string `json:"customProtectedNames"`
Exts        []string `json:"customProtectedExts"`
}

### internal/services/settings_transfer.go
type SettingsTransferPreviewDTO struct {
OK         bool     `json:"ok"`
Message    string   `json:"message,omitempty"`
ScanRoots  []string `json:"scanRoots"`
Categories []string `json:"scanCategories"`
Ignored    []string `json:"ignoredRuleIds"`
Method     string   `json:"method"`
Sysmaint   bool     `json:"sysmaintEnabled"`
}

### internal/services/skills.go
type SkillsService struct {
ctx context.Context
Settings *SettingsService
mu       sync.Mutex
executor clean.Executor
// taskRuns 记录每次移除的 clean.Result，供 Undo 精确还原一次运行。
taskRuns map[string][]clean.Result
// lastSummary 缓存最近一次清单，移除按用户勾选的绝对路径执行。
lastSummary *skills.Summary
checkCancelMu sync.Mutex
checkCancel   context.CancelFunc
}

### internal/services/skills.go
type SkillInfoDTO struct {
Dir         string   `json:"dir"`
Name        string   `json:"name"`
DirName     string   `json:"dirName"`
Description string   `json:"description,omitempty"`
Path        string   `json:"path"`
Link        bool     `json:"link"`
LinkTarget  string   `json:"linkTarget,omitempty"`
LinkValid   bool     `json:"linkValid"`
SizeBytes   int64    `json:"sizeBytes"`
FileCount   int      `json:"fileCount"`
Hash        string   `json:"hash,omitempty"`
Issues      []string `json:"issues,omitempty"`
Modified    string   `json:"modified,omitempty"`
InstalledAt string   `json:"installedAt,omitempty"`
}

### internal/services/skills.go
type SkillsListDTO struct {
Dirs       []string       `json:"dirs"`
Skills     []SkillInfoDTO `json:"skills"`
TotalBytes int64          `json:"totalBytes"`
ScannedAt  string         `json:"scannedAt"`
}

### internal/services/skills.go
type SkillTrashResultDTO struct {
TaskID       string `json:"taskID"`
DeletedCount int    `json:"deletedCount"`
SkippedCount int    `json:"skippedCount"`
FailedCount  int    `json:"failedCount"`
Reclaimed    int64  `json:"reclaimed"`
Undoable     bool   `json:"undoable"`
// Items 逐项结果：key=路径，status=deleted/skipped/failed，note=原因。
Items []SkillTrashItemDTO `json:"items"`
}

### internal/services/skills.go
type SkillTrashItemDTO struct {
Path   string `json:"path"`
Name   string `json:"name"`
Status string `json:"status"`
Note   string `json:"note,omitempty"`
}

### internal/services/skills_history.go
type SkillVersion struct {
ID     string `json:"id"`
Path   string `json:"path"`
Name   string `json:"name"`
Action string `json:"action"` // upgrade, rollback, restore
At     int64  `json:"at"`     // 毫秒时间戳
Exists bool   `json:"exists"` // 原始路径当前是否存在（决定恢复交互）
}

### internal/services/skills_history.go
type skillVersionState struct {
SkillVersion
Hash   string      `json:"hash"`
Origin SkillOrigin `json:"origin"`
}

### internal/services/skills_manage.go
type SkillUpdateDTO struct {
Path      string      `json:"path"`
Name      string      `json:"name"`
Origin    SkillOrigin `json:"origin"`
Local     string      `json:"local"`
Remote    string      `json:"remote"`
Status    string      `json:"status"`
Modified  bool        `json:"modified"`
Error     string      `json:"error,omitempty"`
CheckedAt int64       `json:"checkedAt"`
}

### internal/services/skills_manage.go
type SkillOrigin struct {
Kind   string `json:"kind"`   // cachepal, skills-cli, git
Repo   string `json:"repo"`   // GitHub owner/name；非 GitHub 为空
Ref    string `json:"ref"`    // 分支/标签；空 = 默认分支
Path   string `json:"path"`   // 仓库内目录；空 = 仓库根
Remote string `json:"remote"` // git 远端 URL（git 来源用）
Tree   string `json:"tree"`   // 安装时的 git tree 哈希；未知为空
}

### internal/services/skills_manage.go
type SkillUpdate struct {
Path      string      `json:"path"`
Name      string      `json:"name"`
Origin    SkillOrigin `json:"origin"`
Local     string      `json:"local"`    // 当前树哈希
Remote    string      `json:"remote"`   // 上游树哈希；检查前为空
Status    string      `json:"status"`   // unknown, current, update, missing, error
Modified  bool        `json:"modified"` // 与安装时哈希不一致（本地改过）
Error     string      `json:"error,omitempty"`
CheckedAt int64       `json:"checkedAt"`
}

### internal/services/skills_manage.go
type SkillUpgradeRequest struct {
Path  string `json:"path"`
Force bool   `json:"force"` // 覆盖本地改动
}

### internal/services/skills_manage.go
type SkillUpgradeResult struct {
Path  string `json:"path"`
Tree  string `json:"tree,omitempty"`
Error string `json:"error,omitempty"`
}

### internal/services/skills_manage.go
type skillRecord struct {
Origin    SkillOrigin       `json:"origin"`
UpdatedAt int64             `json:"updatedAt"`
Modes     map[string]string `json:"modes,omitempty"`
}

### internal/services/skills_manage.go
type skillArchive struct {
root  string
modes map[string]string
}

### internal/services/skills_manage.go
type skillGitHubTree struct {
sha   map[string]string
modes map[string]string
err   error
ready chan struct{}
}

### internal/services/skills_manage.go
type skillTreeCache struct {
mu    sync.Mutex
trees map[string]*skillGitHubTree
}

### internal/services/skills_manage.go
type SkillInstallTargetDTO struct {
Name string `json:"name"`
Path string `json:"path"`
}

### internal/services/skills_manage.go
type SkillCatalogEntryDTO struct {
Name      string      `json:"name"`
Origin    SkillOrigin `json:"origin"`
Installed []string    `json:"installed"` // 已装到哪些根目录（展示名）
SameName  []string    `json:"sameName"`  // 有同名技能的根目录
}

### internal/services/skills_manage.go
type SkillDiscoveryEntryDTO struct {
Name      string   `json:"name"`
Slug      string   `json:"slug"`
Repo      string   `json:"repo"`
Installs  int      `json:"installs"`
Installed []string `json:"installed"`
SameName  []string `json:"sameName"`
}

### internal/services/skills_manage.go
type SkillCatalogInstallResultDTO struct {
Dir   string `json:"dir"`
Path  string `json:"path"`
Error string `json:"error,omitempty"`
}

### internal/services/startup_ai.go
type StartupAIItemDTO struct {
Function      string `json:"function"`
EnableEffect  string `json:"enableEffect"`
DisableEffect string `json:"disableEffect"`
BootImpact    string `json:"bootImpact"`
Advice        string `json:"advice"`
Source        string `json:"source"` // ai | rule
Status        string `json:"status"` // ok | fallback
Message       string `json:"message,omitempty"`
}

### internal/services/startup_ai.go
type StartupAIOverviewDTO struct {
Text    string `json:"text"`
Source  string `json:"source"` // ai | rule
Status  string `json:"status"` // ok | fallback
Message string `json:"message,omitempty"`
}

### internal/services/sysmaint_contextmenu.go
type ContextMenuScanDTO struct {
Denied         bool                  `json:"denied"`
Cancelled      bool                  `json:"cancelled,omitempty"`
Entries        []ContextMenuEntryDTO `json:"entries"`
InvalidCount   int                   `json:"invalidCount"`
ScanDurationMS int64                 `json:"scanDurationMs"`
}

### internal/services/sysmaint_contextmenu.go
type ContextMenuService struct {
Settings *SettingsService
cancelMu   sync.Mutex
scanCancel context.CancelFunc
}

### internal/services/sysmaint_optimization.go
type SystemOptimizationItemDTO struct {
ID                string `json:"id"`
Category          string `json:"category"`
Risk              string `json:"risk"`
Name              string `json:"name"`
Description       string `json:"description"`
Optimized         bool   `json:"optimized"`
Available         bool   `json:"available"`
RequiresRestart   bool   `json:"requiresRestart"`
RequiresElevation bool   `json:"requiresElevation"`
}

### internal/services/sysmaint_optimization.go
type SystemOptimizationCatalogDTO struct {
ScanID    string                      `json:"scanId"`
Platform  string                      `json:"platform"`
ScannedAt int64                       `json:"scannedAt"`
Cancelled bool                        `json:"cancelled,omitempty"` // 用户中断；结果须丢弃
Items     []SystemOptimizationItemDTO `json:"items"`
}

### internal/services/sysmaint_optimization.go
type SystemOptimizationChangeDTO struct {
ID     string `json:"id"`
Target string `json:"target"`
}

### internal/services/sysmaint_optimization.go
type SystemOptimizationResultItemDTO struct {
ID     string `json:"id"`
Status string `json:"status"`
Error  string `json:"error,omitempty"`
}

### internal/services/sysmaint_optimization.go
type SystemOptimizationPresetDTO struct {
Mode string   `json:"mode"`
IDs  []string `json:"ids"`
}

### internal/services/sysmaint_optimization.go
type optimizationPlan struct {
plan    SystemOptimizationPlanDTO
items   []SystemOptimizationChangeDTO
catalog SystemOptimizationCatalogDTO
}

### internal/services/sysmaint_optimization.go
type SystemOptimizationService struct {
Settings  *SettingsService
mu        sync.Mutex
catalog   SystemOptimizationCatalogDTO
lastItems []optimization.Item
plans     map[string]optimizationPlan
cancelMu   sync.Mutex
scanCancel context.CancelFunc
}

### internal/services/sysmaint_privacy.go
type PrivacyService struct {
ctx      context.Context
Settings *SettingsService
mu     sync.Mutex
engine *privacy.Engine
// 每次扫描独立 ctx，CancelScan 只中断当前这次，不影响后续扫描。
cancelMu   sync.Mutex
scanCancel context.CancelFunc
}

### internal/services/sysmaint_privacy.go
type PrivacyItemDTO struct {
ID                    string `json:"id"`
App                   string `json:"app"`
Category              string `json:"category"`
Path                  string `json:"path"`
SizeBytes             int64  `json:"sizeBytes"`
FileCount             int    `json:"fileCount"`
Consequence           string `json:"consequence"`
Recovery              string `json:"recovery"`
RequiresSecondConfirm bool   `json:"requiresSecondConfirm"`
Risk                  string `json:"risk"`
Excluded              string `json:"excluded,omitempty"`
BlockedByPermission   bool   `json:"blockedByPermission,omitempty"`
}

### internal/services/sysmaint_privacy.go
type PrivacyScanDTO struct {
ScanID      string                `json:"scanId"`
Platform    string                `json:"platform"`
GeneratedAt string                `json:"generatedAt"`
Boundary    string                `json:"boundary"`
Cancelled   bool                  `json:"cancelled,omitempty"` // 用户中断；结果须丢弃
Exclusions  []string              `json:"exclusions"`
Items       []PrivacyItemDTO      `json:"items"`
Permission  *PrivacyPermissionDTO `json:"permission,omitempty"`
Err         string                `json:"err,omitempty"`
}

### internal/services/sysmaint_privacy.go
type PrivacyPermissionDTO struct {
Kind            string   `json:"kind"`
Title           string   `json:"title"`
Description     string   `json:"description"`
Instructions    string   `json:"instructions"`
CanOpenSettings bool     `json:"canOpenSettings"`
AffectedPaths   []string `json:"affectedPaths,omitempty"`
Detail          string   `json:"detail,omitempty"`
}

### internal/services/sysmaint_privacy.go
type PrivacyPlanItemDTO struct {
ID                    string `json:"id"`
App                   string `json:"app"`
Category              string `json:"category"`
Path                  string `json:"path"`
SizeBytes             int64  `json:"sizeBytes"`
FileCount             int    `json:"fileCount"`
Consequence           string `json:"consequence"`
RequiresSecondConfirm bool   `json:"requiresSecondConfirm"`
}

### internal/services/sysmaint_privacy.go
type PrivacyPlanDTO struct {
PlanID    string               `json:"planId"`
ScanID    string               `json:"scanId"`
CreatedAt string               `json:"createdAt"`
ExpiresAt string               `json:"expiresAt"`
Items     []PrivacyPlanItemDTO `json:"items"`
Digest    string               `json:"digest"`
Boundary  string               `json:"boundary"`
Err       string               `json:"err,omitempty"`
}

### internal/services/sysmaint_privacy.go
type PrivacyConfirmDTO struct {
PlanID        string   `json:"planId"`
Digest        string   `json:"digest"`
ItemIDs       []string `json:"itemIds"`
SecondConfirm bool     `json:"secondConfirm"`
ConfirmedAt   string   `json:"confirmedAt"`
Err           string   `json:"err,omitempty"`
}

### internal/services/sysmaint_privacy.go
type PrivacyResultItemDTO struct {
ID     string `json:"id"`
Path   string `json:"path"`
Status string `json:"status"`
Error  string `json:"error,omitempty"`
Moved  int    `json:"moved"`
}

### internal/services/sysmaint_privacy.go
type PrivacyExecuteDTO struct {
TaskID     string                 `json:"taskId"`
PlanID     string                 `json:"planId"`
TrashName  string                 `json:"trashName"`
StartedAt  string                 `json:"startedAt"`
FinishedAt string                 `json:"finishedAt"`
Items      []PrivacyResultItemDTO `json:"items"`
FreedBytes int64                  `json:"freedBytes"`
Restorable bool                   `json:"restorable"`
Err        string                 `json:"err,omitempty"`
}

### internal/services/sysmaint_privacy.go
type PrivacyUndoDTO struct {
TaskID   string   `json:"taskId"`
Restored []string `json:"restored"`
Missing  []string `json:"missing"`
Failed   []string `json:"failed"`
Err      string   `json:"err,omitempty"`
}

### internal/services/sysmaint_process.go
type ProcessDTO struct {
PID         int32   `json:"pid"`
PPID        int32   `json:"ppid"`
Name        string  `json:"name"`
Command     string  `json:"command"`
CPU         float64 `json:"cpu"`
RSSBytes    int64   `json:"rssBytes"`
StartTime   string  `json:"startTime"`
User        string  `json:"user"`
Ports       []int   `json:"ports"`
AppName     string  `json:"appName,omitempty"`
IconDataURL string  `json:"iconDataUrl,omitempty"`
// AgentID 命中的 agent 标识（如 claude/ollama）；空表示非 AI agent 进程。
// 前端据此在结束前展示额外确认（guard 联动提示）。
AgentID string `json:"agentId,omitempty"`
Agent   string `json:"agent,omitempty"`
}

### internal/services/sysmaint_process.go
type ProcessListDTO struct {
Denied   bool         `json:"denied"`
Current  string       `json:"current"` // 当前用户名，供前端标注「自己」
Items    []ProcessDTO `json:"items"`
Error    string       `json:"error,omitempty"`
Page     int          `json:"page"`
PageSize int          `json:"pageSize"`
Total    int          `json:"total"`
Pages    int          `json:"pages"`
}

### internal/services/sysmaint_process.go
type KillOutcomeDTO struct {
Outcome      string `json:"outcome"`
Message      string `json:"message"`
NeedsConfirm bool   `json:"needsConfirm"`
AgentID      string `json:"agentId,omitempty"`
Agent        string `json:"agent,omitempty"`
}

### internal/services/sysmaint_process.go
type ProcessService struct {
Settings *SettingsService
// listerFn 可测试注入；nil 时用 DefaultLister()。
listerFn func() process.Lister
mu       sync.Mutex
cache    processListCache
}

### internal/services/sysmaint_process.go
type processListCache struct {
At      time.Time
Current string
Items   []ProcessDTO
}

### internal/services/sysmaint_process.go
type agentProcName struct {
ID    string
Name  string
Procs []string
}

### internal/services/sysmaint_refresh.go
type RefreshService struct {
ctx context.Context
}

### internal/services/sysmaint_registry.go
type RegistryEntryDTO struct {
Path           string   `json:"path"`
Name           string   `json:"name"`
AssociatedPath string   `json:"associatedPath"`
Issue          string   `json:"issue"`
RelatedPaths   []string `json:"relatedPaths,omitempty"`
}

### internal/services/sysmaint_registry.go
type RegistryScanDTO struct {
Denied     bool               `json:"denied"`
Cancelled  bool               `json:"cancelled,omitempty"` // 用户中断；结果须丢弃
Entries    []RegistryEntryDTO `json:"entries"`
Truncated  bool               `json:"truncated"` // 预留：超 200 条时置位提示
TotalCount int                `json:"totalCount"`
}

### internal/services/sysmaint_registry.go
type RegistryDeleteDTO struct {
OK        bool   `json:"ok"`
BackupReg string `json:"backupReg,omitempty"`
Message   string `json:"message,omitempty"`
}

### internal/services/sysmaint_registry.go
type RegistryService struct {
Settings *SettingsService
cancelMu   sync.Mutex
scanCancel context.CancelFunc
}

### internal/services/sysmaint_slim.go
type SlimItemDTO struct {
ID          string `json:"id"`
Name        string `json:"name"`
Description string `json:"description"`
Warning     string `json:"warning"`
SizeBytes   int64  `json:"sizeBytes,omitempty"`
StatusText  string `json:"statusText"`
Guide       string `json:"guide"` // 官方命令原文；前端「复制命令」只复制不执行
Analyzing   bool   `json:"analyzing"`
// VHDs 是发现的虚拟磁盘清单（仅 wsl2vhdx 条目，其余条目为空）。
VHDs []SlimVHDDiskDTO `json:"vhds,omitempty"`
}

### internal/services/sysmaint_slim.go
type SlimVHDDiskDTO struct {
Path      string `json:"path"`
SizeBytes int64  `json:"sizeBytes"`
}

### internal/services/sysmaint_slim.go
type SlimListDTO struct {
Denied bool          `json:"denied"`
Items  []SlimItemDTO `json:"items"`
}

### internal/services/sysmaint_slim.go
type SlimWinSxSDTO struct {
OK         bool   `json:"ok"`
StatusText string `json:"statusText"`
SizeBytes  int64  `json:"sizeBytes,omitempty"`
}

### internal/services/sysmaint_slim.go
type SlimService struct {
ctx      context.Context
Settings *SettingsService
}

### internal/services/sysmaint_startup.go
type StartupItemDTO struct {
Label       string `json:"label"`
Path        string `json:"path"`
Program     string `json:"program"`
RunAtLoad   bool   `json:"runAtLoad"`
Loaded      bool   `json:"loaded"`
Disabled    bool   `json:"disabled"`
Source      string `json:"source"`      // user / system
CanToggle   bool   `json:"canToggle"`   // 是否允许禁用/启用
Unknown     bool   `json:"unknown"`     // 状态不可得（锁定操作）
AppleSystem bool   `json:"appleSystem"` // com.apple.* / 系统程序
IconDataURL string `json:"iconDataUrl,omitempty"`
Arguments   string `json:"arguments,omitempty"`
Kind        string `json:"kind"`
}

### internal/services/sysmaint_startup.go
type StartupListDTO struct {
Denied bool             `json:"denied"`
Items  []StartupItemDTO `json:"items"`
}

### internal/services/sysmaint_startup.go
type StartupToggleDTO struct {
Outcome string `json:"outcome"` // ok / denied / failed
Message string `json:"message"`
}

### internal/services/sysmaint_startup.go
type StartupService struct {
Settings *SettingsService
}

### internal/services/sysmaint_uninstall.go
type AppDTO struct {
Name            string `json:"name"`
Path            string `json:"path"`
BundleID        string `json:"bundleId"`
Version         string `json:"version"`
InstalledAt     string `json:"installedAt,omitempty"`
LastUsedAt      string `json:"lastUsedAt,omitempty"`
SizeBytes       int64  `json:"sizeBytes,omitempty"`
IconDataURL     string `json:"iconDataUrl,omitempty"`
DetailsPending  bool   `json:"detailsPending"`
Running         bool   `json:"running"`
RunningKnown    bool   `json:"runningKnown"`
Protected       bool   `json:"protected"` // 保护名单内，不可卸载
MetadataError   string `json:"metadataError,omitempty"`
InstallSource   string `json:"installSource,omitempty"`
Publisher       string `json:"publisher,omitempty"`
InstallLocation string `json:"installLocation,omitempty"`
RegistryKey     string `json:"registryKey,omitempty"`
Description     string `json:"description,omitempty"`
// DescriptionSource 标注简介来源：curated（内置中文库）/ plist（平台自带）/
// upstream（上游英文，需用户开启）/ empty（暂无）。
DescriptionSource string `json:"descriptionSource,omitempty"`
// CatalogMatch 是命中的上游记录标识（如 cask token / winget 包 ID），空表示未命中。
CatalogMatch   string        `json:"catalogMatch,omitempty"`
UninstallGuide []string      `json:"uninstallGuide,omitempty"`
CanUninstall   bool          `json:"canUninstall"`
UninstallMode  string        `json:"uninstallMode"`
Leftovers      []LeftoverDTO `json:"leftovers"` // 预发现残留，供 UI 预览
// ConfigRefs 是 shell / hook / MCP 配置中对该应用的文本引用，只提示不修改。
ConfigRefs []ConfigRefDTO `json:"configRefs,omitempty"`
// StartupRefs 是可能属于该应用的开机启动项；卸载前可先禁用。
StartupRefs []StartupRefDTO `json:"startupRefs,omitempty"`
}

### internal/services/sysmaint_uninstall.go
type ConfigRefDTO struct {
File string `json:"file"`
Line int    `json:"line"`
Kind string `json:"kind"`
}

### internal/services/sysmaint_uninstall.go
type StartupRefDTO struct {
Label    string `json:"label"`
Path     string `json:"path"`
Program  string `json:"program"`
Disabled bool   `json:"disabled"`
}

### internal/services/sysmaint_uninstall.go
type LeftoverDTO struct {
Path       string `json:"path"`
Location   string `json:"location"`
Kind       string `json:"kind"`
Confidence string `json:"confidence"`
Reason     string `json:"reason"`
// AutoSelect 表示确认页是否默认勾选该残留。上游声明的路径默认不勾选，
// 由用户显式选择（见 uninstall.AutoSelect）。
AutoSelect bool `json:"autoSelect"`
}

### internal/services/sysmaint_uninstall.go
type AppListDTO struct {
Denied    bool                 `json:"denied"`
Supported bool                 `json:"supported"`
Platform  string               `json:"platform"`
Error     string               `json:"error,omitempty"`
Report    uninstall.ScanReport `json:"report"`
Apps      []AppDTO             `json:"apps"`
}

### internal/services/sysmaint_uninstall.go
type UninstallScanProgressDTO struct {
TaskID  string `json:"taskId"`
Phase   string `json:"phase"`
Done    int    `json:"done"`
Total   int    `json:"total"`
Current string `json:"current"`
Error   string `json:"error,omitempty"`
}

### internal/services/sysmaint_uninstall.go
type UninstallScanItemDTO struct {
Progress UninstallScanProgressDTO `json:"progress"`
App      AppDTO                   `json:"app"`
}

### internal/services/sysmaint_uninstall.go
type UninstallSizeItemDTO struct {
TaskID string `json:"taskId"`
Path   string `json:"path"`
Bytes  int64  `json:"bytes"`
}

### internal/services/sysmaint_uninstall.go
type UninstallScanDoneDTO struct {
Progress  UninstallScanProgressDTO `json:"progress"`
Report    uninstall.ScanReport     `json:"report"`
Error     string                   `json:"error,omitempty"`
Supported bool                     `json:"supported"`
Platform  string                   `json:"platform"`
Apps      []AppDTO                 `json:"apps"`
}

### internal/services/sysmaint_uninstall.go
type UninstallItemDTO struct {
Path   string `json:"path"`
Name   string `json:"name"`
Status string `json:"status"` // deleted / skipped / failed
Note   string `json:"note,omitempty"`
}

### internal/services/sysmaint_uninstall.go
type UninstallResultDTO struct {
TaskID       string             `json:"taskId"`
DeletedCount int                `json:"deletedCount"`
SkippedCount int                `json:"skippedCount"`
FailedCount  int                `json:"failedCount"`
Reclaimed    int64              `json:"reclaimed"`
Undoable     bool               `json:"undoable"`
Items        []UninstallItemDTO `json:"items"`
}

### internal/services/sysmaint_uninstall.go
type OfficialUninstallResultDTO struct {
TaskID    string `json:"taskId"`
Status    string `json:"status"` // started / completed / failed / unsupported
ExitCode  int    `json:"exitCode"`
Note      string `json:"note,omitempty"`
StartedAt string `json:"startedAt"`
}

### internal/services/sysmaint_uninstall.go
type UninstallService struct {
ctx      context.Context
Settings *SettingsService
mu         sync.Mutex
executor   clean.Executor
history    []HistoryDTO
taskRuns   map[string][]clean.Result
scanMu     sync.Mutex
scanCancel context.CancelFunc
scanTaskID string
}

### internal/services/sysmaint_uninstall.go
type uninstallUndoRecord struct {
TaskID string         `json:"taskId"`
Items  []clean.Result `json:"items"`
}

### internal/services/sysmaint_uninstall.go
type uninstallAppCache struct {
SavedAt string   `json:"savedAt"`
Apps    []AppDTO `json:"apps"`
}

### internal/services/systemstatus.go
type SystemStatusService struct {
sampler *sysstatus.Sampler
}

### internal/services/task.go
type TaskService struct {
ctx context.Context
// Settings 由 app.go 注入；Scan/Clean 每次读取最新值，
// 使 keepRecentDays / confirmPolicy / defaultMethod / customRulesDir
// 等设置即时生效，无需重启。
Settings      *SettingsService
Uninstall     *UninstallService
LargeFiles    *LargeFilesService
Duplicates    *DuplicatesService
DiskAnalysis  *DiskAnalysisService
CustomCleanup *CustomCleanupService
mu       sync.Mutex
executor clean.Executor
// guard 检测 agent 是否在运行，清理前否决归属规则。
guard    *guard.Guard
lastPlan *scan.Plan
// lastPolicy 是最近一次成功扫描使用的最终安全策略，供子项列举复用。
lastPolicy *safety.Policy
// scanGeneration 标识最近一次成功扫描，隔离迟到的子项列举结果。
scanGeneration uint64
// lastSummary 缓存启动恢复的上次扫描结果：进程重启后没有 lastPlan，
// 明细页仍需按持久化的规则路径列出子项。
lastSummary SummaryDTO
// lastAutoScan 是定时清理上次扫描的时间，只由后台循环访问。
lastAutoScan time.Time
// taskRuns maps an undo token (task id) to the results of that clean run,
// so Undo can reverse exactly one run.
taskRuns map[string][]clean.Result
history  []HistoryDTO
// childRefs 保存最近一次 ListChildren 登记的子项快照（键 -> 快照）。清理时只信任这里。
childRefs map[string]childRef
// customRefs 保存自定义清理扫描命中的文件（itemID -> 候选），使自定义项
// 与标准项走同一条 clean 闸门与撤销管线。
customRefs map[string]scan.Candidate
// activeCleanTasks 是本进程正在执行的清理 taskID。崩溃恢复只处理
// 不在此集合中的台账，避免撤销同进程内并发的定时/手动清理。
activeCleanTasks map[string]bool
// progressMu 保护托盘状态行读取的扫描进度快照；progressRun 让旧扫描
// 结束时不会清掉后来那次扫描的进度（自动扫描与手动扫描可并发）。
progressMu   sync.RWMutex
progressRun  uint64
scanProgress ScanProgressSnapshot
// cancelMu / scanCancel 保存当前扫描的取消句柄。取消是协作式的：
// CancelScan 只取消 ctx，core/scan 在每个 worker 里检查 ctx.Done()。
cancelMu   sync.Mutex
scanCancel context.CancelFunc
// scanRunMu 保证同一时刻只有一次扫描，避免旧结果覆盖新计划。
scanRunMu sync.Mutex
// protocolScanMu 保护最后一次 cachepal://scan 触发的时间，用于冷却期：
// 协议链接来自任意网页，不能被连点或脚本变成扫描洪泛。
protocolScanMu   sync.Mutex
lastProtocolScan time.Time
}

### internal/services/task.go
type ScanProgressDTO struct {
Current      string `json:"current"` // rule name just measured
Done         int    `json:"done"`
Total        int    `json:"total"`
FilesChecked int    `json:"filesChecked"`
BytesScanned int64  `json:"bytesScanned"`
}

### internal/services/task.go
type CleanProgressDTO struct {
TaskID  string `json:"taskId"`
Current string `json:"current"` // rule name being cleaned
Done    int    `json:"done"`
Total   int    `json:"total"`
}

### internal/services/task.go
type ScanProgressSnapshot struct {
Active bool
Done   int
Total  int
}

### internal/services/task_children.go
type ChildDTO struct {
Key       string `json:"key"`
RuleID    string `json:"ruleId"`
Path      string `json:"path"`
Name      string `json:"name"`
IsDir     bool   `json:"isDir"`
SizeBytes int64  `json:"sizeBytes"`
ItemCount int    `json:"itemCount"`
}

### internal/services/task_children.go
type childRef struct {
ruleID     string
child      scan.Child
generation uint64
}

### internal/services/task_dto.go
type SourceDTO struct {
ID       string    `json:"id"`
Name     string    `json:"name"`
Icon     string    `json:"icon"` // lucide icon key; mapped in the view
Category string    `json:"category"`
Vendor   string    `json:"vendor"`
Items    []ItemDTO `json:"items"`
WorstReg string    `json:"worstRegenerability"` // highest risk across items
}

### internal/services/task_dto.go
type ItemDTO struct {
ID              string   `json:"id"` // rule id, stable selection key
Name            string   `json:"name"`
Risk            string   `json:"risk"`           // core rule.Risk — drives UI selection rules
Kind            string   `json:"kind"`           // core rule.Kind — neutral data-type axis
Regenerability  string   `json:"regenerability"` // regenerable|redownload|destructive — the ONLY delete-risk axis
Selectable      bool     `json:"selectable"`
DefaultChecked  bool     `json:"defaultChecked"`
SizeBytes       int64    `json:"sizeBytes"`
ItemCount       int      `json:"itemCount"`
LastUsedDaysAgo int64    `json:"lastUsedDaysAgo"` // -1 = unknown
Impact          string   `json:"impact"`
ImpactWarning   string   `json:"impactWarning,omitempty"`
Paths           []string `json:"paths"`
// PathSizes 是逐路径测量结果，仅用于趋势快照的目录级增长追踪。
// 只读遥测，不参与任何清理/选择决策；>=1MB 才记录。
PathSizes []PathSizeDTO `json:"pathSizes,omitempty"`
// Structured impact metadata (design-baseline §2.2). Optional.
RebuildCost       string `json:"rebuildCost,omitempty"`
RebuildCostNote   string `json:"rebuildCostNote,omitempty"`
RequiresNetwork   bool   `json:"requiresNetwork,omitempty"`
Shared            bool   `json:"shared,omitempty"`
AffectsLoginState bool   `json:"affectsLoginState,omitempty"`
PostCleanHint     string `json:"postCleanHint,omitempty"`
NoPathDelete      bool   `json:"noPathDelete,omitempty"`
// Guide 是系统项的官方命令（argv 数组）。前端只回传 ruleID，
// 后端查规则库后经提权通道执行；不经用户 shell，也不进入路径删除。
Guide []string `json:"guide,omitempty"`
// NeedsReview: 24h 内有修改，默认不勾选但可选。
NeedsReview bool `json:"needsReview,omitempty"`
// BackupHint 展示恢复来源："已备份（盘外）" / "仅回收站可恢复"。
BackupHint string `json:"backupHint,omitempty"`
// Explanation 是四要素说明（是什么/用途/风险/不删影响），仅供展示。
Explanation *explain.Explanation `json:"explanation,omitempty"`
// AIStatus 是 AI 解释状态：ok/rule_fallback/not_configured/timeout/
// quota/connection/invalid_response/empty_response/cancelled/unknown。
// 前端据此区分失败态；空值表示未尝试 AI。
AIStatus string `json:"aiStatus,omitempty"`
// AIError 是可展示的简短错误原因（不含敏感信息）。
AIError string `json:"aiError,omitempty"`
}

### internal/services/task_dto.go
type PathSizeDTO struct {
Path  string `json:"path"`
Bytes int64  `json:"bytes"`
Count int    `json:"count"`
}

### internal/services/task_dto.go
type DiskDTO struct {
Label            string `json:"label"`
TotalBytes       int64  `json:"totalBytes"`
FreeBytes        int64  `json:"freeBytes"`
ReclaimableBytes int64  `json:"reclaimableBytes"`
}

### internal/services/task_dto.go
type ScanSkippedDTO struct {
Path   string `json:"path"`
Reason string `json:"reason"` // permissionDenied | readErrors | excluded
}

### internal/services/task_dto.go
type ScanCoverageDTO struct {
SkippedCount     int              `json:"skippedCount"`
PermissionDenied int              `json:"permissionDenied"`
ReadErrors       int              `json:"readErrors"`
Excluded         int              `json:"excluded"`
Truncated        bool             `json:"truncated"`
Items            []ScanSkippedDTO `json:"items,omitempty"`
}

### internal/services/task_dto.go
type SummaryDTO struct {
Disk             DiskDTO     `json:"disk"`
Sources          []SourceDTO `json:"sources"`
ReclaimableBytes int64       `json:"reclaimableBytes"`
ScannedAt        string      `json:"scannedAt"`
// Cancelled 标记本次扫描被用户中断；此时其余字段为空，前端须丢弃结果、
// 保留上次扫描快照，不写历史。
Cancelled bool `json:"cancelled,omitempty"`
// Coverage is present only when the scan recorded exclusions. Old persisted
// results have no such field and deserialize to nil.
Coverage *ScanCoverageDTO `json:"coverage,omitempty"`
}

### internal/services/task_dto.go
type CleanOptions struct {
ConfirmMeasureOnly bool `json:"confirmMeasureOnly"`
ConfirmSensitive   bool `json:"confirmSensitive"`
ConfirmPermanent   bool `json:"confirmPermanent"`
}

### internal/services/task_dto.go
type CleanResultDTO struct {
TaskID       string         `json:"taskId"`
Reclaimed    int64          `json:"reclaimed"`
DeletedCount int            `json:"deletedCount"`
SkippedCount int            `json:"skippedCount"`
FailedCount  int            `json:"failedCount"`
Results      []CleanItemDTO `json:"results"`
// Method is the method actually selected for this run.
Method string `json:"method"`
// Undoable is true only when the run used trash and its undo ledger was
// persisted. Permanent runs and failed ledger writes are not undoable.
Undoable bool `json:"undoable"`
// SpaceReconcile 对比清理前后 df 的可用空间：预估来自候选体积，实际来自卷。
SpaceReconcile *SpaceReconcileDTO `json:"spaceReconcile,omitempty"`
}

### internal/services/task_dto.go
type SpaceReconcileDTO struct {
EstimatedBytes int64  `json:"estimatedBytes"`
ActualBytes    int64  `json:"actualBytes"`
Note           string `json:"note,omitempty"`
}

### internal/services/task_dto.go
type CleanItemDTO struct {
RuleID string `json:"ruleId"`
Status string `json:"status"` // deleted | skipped | failed
Note   string `json:"note,omitempty"`
}

### internal/services/task_dto.go
type AgentStatsDTO struct {
ID   string `json:"id"`
Name string `json:"name"`
Icon string `json:"icon"`
// Byte totals per data class. A class with no data is 0; the frontend
// renders 0 as "none" rather than distinguishing null.
SessionBytes int64  `json:"sessionBytes"`
CacheBytes   int64  `json:"cacheBytes"`
ModelBytes   int64  `json:"modelBytes"`
TotalBytes   int64  `json:"totalBytes"`
WorstReg     string `json:"worstRegenerability"`
}

### internal/services/task_dto.go
type HistoryDTO struct {
ID             string         `json:"id"`
StartedAt      string         `json:"startedAt"`
ReclaimedBytes int64          `json:"reclaimedBytes"`
DeletedCount   int            `json:"deletedCount"`
SkippedCount   int            `json:"skippedCount"`
FailedCount    int            `json:"failedCount"`
Method         string         `json:"method"`
Results        []CleanItemDTO `json:"results"`
// SpaceReconcile persists the pre/post volume comparison, so the history
// page can show predicted vs actual even after a restart.
SpaceReconcile *SpaceReconcileDTO `json:"spaceReconcile,omitempty"`
// Snapshot and SnapshotCount are loaded from the on-disk undo ledger when
// history is read. They are not stored in the history file itself.
Snapshot      []CleanSnapshotEntryDTO `json:"snapshot,omitempty"`
SnapshotCount int                     `json:"snapshotCount,omitempty"`
// Undoable reports whether this run can still be reversed from the trash.
Undoable bool   `json:"undoable"`
Source   string `json:"source,omitempty"`
}

### internal/services/update.go
type UpdateStatusDTO struct {
State         string `json:"state"`
Current       string `json:"current"`
Latest        string `json:"latest"`
Notes         string `json:"notes"`
ReleaseURL    string `json:"releaseUrl"`
Done          int64  `json:"done"`
Total         int64  `json:"total"`
Error         string `json:"error"`
CheckedAt     string `json:"checkedAt"`
CanSelfUpdate bool   `json:"canSelfUpdate"`
}

### internal/services/update.go
type UpdateService struct {
Settings *SettingsService
mu        sync.Mutex
applyMu   sync.Mutex
st        UpdateStatusDTO
latest    *update.Release
staged    string
checkedAt time.Time
}

### internal/services/workbench.go
type WorkbenchService struct {
ctx           context.Context
eng           *coreengine.Engine
CustomCleanup *CustomCleanupService
}

### internal/services/workbench.go
type MCPSetupDTO struct {
Command string   `json:"command"`
Args    []string `json:"args"`
// ClaudeJSON / CursorJSON 可直接给 `claude mcp add-json` 或写进 MCP 配置。
ClaudeJSON string `json:"claudeJson"`
CursorJSON string `json:"cursorJson"`
CodexTOML  string `json:"codexToml"`
// Available 表示可执行文件存在（GUI 主二进制已支持 mcp 子命令）。
Available bool   `json:"available"`
ToolCount int    `json:"toolCount"`
Note      string `json:"note"`
// DeleteEnabled 表示用户已授权 MCP 删除（cachepal_clean 是否可用）。
DeleteEnabled bool `json:"deleteEnabled"`
// DeleteStatus 是授权状态说明，未授权时说明如何开启。
DeleteStatus string `json:"deleteStatus"`
}

### internal/update/update.go
type Release struct {
Version string           `json:"version"`
Notes   string           `json:"notes"`
URL     string           `json:"url"`
Assets  map[string]Asset `json:"assets"`
}

### internal/update/update.go
type Asset struct {
URL    string `json:"url"`
Size   int64  `json:"size"`
SHA256 string `json:"sha256"`
}

### internal/update/update.go
type semver struct {
n   [3]int
pre string
}

### internal/update/update.go
type counter struct {
r           io.Reader
done, total int64
report      func(done, total int64)
}
```
